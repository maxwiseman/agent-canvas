//! Launch the shared AI SDK runner on demand. Only Rust has access to the
//! user's Keychain. The helper exchanges JSON lines over private pipes and
//! cannot choose the destination, auth header, or subscription model.
use super::{chatgpt, network};
use crate::avatar::Mood;
use base64::{Engine as _, engine::general_purpose::STANDARD};

pub struct Update(
    pub String,
    pub Mood,
    pub Option<Vec<canvas_core::ToolActivity>>,
);
use canvas_core::{Document, Id};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const MAX_STREAM: u64 = 16 * 1024 * 1024;
const MAX_FRAME: u64 = 24 * 1024 * 1024;
const OFFLINE: &str = "Unable to reach OpenAI. Reconnect to resume this message.";
const FAILED: &str = "The local runner was interrupted. Retry to resume it.";
const LIMIT: &str =
    "Your ChatGPT plan limit was reached. Try again later or manage your plan in Settings.";
const AGAIN: &str = "Reconnect ChatGPT in Settings, then retry this message.";

pub struct Completion {
    pub document: Document,
    pub path: PathBuf,
}

fn helper_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|_| FAILED)?;
    let dir = exe.parent().ok_or(FAILED)?;
    let bundled = dir.join("../Helpers/agent-canvas-runner");
    if bundled.is_file() {
        return Ok(bundled);
    }
    // A development executable lives in target/debug or target/debug/deps.
    for path in dir.ancestors().take(3) {
        if path.file_name().is_some_and(|name| name == "target") {
            let helper = path.join("agent-canvas-runner");
            if helper.is_file() {
                return Ok(helper);
            }
        }
    }
    Err("The agent helper is missing. Rebuild Agent Canvas to continue.".into())
}

fn folder() -> Result<PathBuf, String> {
    let dir = PathBuf::from(std::env::var_os("HOME").ok_or("Missing home folder.")?)
        .join("Library/Application Support/Agent Canvas/Checkpoints");
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&dir)
        .map_err(|_| "Cannot create the private checkpoint folder.")?;
    Ok(dir)
}

fn checkpoint_path(
    doc: &Document,
    agent: Id,
    index: usize,
    identity: &str,
) -> Result<PathBuf, String> {
    let body = serde_json::to_string(&(doc, agent, index, identity)).map_err(|_| FAILED)?;
    Ok(folder()?.join(format!("{}.json", network::digest(&body))))
}

pub fn resume_for(doc: &Document, identity: &str) -> Option<(Id, usize)> {
    for agent in doc.agents.iter().filter(|a| a.model.local()) {
        for (index, note) in agent.notes.iter().enumerate().rev().take(8) {
            if note.answer.is_none()
                && note.pause.is_none()
                && note
                    .pin
                    .as_ref()
                    .is_none_or(|p| !p.resolved && !p.replies.last().is_some_and(|r| r.from_agent))
                && checkpoint_path(doc, agent.id, index, identity).is_ok_and(|p| p.is_file())
            {
                return Some((agent.id, index));
            }
        }
    }
    None
}

fn read_stream(
    input: impl Read,
    show: &mut (impl FnMut(Update) + ?Sized),
) -> Result<String, String> {
    let mut raw = String::new();
    let mut text = String::new();
    let mut last = Instant::now();
    let mut reader = BufReader::new(input.take(MAX_STREAM));
    loop {
        let offset = raw.len();
        if reader.read_line(&mut raw).map_err(|_| OFFLINE)? == 0 {
            break;
        }
        let Some(event) = raw[offset..].strip_prefix("data:") else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(event.trim()) else {
            continue;
        };
        match event["type"].as_str() {
            Some("response.output_item.added") if event["item"]["type"] == "function_call" => {
                let tool = event["item"]["name"].as_str();
                show(Update(
                    Mood::caption(tool, None).to_owned(),
                    Mood::during(tool, None),
                    None,
                ));
            }
            Some("response.output_text.delta") => {
                text.push_str(event["delta"].as_str().unwrap_or(""));
                if last.elapsed() > Duration::from_millis(80) {
                    show(Update(text.clone(), Mood::Reply, None));
                    last = Instant::now();
                }
            }
            Some("response.completed") => {
                if !text.is_empty() {
                    show(Update(text, Mood::Reply, None));
                }
                raw.push('\n');
                return Ok(raw);
            }
            Some("error" | "response.failed" | "response.incomplete") => {
                let code = event["response"]["error"]["code"]
                    .as_str()
                    .or_else(|| event["code"].as_str());
                return Err(match code {
                    Some("subscription_sharing_usage_limit_exceeded") => LIMIT,
                    Some("subscription_sharing_usage_unavailable") => {
                        "ChatGPT plan usage is temporarily unavailable. Try again later."
                    }
                    _ => "ChatGPT could not finish this step. Retry to resume.",
                }
                .into());
            }
            _ => {}
        }
    }
    Err("ChatGPT disconnected before this step finished. Retry to resume.".into())
}

fn valid_request(body: &Value, model: &str) -> bool {
    body["model"] == model
        && body["store"] == false
        && body["stream"] == true
        && body["input"].is_array()
        && body["tools"].as_array().is_some_and(|items| {
            items
                .iter()
                .all(|t| t["type"] == "namespace" && t["name"] == "canvas")
        })
        && body.as_object().is_some_and(|map| {
            map.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "model"
                        | "input"
                        | "store"
                        | "stream"
                        | "instructions"
                        | "tools"
                        | "tool_choice"
                        | "include"
                        | "parallel_tool_calls"
                        | "reasoning"
                )
            })
        })
}
fn request(
    body: &Value,
    auth: &chatgpt::Authorization,
    show: &mut (impl FnMut(Update) + ?Sized),
) -> Result<String, String> {
    let response = network::client()?
        .post("https://api.openai.com/v1/responses")
        .bearer_auth(auth.bearer()?)
        .timeout(Duration::from_secs(180))
        .json(body)
        .send()
        .map_err(|_| OFFLINE)?;
    match response.status().as_u16() {
        200 => read_stream(response, show),
        401 | 403 => Err(AGAIN.into()),
        429 => Err(LIMIT.into()),
        400 | 404 => {
            Err("This model could not run the canvas request. Refresh models in Settings.".into())
        }
        _ => Err(OFFLINE.into()),
    }
}

pub fn run(
    auth: &chatgpt::Authorization,
    doc: Document,
    agent: Id,
    index: usize,
    mut show: impl FnMut(Update),
) -> Result<Completion, String> {
    let path = checkpoint_path(&doc, agent, index, &auth.identity)?;
    let result = drive(
        doc,
        agent,
        index,
        &path,
        |payload, show| request(payload, auth, show),
        &mut show,
    )?;
    // Only a user-triggered Continue can start the next spending window. The
    // previous path still recovers a crash between the last step and app commit.
    if result
        .agent(agent)
        .and_then(|a| a.notes.get(index))
        .is_some_and(|n| n.pause.is_some())
    {
        let next = checkpoint_path(&result, agent, index, &auth.identity)?;
        let bytes = fs::read(&path).map_err(|_| FAILED)?;
        crate::files::write_file(&next, &bytes)?;
    }
    Ok(Completion {
        document: result,
        path,
    })
}

fn send(pipe: &mut impl Write, packet: &Value) -> Result<(), String> {
    serde_json::to_writer(&mut *pipe, packet).map_err(|_| FAILED)?;
    pipe.write_all(b"\n")
        .and_then(|_| pipe.flush())
        .map_err(|_| FAILED.into())
}

fn drive(
    mut doc: Document,
    agent: Id,
    index: usize,
    path: &Path,
    mut infer: impl FnMut(&Value, &mut dyn FnMut(Update)) -> Result<String, String>,
    show: &mut impl FnMut(Update),
) -> Result<Document, String> {
    let bot = doc.agent(agent).ok_or("Unknown agent.")?;
    if !bot.model.local() || index >= bot.notes.len() {
        return Err("Choose a subscription model.".into());
    }
    let model = bot.model.id().to_owned();
    let mut chunks = HashMap::new();
    network::extract(&mut doc, &mut HashSet::new(), |hash, data| {
        chunks.insert(hash.to_string(), data.to_string());
        Ok(())
    })
    .map_err(|e| e.message)?;
    let resume = if path.is_file() {
        let bytes = fs::read(path).map_err(|_| FAILED)?;
        Some(serde_json::from_slice::<Value>(&bytes).map_err(|_| "Unreadable checkpoint.")?)
    } else {
        None
    };

    let mut child = Command::new(helper_path()?)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the AI SDK helper.")?;
    let outcome = (|| {
        let mut pipe = BufWriter::new(child.stdin.take().ok_or(FAILED)?);
        let mut reader = BufReader::new(child.stdout.take().ok_or(FAILED)?);
        let init =
            json!({"document":doc,"agentId":agent,"note":index,"model":model,"resume":resume});
        send(&mut pipe, &init)?;
        let mut timeline = super::room::Preview::default();
        for _ in 0..640 {
            let mut line = String::new();
            (&mut reader)
                .take(MAX_FRAME)
                .read_line(&mut line)
                .map_err(|_| FAILED)?;
            let mut packet: Value = serde_json::from_str(&line).map_err(|_| FAILED)?;
            match packet["type"].as_str() {
                Some("phase") => {
                    timeline.trace =
                        serde_json::from_value(packet["trace"].take()).unwrap_or_default();
                    let phase = packet["phase"].as_str();
                    show(Update(
                        Mood::caption(None, phase).to_owned(),
                        Mood::during(None, phase),
                        Some(timeline.trace.clone()),
                    ));
                }
                Some("activity") => {
                    timeline.activity(&packet);
                    show(Update(
                        timeline.activity.clone(),
                        timeline.mood,
                        Some(timeline.trace.clone()),
                    ));
                }
                Some("preview") => {
                    let image = preview(&mut packet, &chunks).ok();
                    let pdf = image.as_ref().is_some_and(|s| s.starts_with("JVBERi0"));
                    send(&mut pipe, &json!({"image":image,"pdf":pdf}))?;
                }
                Some("request") => {
                    if !valid_request(&packet["body"], &model) {
                        return Err("Unexpected subscription request.".into());
                    }
                    let stream = infer(&packet["body"], show)?;
                    send(&mut pipe, &json!({"stream":stream}))?;
                }
                Some("checkpoint") => {
                    let bytes = serde_json::to_vec(&packet["state"]).map_err(|_| FAILED)?;
                    crate::files::write_file(path, &bytes)?;
                    send(&mut pipe, &json!({"saved":true}))?;
                }
                Some("result") => {
                    let mut updated = serde_json::from_value::<Document>(packet["document"].take())
                        .map_err(|_| FAILED)?;
                    network::hydrate(&mut updated, |id| {
                        chunks
                            .remove(id)
                            .ok_or_else(|| "Unknown image.".to_string().into())
                    })
                    .map_err(|e| e.message)?;
                    return Ok(updated);
                }
                _ => return Err(FAILED.into()),
            }
        }
        Err(FAILED.into())
    })();
    let _ = child.kill();
    let _ = child.wait();
    outcome
}
fn preview(packet: &mut Value, chunks: &HashMap<String, String>) -> Result<String, String> {
    let mut doc: Document =
        serde_json::from_value(packet["document"].take()).map_err(|_| FAILED)?;
    network::hydrate(&mut doc, |id| {
        chunks
            .get(id)
            .cloned()
            .ok_or_else(|| "Missing project image.".to_owned().into())
    })
    .map_err(|e| e.message)?;
    doc.validate()?;
    let root = packet["view"]["id"].as_u64().ok_or(FAILED)?;
    let edge = packet["edge"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(FAILED)?;
    let crop: Option<canvas_core::Rect> =
        serde_json::from_value(packet["view"]["crop"].take()).map_err(|_| FAILED)?;
    if crop.is_none()
        && let Some(canvas_core::Kind::Image { pdf: Some(pdf), .. }) =
            doc.get(root).map(|l| &l.kind)
    {
        return pdf
            .split_once(',')
            .map(|(_, data)| data.to_string())
            .ok_or_else(|| FAILED.to_owned());
    }
    let svg = canvas_core::export::preview_svg(&doc, root, edge, crop)?;
    crate::preview::png(&svg).map(|pixels| STANDARD.encode(pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::{AgentModel, Note};
    use uuid::Uuid;

    fn project() -> (Document, Id) {
        let mut doc = canvas_core::example::festival();
        let agent = doc.add_agent("Dot".into(), false, 55);
        let a = doc.agent_mut(agent).unwrap();
        a.model = AgentModel::ChatGpt {
            model: "gpt-5.4-mini".into(),
        };
        a.notes.push(Note {
            text: "Review the canvas".into(),
            layer: Some(21),
            feedback: false,
            context: "Page".into(),
            answer: None,
            trace: vec![],
            pause: None,
            pin: None,
        });
        (doc, agent)
    }

    #[test]
    fn subsampled_artwork_is_a_real_png_for_the_local_runner() {
        let doc = canvas_core::example::festival();
        for id in [1, 20, 21] {
            let mut packet = json!({"document":doc,"view":{"id":id},"edge":208});
            let decoded = STANDARD
                .decode(preview(&mut packet, &HashMap::new()).unwrap())
                .unwrap();
            let frame = image::load_from_memory(&decoded).unwrap().into_rgb8();
            assert_eq!(frame.width().max(frame.height()), 208);
            assert!(frame.pixels().any(|c| c[2] > 180 && c[0] < 60));
        }
    }

    #[test]
    fn restrict_request_shape() {
        let mut body = json!({"model":"a","store":false,"stream":true,"input":[],"tools":[{"name":"canvas","type":"namespace"}]});
        assert!(valid_request(&body, "a"));
        assert!(!valid_request(&body, "b"));
        body["store"] = json!(true);
        assert!(!valid_request(&body, "a"));
        body["store"] = json!(false);
        body["tools"][0]["type"] = json!("web_search");
        assert!(!valid_request(&body, "a"));
    }

    #[test]
    fn local_tool_events_and_replies_animate_like_the_cloud() {
        let mut wire = String::new();
        for tool in ["inspect_canvas", "canvas.edit_layers", "check_design"] {
            let item = json!({"type":"response.output_item.added", "item":{"type":"function_call","name":tool}});
            wire.push_str(&format!("data: {item}\n\n"));
        }
        wire.push_str("data: {\"type\":\"response.output_text.delta\",\"delta\":\"Ready\"}\n\ndata: {\"type\":\"response.completed\"}\n\n");
        let mut moods = vec![];
        read_stream(wire.as_bytes(), &mut |update| moods.push(update.1)).unwrap();
        moods.dedup();
        assert_eq!(
            moods,
            [Mood::Inspect, Mood::Design, Mood::Check, Mood::Reply]
        );
    }

    #[test]
    fn interrupted_stream_is_never_a_result() {
        let partial =
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Not done yet\"}\n\n";
        assert!(read_stream(partial.as_bytes(), &mut |_| {}).is_err());
        let limit = "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n\n";
        assert_eq!(
            read_stream(limit.as_bytes(), &mut |_| {}).unwrap_err(),
            LIMIT
        );
    }

    fn simulated_stream(show: &mut dyn FnMut(Update)) -> Result<String, String> {
        let mut wire = String::new();
        for item in [
            json!({"type":"response.created","response":{"id":"resp_demo","created_at":1,"model":"gpt-5.4-mini"}}),
            json!({"type":"response.output_item.added","output_index":0,"item":{"type":"message","id":"msg_demo","phase":"final_answer","role":"assistant","content":[]}}),
            json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"item_id":"msg_demo","delta":"Ready.","logprobs":[]}),
            json!({"type":"response.output_item.done","output_index":0,"item":{"type":"message","id":"msg_demo","phase":"final_answer","role":"assistant","content":[{"type":"output_text","text":"Ready.","annotations":[]}]}}),
            json!({"type":"response.completed","response":{"id":"resp_demo","model":"gpt-5.4-mini","created_at":1,"status":"completed","usage":{"input_tokens":3,"output_tokens":2,"total_tokens":5}}}),
        ] {
            wire.push_str(&format!("data: {item}\n\n"));
        }
        read_stream(wire.as_bytes(), show)
    }

    #[test]
    #[ignore = "requires the compiled agent helper, no network or account"]
    fn helper_restarts_from_a_completed_step() {
        let (doc, agent) = project();
        let path = std::env::temp_dir().join(format!("{}.json", Uuid::new_v4()));
        let mut shown = vec![];
        let answer = drive(
            doc.clone(),
            agent,
            0,
            &path,
            |body, show| {
                assert_eq!(body["input"][0]["role"], "developer");
                assert_eq!(body["tools"][0]["name"], "canvas");
                let part = &body["input"][1]["content"][2];
                assert_eq!(part["type"], "input_image");
                assert!(
                    part["image_url"]
                        .as_str()
                        .unwrap()
                        .starts_with("data:image/png;base64,iVBOR")
                );
                simulated_stream(show)
            },
            &mut |text| shown.push(text.0),
        )
        .unwrap();
        assert_eq!(
            answer.agent(agent).unwrap().notes[0].answer.as_deref(),
            Some("Ready.")
        );
        assert_eq!(shown.last().unwrap(), "Ready.");
        // Simulate a crash between the final durable checkpoint and app commit.
        let resumed = drive(
            doc,
            agent,
            0,
            &path,
            |_, _| panic!("Must not bill again"),
            &mut |_| {},
        )
        .unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(answer, resumed);
    }
}

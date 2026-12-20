//! One short-lived socket per active window. Only local input extends its
//! lifetime. The server journal and run frames survive a disconnected client.
use super::network::{Failure, Head, ORIGIN, Result, Session};
use canvas_cloud::changes::Change;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io::ErrorKind,
    sync::mpsc,
    time::{Duration, Instant},
};
use tungstenite::{
    Error, Message,
    client::{IntoClientRequest, connect_with_config},
    protocol::WebSocketConfig,
    stream::MaybeTlsStream,
};
use uuid::Uuid;

pub const IDLE: Duration = Duration::from_secs(60);
const HEARTBEAT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub agent_id: String,
    pub note: usize,
    pub base_revision: u64,
    pub status: String,
    pub phase: String,
    pub revision: Option<u64>,
}
impl Run {
    pub fn key(&self) -> Option<(u64, usize)> {
        Some((self.agent_id.parse().ok()?, self.note))
    }
    pub fn pending(&self) -> bool {
        self.status == "running"
    }
}
#[derive(Deserialize, Debug)]
pub struct Entry {
    pub revision: u64,
    pub actor: String,
    pub changes: Vec<Change>,
}
#[derive(Deserialize, Debug)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    Edits {
        entries: Vec<Entry>,
    },
    Snapshot {
        head: Head,
    },
    Synced {
        head: Head,
    },
    Runs {
        runs: Vec<Run>,
    },
    Chat {
        frame: Value,
    },
    Ack {
        mutation_id: String,
        head: Head,
    },
    Rejected {
        mutation_id: String,
        status: u16,
        error: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Default, Debug)]
pub struct Preview {
    next: u64,
    pub text: String,
    pub activity: String,
    pub trace: Vec<canvas_core::ToolActivity>,
    pub mood: crate::avatar::Mood,
}

impl Preview {
    pub fn activity(&mut self, data: &Value) {
        if data["reset"] == true {
            self.text.clear();
            self.trace
                .truncate(data["traceLength"].as_u64().unwrap_or(0) as usize);
        }
        if let Some(i) = data["index"].as_u64().map(|i| i as usize)
            && i < 128
            && i <= self.trace.len()
            && let Ok(item) =
                serde_json::from_value::<canvas_core::ToolActivity>(data["item"].clone())
        {
            if i == self.trace.len() {
                self.trace.push(item);
            } else {
                self.trace[i] = item;
            }
        }
        let tool = data["tool"].as_str();
        let phase = data["phase"].as_str();
        self.mood = crate::avatar::Mood::during(tool, phase);
        self.activity = crate::avatar::Mood::caption(tool, phase).to_owned();
    }
    pub fn consume(&mut self, frame: &Value) {
        let Some(sequence) = frame["sequence"].as_u64() else {
            return;
        };
        if sequence < self.next {
            return;
        }
        self.next = sequence + 1;
        let chunk = &frame["chunk"];
        match chunk["type"].as_str() {
            Some("text-delta") => {
                self.mood = crate::avatar::Mood::Reply;
                if let Some(piece) = chunk["delta"].as_str()
                    && self.text.len() < 32_768
                {
                    self.text.push_str(piece);
                }
            }
            Some("data-activity") => {
                self.activity(&chunk["data"]);
            }
            _ => {}
        }
    }
}

type Receipt = mpsc::SyncSender<Result<Head>>;
enum Command {
    Stop,
    Active(Instant),
    Edit {
        key: String,
        packet: String,
        reply: Receipt,
    },
}
#[derive(Clone)]
pub struct Writer(mpsc::Sender<Command>);
impl Writer {
    // Reusing the exact mutation ID makes HTTPS fallback safe even if only
    // the acknowledgement was lost.
    pub fn submit(&self, key: &str, patch: &Value) -> Option<Result<Head>> {
        let mut packet = patch.clone();
        packet["type"] = "edit".into();
        let packet = packet.to_string();
        if packet.len() > 380 * 1024 {
            return None;
        }
        let (reply, wait) = mpsc::sync_channel(1);
        self.0
            .send(Command::Edit {
                key: key.into(),
                packet,
                reply,
            })
            .ok()?;
        wait.recv_timeout(Duration::from_secs(5)).ok()
    }
}
pub struct Room {
    pub tag: Uuid,
    pub writer: Writer,
    pub ready: bool,
}
impl Drop for Room {
    fn drop(&mut self) {
        let _ = self.writer.0.send(Command::Stop);
    }
}
impl Room {
    pub fn activity(&self, at: Instant) {
        let _ = self.writer.0.send(Command::Active(at));
    }
    pub fn open(
        session: Session,
        head: Head,
        active: Instant,
        handle: rune::AppHandle<crate::state::Studio>,
    ) -> Option<Self> {
        let tag = Uuid::new_v4();
        let (sender, recv) = mpsc::channel();
        std::thread::Builder::new()
            .name("Agent Canvas live".into())
            .spawn(move || {
                let outcome = listen(&session, &head, active, &recv, |event| {
                    handle.update(move |s: &mut crate::state::Studio, tx: &mut rune::Tx| {
                        s.receive_room(tag, event, tx)
                    });
                });
                handle.update(move |s: &mut crate::state::Studio, _: &mut rune::Tx| {
                    s.room_closed(tag, outcome)
                });
            })
            .ok()?;
        Some(Self {
            tag,
            writer: Writer(sender),
            ready: false,
        })
    }
}

fn listen(
    session: &Session,
    head: &Head,
    mut active: Instant,
    recv: &mpsc::Receiver<Command>,
    mut receive: impl FnMut(Event),
) -> Result<()> {
    let uri = format!("wss://agent-canvas.maxw.app/api/projects/{}/room", head.id);
    let mut request = uri
        .into_client_request()
        .map_err(|_| "Invalid project address.".to_string())?;
    request
        .headers_mut()
        .insert("Origin", ORIGIN.parse().unwrap());
    let mut token = format!("Bearer {}", session.token)
        .parse::<tungstenite::http::HeaderValue>()
        .map_err(|_| "Invalid session.".to_string())?;
    token.set_sensitive(true);
    request.headers_mut().insert("Authorization", token);
    let config = WebSocketConfig::default()
        .max_message_size(Some(4 * 1024 * 1024))
        .max_frame_size(Some(4 * 1024 * 1024));
    let disconnected = || Failure {
        status: 503,
        message: "Live updates paused. Reconnecting…".into(),
    };
    let (mut ws, _) = connect_with_config(request, Some(config), 0).map_err(|e| match e {
        Error::Http(response) if response.status().as_u16() == 401 => Failure {
            status: 401,
            message: "Sign in again to reconnect.".into(),
        },
        _ => disconnected(),
    })?;
    let MaybeTlsStream::Rustls(tls) = ws.get_mut() else {
        return Err(disconnected());
    };
    tls.sock
        .set_read_timeout(Some(Duration::from_millis(125)))
        .map_err(|_| disconnected())?;
    tls.sock
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| disconnected())?;
    let mut sent = Instant::now();
    let mut pending = HashMap::<String, Receipt>::new();
    let mut chats = HashSet::<String>::new();
    ws.send(Message::text(
        json!({"type":"sync","after":head.revision}).to_string(),
    ))
    .map_err(|_| disconnected())?;
    loop {
        while let Ok(cmd) = recv.try_recv() {
            match cmd {
                Command::Stop => {
                    let _ = ws.close(None);
                    return Ok(());
                }
                Command::Active(at) => {
                    active = at;
                    if sent.elapsed() >= HEARTBEAT {
                        ws.send(Message::text(r#"{"type":"active"}"#))
                            .map_err(|_| disconnected())?;
                        sent = Instant::now();
                    }
                }
                Command::Edit { key, packet, reply } => {
                    ws.send(Message::text(packet)).map_err(|_| disconnected())?;
                    pending.insert(key, reply);
                }
            }
        }
        if active.elapsed() >= IDLE {
            let _ = ws.close(None);
            return Ok(());
        }
        let msg = match ws.read() {
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) =>
            {
                continue;
            }
            Err(_) | Ok(Message::Close(_)) => return Err(disconnected()),
            Ok(Message::Text(text)) => text,
            Ok(_) => continue,
        };
        let event: Event = serde_json::from_str(&msg).map_err(|_| disconnected())?;
        match event {
            Event::Ack { mutation_id, head } => {
                if let Some(tx) = pending.remove(&mutation_id) {
                    let _ = tx.send(Ok(head));
                }
            }
            Event::Rejected {
                mutation_id,
                status,
                error,
            } => {
                if let Some(tx) = pending.remove(&mutation_id) {
                    let _ = tx.send(Err(Failure {
                        status,
                        message: error,
                    }));
                }
            }
            Event::Runs { ref runs } => {
                chats.retain(|id| runs.iter().any(|r| r.pending() && &r.id == id));
                for run in runs.iter().filter(|r| r.pending()) {
                    if chats.insert(run.id.clone()) {
                        let frame = json!({"type":"chat","frame":{"type":"resume","id":run.id,"requestId":run.id,"headers":{},"body":{}}});
                        ws.send(Message::text(frame.to_string()))
                            .map_err(|_| disconnected())?;
                    }
                }
                receive(event);
            }
            _ => receive(event),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_is_idempotent_and_step_reset_removes_stale_text() {
        let mut p = Preview::default();
        for seq in [0, 1, 0, 1] {
            p.consume(&json!({"sequence":seq,"chunk":{"type":"text-delta","delta":if seq==0{"A"}else{"B"}}}));
        }
        assert_eq!(p.text, "AB");
        p.consume(&json!({"sequence":2,"chunk":{"type":"data-activity","data":{"phase":"trial","reset":true}}}));
        assert!(p.text.is_empty());
        assert_eq!(p.activity, "Testing a fresh design…");
        use crate::avatar::Mood;
        assert_eq!(p.mood, Mood::Check);
        for (i, (tool, expected)) in [
            ("canvas.inspect_canvas", Mood::Inspect),
            ("edit_layers", Mood::Design),
            ("check_design", Mood::Check),
        ]
        .into_iter()
        .enumerate()
        {
            p.consume(
                &json!({"sequence":3+i, "chunk":{"type":"data-activity","data":{"tool":tool}}}),
            );
            assert_eq!(p.mood, expected);
        }
        p.consume(&json!({"sequence":6,"chunk":{"type":"text-delta","delta":"Done"}}));
        p.consume(&json!({"sequence":5,"chunk":{"type":"data-activity","data":{"tool":"inspect_canvas"}}}));
        assert_eq!(p.mood, Mood::Reply);
    }

    #[test]
    fn trace_replay_replaces_rows_and_discards_an_interrupted_step() {
        let mut p = Preview::default();
        for (seq, index, status) in [
            (0, 0, "running"),
            (1, 0, "complete"),
            (0, 0, "running"),
            (2, 1, "running"),
        ] {
            p.consume(&json!({"sequence":seq,"chunk":{"type":"data-activity","data":{
                "index":index, "item":{"tool":"inspect_canvas","status":status,"title":"Layers","detail":""}
            }}}));
        }
        assert_eq!(p.trace.len(), 2);
        p.consume(&json!({"sequence":3,"chunk":{"type":"data-activity","data":{"reset":true,"traceLength":1}}}));
        assert_eq!(p.trace.len(), 1);
        assert_eq!(p.trace[0].status, canvas_core::ToolStatus::Complete);
    }

    #[test]
    fn parses_edit_ack_and_run() {
        let payload =
            r#"{"type":"ack","mutationId":"m","head":{"revision":3,"id":"p","name":"A"}}"#;
        assert!(
            matches!(serde_json::from_str(payload),Ok(Event::Ack{mutation_id,head}) if mutation_id=="m"&&head.revision==3)
        );
        let payload = r#"{"type":"runs","runs":[{"id":"run","agentId":"123","note":1,"phase":"trial","status":"running","baseRevision":3,"revision":null}]}"#;
        assert!(
            matches!(serde_json::from_str(payload),Ok(Event::Runs{runs}) if runs[0].key()==Some((123,1)))
        );
    }
}
#[cfg(test)]
mod production_test {
    use super::super::network::Pending;
    use super::*;
    use std::io::Read;

    // Run only from apps/web/tests/cloud.mjs --production --desktop. The
    // temporary account token is passed in a private pipe, never in argv.
    #[test]
    #[ignore = "uses an ephemeral integration account on the live project API"]
    fn desktop_live_round_trip() {
        let mut token = String::new();
        std::io::stdin().read_to_string(&mut token).unwrap();
        assert!(!token.is_empty());
        let session = Session {
            email: String::new(),
            token,
        };
        let doc = canvas_core::example::festival();
        let head = Head {
            id: Uuid::new_v4().to_string(),
            name: doc.name.clone(),
            revision: 0,
            ..Default::default()
        };
        let create = Pending::new(&head, 0, &doc);
        let (head, assets) = session.save(&create, HashSet::new(), None).unwrap();
        assert_eq!(head.revision, 1);
        let (report, events) = mpsc::channel();
        let (commands, receiver) = mpsc::channel();
        let writer = Writer(commands);
        let auth = session.clone();
        let project = head.clone();
        let start = Instant::now();
        let worker = std::thread::spawn(move || {
            listen(&auth, &project, start, &receiver, move |event| {
                let _ = report.send(event);
            })
        });
        let next = || {
            events
                .recv_timeout(Duration::from_secs(20))
                .expect("No live response")
        };
        assert!(matches!(next(),Event::Synced{head} if head.revision==1));
        assert!(matches!(next(), Event::Runs { .. }));
        let mut updated = doc.clone();
        updated.name = "Native live test".into();
        let mut change = Pending::new(&head, 1, &updated);
        change.previous = Some(doc.clone());
        let (receipt, _) = session
            .save(&change, assets.clone(), Some(writer.clone()))
            .unwrap();
        assert_eq!(receipt.revision, 2);
        let Event::Edits { entries } = next() else {
            panic!("Expected edits")
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(
            canvas_cloud::changes::apply(&doc, &entries[0].changes).unwrap(),
            updated
        );
        // Retry through HTTPS with exactly the same mutation id.
        assert_eq!(session.save(&change, assets, None).unwrap().0.revision, 2);
        assert_eq!(session.open(&head.id).unwrap().doc, updated);
        worker.join().unwrap().unwrap();
        assert!(start.elapsed() >= IDLE && start.elapsed() < IDLE + Duration::from_secs(5));
        assert!(writer.0.send(Command::Active(Instant::now())).is_err());
    }
}

//! Only blocking workers call this module. A signed Better Auth session is the
//! sole credential sent to the fixed project API. Passwords are never saved.
use canvas_core::{Document, Kind, Layer, MAX_DOCUMENT_BYTES};
use reqwest::blocking::{Client, RequestBuilder, Response};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
    time::Duration,
};
use uuid::Uuid;

pub const ORIGIN: &str = "https://agent-canvas.maxw.app";
const CHUNK: usize = 2 * 1024 * 1024;
const MANIFEST: usize = 3_800_000;
const ACCOUNT: &str = "cloud-session";

#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub email: String,
    pub(super) token: String,
}

#[derive(Clone, Default, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    #[serde(default)]
    pub opened_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
    pub id: String,
    pub name: String,
    pub revision: u64,
}

#[derive(Deserialize)]
struct Remote {
    #[serde(flatten)]
    head: Head,
    document: Document,
}

pub struct Download {
    pub head: Head,
    pub doc: Document,
    pub assets: HashSet<String>,
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub message: String,
    pub status: u16,
}
pub type Result<T> = std::result::Result<T, Failure>;
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { message, status: 0 }
    }
}
impl From<reqwest::Error> for Failure {
    fn from(e: reqwest::Error) -> Self {
        let message = if e.is_timeout() {
            "The cloud took too long to respond."
        } else if e.is_decode() {
            "The server returned an unreadable response."
        } else {
            "Can’t reach Agent Canvas. Check your connection."
        };
        Self {
            message: message.into(),
            status: if e.is_decode() { 422 } else { 503 },
        }
    }
}
impl Failure {
    pub fn retryable(&self) -> bool {
        self.status >= 500 || matches!(self.status, 408 | 429)
    }
}

pub fn client() -> std::result::Result<&'static Client, String> {
    static HTTP: OnceLock<std::result::Result<Client, String>> = OnceLock::new();
    HTTP.get_or_init(|| {
        Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(35))
            .user_agent("AgentCanvas/0.1")
            .build()
            .map_err(|_| "HTTPS is unavailable.".to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn send(request: RequestBuilder) -> Result<Response> {
    let response = request.send()?;
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status().as_u16();
    #[derive(Deserialize)]
    struct Problem {
        error: Option<String>,
        message: Option<String>,
    }
    let message = response
        .json::<Problem>()
        .ok()
        .and_then(|p| p.message.or(p.error))
        .unwrap_or_else(|| match status {
            401 => "Sign in again to reconnect.".into(),
            409 => "Your cloud copy has changed.".into(),
            413 => "Project data is too large. Save a local copy.".into(),
            429 => "Too many requests. Wait a moment and try again.".into(),
            _ => format!("Cloud request failed ({status})."),
        });
    Err(Failure {
        message: message.chars().take(300).collect(),
        status,
    })
}
fn parse<T: DeserializeOwned>(req: RequestBuilder) -> Result<T> {
    Ok(send(req)?.json()?)
}

pub fn sign_in(email: &str, password: &str, invite: Option<&str>) -> Result<Session> {
    let mut payload = serde_json::json!({"email":email,"password":password});
    let url = if invite.is_some() {
        payload["name"] =
            serde_json::Value::String(email.split('@').next().unwrap_or("Designer").to_owned());
        "sign-up/email"
    } else {
        "sign-in/email"
    };
    let mut request = client()?
        .post(format!("{ORIGIN}/api/auth/{url}"))
        .header("origin", ORIGIN)
        .json(&payload);
    if let Some(key) = invite {
        request = request.header("x-canvas-invite", key);
    }
    let response = send(request)?;
    let token = response
        .headers()
        .get("set-auth-token")
        .and_then(|h| h.to_str().ok())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "No signed session received.".to_string())?
        .to_owned();
    Ok(Session {
        email: email.to_string(),
        token,
    })
}

pub(super) fn restore(
    access: super::secrets::Access,
) -> std::result::Result<Option<Session>, String> {
    super::secrets::read(ACCOUNT, access)
}
pub fn remember(session: &Session) -> std::result::Result<(), String> {
    super::secrets::write(ACCOUNT, session)
}
pub fn forget() -> std::result::Result<(), String> {
    super::secrets::delete(ACCOUNT)
}

impl Session {
    fn authorize(&self, req: RequestBuilder) -> RequestBuilder {
        req.bearer_auth(&self.token).header("origin", ORIGIN)
    }
    pub fn sign_out(&self) -> Result<()> {
        send(
            self.authorize(client()?.post(format!("{ORIGIN}/api/auth/sign-out")))
                .json(&serde_json::json!({})),
        )?;
        Ok(())
    }
    pub fn list(&self) -> Result<Vec<Head>> {
        #[derive(Deserialize)]
        struct List {
            projects: Vec<Head>,
        }
        Ok(
            parse::<List>(self.authorize(client()?.get(format!("{ORIGIN}/api/projects"))))?
                .projects,
        )
    }
    pub fn head(&self, id: &str) -> Result<Head> {
        parse(self.authorize(client()?.get(format!("{ORIGIN}/api/projects/{id}?head"))))
    }
    fn download(&self, request: RequestBuilder) -> Result<Download> {
        let Remote { head, mut document } = parse(self.authorize(request))?;
        let assets = hydrate(&mut document, |hash| {
            Ok(
                send(self.authorize(client()?.get(format!("{ORIGIN}/api/assets/{hash}"))))?
                    .text()?,
            )
        })?;
        Ok(Download {
            head,
            doc: document,
            assets,
        })
    }
    pub fn open(&self, id: &str) -> Result<Download> {
        self.download(client()?.get(format!("{ORIGIN}/api/projects/{id}")))
    }
    pub fn agent(&self, head: &Head, agent: u64, note: usize) -> Result<super::room::Run> {
        parse(
            self.authorize(client()?.post(format!("{ORIGIN}/api/projects/{}/runs", head.id)))
                .json(
                    &serde_json::json!({"baseRevision":head.revision,"agentId":agent,"note":note}),
                ),
        )
    }
    pub fn runs(&self, id: &str) -> Result<Vec<super::room::Run>> {
        #[derive(Deserialize)]
        struct Runs {
            runs: Vec<super::room::Run>,
        }
        Ok(parse::<Runs>(
            self.authorize(client()?.get(format!("{ORIGIN}/api/projects/{id}/runs"))),
        )?
        .runs)
    }

    pub fn save(
        &self,
        pending: &Pending,
        mut known: HashSet<String>,
        room: Option<super::room::Writer>,
    ) -> Result<(Head, HashSet<String>)> {
        let mut compact = pending.doc.clone();
        extract(&mut compact, &mut known, |hash, chunk| {
            send(
                self.authorize(client()?.put(format!("{ORIGIN}/api/assets/{hash}")))
                    .body(chunk.to_owned()),
            )?;
            Ok(())
        })?;
        let mut payload = serde_json::json!({"baseRevision":pending.base,"mutationId":pending.key});
        if let Some(mut previous) = pending.previous.clone() {
            extract(&mut previous, &mut known, |_, _| Ok(()))?;
            let edits = canvas_cloud::changes::diff(&previous, &compact)?;
            if edits.len() <= 10_000 {
                payload["changes"] = serde_json::Value::Array(
                    edits.into_iter().map(|op| serde_json::json!(op)).collect(),
                );
                if let Some(agent) = pending.agent {
                    payload["localAgent"] = agent.into();
                }
                if let Some(reply) = room.and_then(|w| w.submit(&pending.key, &payload)) {
                    return Ok((reply?, known));
                }
                if payload.to_string().len() > MANIFEST {
                    payload.as_object_mut().unwrap().remove("changes");
                    payload.as_object_mut().unwrap().remove("localAgent");
                }
            }
        }
        let url = format!("{ORIGIN}/api/projects/{}", pending.id);
        let req = if payload.get("changes").is_some() {
            client()?.patch(url)
        } else {
            payload["document"] = serde_json::json!(compact);
            client()?.put(url)
        };
        let bytes =
            serde_json::to_vec(&payload).map_err(|_| "Couldn’t encode this canvas.".to_string())?;
        if bytes.len() > MANIFEST {
            return Err("Cloud layer data exceeds 3.8 MB. Save a local copy."
                .to_string()
                .into());
        }
        let head = parse(
            self.authorize(req)
                .header("content-type", "application/json")
                .body(bytes),
        )?;
        Ok((head, known))
    }
}

#[derive(Clone)]
pub struct Pending {
    pub id: String,
    pub base: u64,
    pub local: u64,
    key: String,
    pub doc: Document,
    pub previous: Option<Document>,
    pub agent: Option<u64>,
}
impl Pending {
    pub fn new(head: &Head, local: u64, doc: &Document) -> Self {
        Self {
            id: head.id.clone(),
            base: head.revision,
            local,
            key: Uuid::new_v4().to_string(),
            doc: doc.clone(),
            previous: None,
            agent: None,
        }
    }
}

pub(super) fn has_references(doc: &Document) -> bool {
    let mut found = false;
    for page in &doc.pages {
        page.visit(&mut |layer| {
            if let Kind::Image { data_uri, pdf } = &layer.kind {
                found |= data_uri.contains(",~") || pdf.as_ref().is_some_and(|p| p.contains(",~"));
            }
        });
    }
    found
}

fn images(doc: &mut Document, mut f: impl FnMut(&mut Arc<str>) -> Result<()>) -> Result<()> {
    fn visit(node: &mut Layer, f: &mut impl FnMut(&mut Arc<str>) -> Result<()>) -> Result<()> {
        if let Kind::Image { data_uri, pdf } = &mut node.kind {
            f(data_uri)?;
            if let Some(pdf) = pdf {
                f(pdf)?;
            }
        }
        for child in &mut node.children {
            visit(child, f)?;
        }
        Ok(())
    }
    for page in &mut doc.pages {
        visit(page, &mut f)?;
    }
    Ok(())
}
pub(super) fn digest(chunk: &str) -> String {
    {
        use std::fmt::Write;
        let mut out = String::with_capacity(64);
        for b in Sha256::digest(chunk.as_bytes()) {
            let _ = write!(out, "{b:02x}");
        }
        out
    }
}

pub(super) fn extract(
    doc: &mut Document,
    known: &mut HashSet<String>,
    mut upload: impl FnMut(&str, &str) -> Result<()>,
) -> Result<()> {
    doc.validate()?;
    images(doc, |uri| {
        let (header, content) = uri
            .split_once(',')
            .ok_or_else(|| "Bad image.".to_string())?;
        let mut hashes = Vec::new();
        for part in content.as_bytes().chunks(CHUNK) {
            let part = std::str::from_utf8(part).map_err(|_| "Bad image.".to_string())?;
            let hash = digest(part);
            if !known.contains(&hash) {
                upload(&hash, part)?;
                known.insert(hash.clone());
            }
            hashes.push(hash);
        }
        *uri = Arc::from(format!("{header},~{}", hashes.join(".")));
        Ok(())
    })
}

pub(super) fn hydrate(
    doc: &mut Document,
    mut fetch: impl FnMut(&str) -> Result<String>,
) -> Result<HashSet<String>> {
    let mut cache = HashMap::<String, String>::new();
    let mut total = 0usize;
    images(doc, |uri| {
        let Some((header, refs)) = uri.split_once(",~") else {
            return Ok(());
        };
        let mut data = format!("{header},");
        for hash in refs.split('.') {
            if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("Bad image reference.".to_string().into());
            }
            if !cache.contains_key(hash) {
                let part = fetch(hash)?;
                if part.len() > CHUNK || digest(&part) != hash {
                    return Err("Image integrity check failed.".to_string().into());
                }
                cache.insert(hash.into(), part);
            }
            let part = &cache[hash];
            total += part.len();
            if total > MAX_DOCUMENT_BYTES {
                return Err("Project images exceed the size limit.".to_string().into());
            }
            data.push_str(part);
        }
        *uri = Arc::from(data);
        Ok(())
    })?;
    doc.validate()?;
    Ok(cache.into_keys().collect())
}
impl Session {
    pub fn thumbnail(&self, id: Uuid) -> Result<Vec<u8>> {
        let data =
            send(self.authorize(client()?.get(format!("{ORIGIN}/api/projects/{id}/preview"))))?
                .bytes()?;
        Ok(data.to_vec())
    }
    pub fn opened(&self, id: &str) -> Result<()> {
        send(
            self.authorize(client()?.post(format!("{ORIGIN}/api/projects/{id}")))
                .json(&serde_json::json!({"action":"open"})),
        )?;
        Ok(())
    }
    pub fn manage(
        &self,
        id: Uuid,
        revision: u64,
        action: crate::library::Action,
        name: String,
    ) -> Result<()> {
        use crate::library::Action;
        let url = format!("{ORIGIN}/api/projects/{id}");
        let mut data = serde_json::json!({"baseRevision":revision});
        let req = if action == Action::Delete {
            client()?.delete(url)
        } else {
            data["name"] = name.into();
            data["mutationId"] = Uuid::new_v4().to_string().into();
            data["action"] = if action == Action::Rename {
                "rename".into()
            } else {
                data["target"] = Uuid::new_v4().to_string().into();
                "duplicate".into()
            };
            client()?.post(url)
        };
        send(self.authorize(req).json(&data))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas_core::Rect;

    fn image_doc() -> Document {
        let mut doc = Document::new("Images");
        let data_uri: Arc<str> = format!("data:image/png;base64,{}AA==", "Q".repeat(CHUNK)).into();
        for _ in 0..2 {
            doc.insert(
                1,
                Layer::new(
                    Kind::Image {
                        data_uri: data_uri.clone(),
                        pdf: None,
                    },
                    Rect::new(10., 10., 30., 30.),
                ),
            )
            .unwrap();
        }
        doc
    }

    #[test]
    fn chunk_round_trip_reuses_uploads_and_detects_corruption() {
        let original = image_doc();
        let mut packed = original.clone();
        let mut cache = HashSet::new();
        let mut chunks = HashMap::new();
        extract(&mut packed, &mut cache, |hash, part| {
            assert!(chunks.insert(hash.to_owned(), part.to_owned()).is_none());
            Ok(())
        })
        .unwrap();
        assert_eq!(chunks.len(), 2);
        let mut retry = original.clone();
        extract(&mut retry, &mut cache, |_, _| panic!("Already uploaded")).unwrap();
        assert_eq!(packed, retry);
        assert!(hydrate(&mut retry, |_| Ok("corrupted".into())).is_err());
        let fetched = hydrate(&mut packed, |hash| Ok(chunks.remove(hash).unwrap())).unwrap();
        assert!(chunks.is_empty());
        assert_eq!(cache, fetched);
        assert_eq!(original, packed);
    }

    #[test]
    fn retries_keep_their_identity_and_new_edits_get_new_ids() {
        let head = Head {
            id: Uuid::new_v4().to_string(),
            name: "Brand".into(),
            revision: 4,
            ..Default::default()
        };
        let doc = Document::new("Brand");
        let first = Pending::new(&head, 2, &doc);
        let retry = first.clone();
        let second = Pending::new(&head, 3, &doc);
        assert_eq!(retry.key, first.key);
        assert_ne!(retry.key, second.key);
        assert_eq!(retry.base, 4);
        assert_eq!(retry.local, 2);
    }
}

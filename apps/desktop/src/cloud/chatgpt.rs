//! Sign in with ChatGPT for an open-source, locally hosted client. The
//! loopback callback, OAuth grants, plan catalog and model calls stay on Mac.
use super::{Job, network::client, secrets};
use crate::{state::Studio, theme::*};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use reqwest::Url;
use rune::{El, PopupItem, PopupMenu, Tx, row};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const KEY: &str = "chatgpt-registrations-v1";
const ISSUER: &str = "https://auth.openai.com";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const RESOURCE: &str = "https://api.openai.com/v1";
const DIRECT: &str = "chatgpt.tokens.use.direct";
const NEW_CLIENT: &str = "dynamic_agent_client";
const PATH: &str = "/auth/callback";
const OFFLINE: &str = "Could not reach OpenAI. Check your connection.";
const AGAIN: &str = "Reconnect ChatGPT in Settings to use this model.";

#[derive(Serialize, Deserialize, Default)]
struct Vault {
    host: String,
    accounts: Vec<Registration>,
    active: Option<usize>,
}
#[derive(Serialize, Deserialize)]
struct Registration {
    client: String,
    sub: String,
    email: String,
    tokens: Option<Tokens>,
}
#[derive(Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: String,
    expiry: u64,
}
#[derive(Deserialize)]
struct Grant {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
    scope: Option<String>,
    id_token: Option<String>,
}
#[derive(Deserialize)]
struct Claims {
    sub: String,
    email: Option<String>,
    nonce: String,
}
#[derive(Clone, Deserialize)]
pub struct Model {
    pub slug: String,
    pub display_name: String,
    visibility: String,
}
// The open window owns only the short-lived access token. A worker gets a
// weak reference so changing profiles invalidates its next tool step. The
// refresh token stays in Keychain and is read under the rotation lock.
struct AccessToken {
    value: String,
    expiry: u64,
}
pub(super) struct Authorization {
    pub identity: String,
    token: Weak<Mutex<AccessToken>>,
}
impl Authorization {
    pub fn bearer(&self) -> Result<String, String> {
        let session = self.token.upgrade().ok_or(AGAIN)?;
        let mut cached = session.lock().map_err(|_| AGAIN)?;
        if cached.expiry <= now() + 60 {
            *cached = renew(&self.identity)?;
        }
        Ok(cached.value.clone())
    }
}
impl Registration {
    fn identity(&self) -> String {
        super::network::digest(&format!("{}:{}", self.client, self.sub))
    }
}
impl Tokens {
    fn access(&self) -> AccessToken {
        AccessToken {
            value: self.access.clone(),
            expiry: self.expiry,
        }
    }
}
#[derive(Default)]
pub struct Profile {
    session: Option<(String, Arc<Mutex<AccessToken>>)>,
    pub models: Vec<Model>,
    pub error: Option<String>,
    labels: Vec<(String, bool)>,
    active: Option<usize>,
    cancel: Option<Arc<AtomicBool>>,
    confirmation: bool,
    pub(super) locked: bool,
}
impl Profile {
    pub fn connected(&self) -> bool {
        self.session.is_some()
    }
    pub(super) fn authorization(&self) -> Option<Authorization> {
        let (identity, session) = self.session.as_ref()?;
        Some(Authorization {
            identity: identity.clone(),
            token: Arc::downgrade(session),
        })
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn fresh() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

// A rotating refresh token can only be used once. Serialize replacements
// across app windows and app processes without ever writing a token to disk.
fn lock() -> Result<File, String> {
    let dir = std::path::PathBuf::from(std::env::var_os("HOME").ok_or("No home folder.")?)
        .join("Library/Application Support/Agent Canvas");
    std::fs::create_dir_all(&dir).map_err(|_| "Cannot open the Agent Canvas folder.")?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("login.lock"))
        .map_err(|_| "Cannot lock login.")?;
    file.lock().map_err(|_| "Cannot lock login.")?;
    Ok(file)
}
impl Vault {
    fn read() -> Result<Self, String> {
        Ok(secrets::read(KEY, secrets::Access::Silent)?.unwrap_or_default())
    }
    fn persist(&self) -> Result<(), String> {
        secrets::write(KEY, self)
    }
    fn profile(&self) -> Profile {
        Profile {
            session: self.active.and_then(|i| {
                let account = self.accounts.get(i)?;
                let tokens = account.tokens.as_ref()?;
                Some((account.identity(), Arc::new(Mutex::new(tokens.access()))))
            }),
            active: self.active,
            labels: self
                .accounts
                .iter()
                .enumerate()
                .map(|(i, a)| (format!("{}  ·  {}", a.email, i + 1), a.tokens.is_some()))
                .collect(),
            ..Default::default()
        }
    }
}

pub(super) fn restore(access: secrets::Access) -> Result<Profile, String> {
    let vault: Vault = secrets::read(KEY, access)?.unwrap_or_default();
    Ok(vault.profile())
}

struct Attempt {
    host: String,
    client: Option<String>,
    nonce: String,
    verifier: String,
    state: String,
    callback: String,
}

impl Attempt {
    fn new(host: String, client: Option<String>, port: u16) -> Self {
        Self {
            host,
            client,
            nonce: fresh(),
            verifier: fresh(),
            state: fresh(),
            callback: format!("http://127.0.0.1:{port}{PATH}"),
        }
    }
    fn url(&self) -> Url {
        let mut url = Url::parse("https://auth.openai.com/api/accounts/authorize").unwrap();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()));
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.client.as_deref().unwrap_or(NEW_CLIENT)),
            ("ext_agent_host_id", self.host.as_str()),
            ("response_type", "code"),
            ("redirect_uri", self.callback.as_str()),
            (
                "scope",
                "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
            ),
            ("resource", RESOURCE),
            ("state", self.state.as_str()),
            ("nonce", self.nonce.as_str()),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
        if self.client.is_none() {
            url.query_pairs_mut()
                .append_pair("agent_name_hint", "Agent Canvas");
        }
        url
    }
    fn callback(&self, target: &str) -> Option<Result<(String, String), String>> {
        if !target.starts_with("/auth/callback?") {
            return None;
        }
        let url = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
        let field = |name: &str| {
            let mut values = url.query_pairs().filter(|(key, _)| key == name);
            let one = values.next()?.1.into_owned();
            if values.next().is_some() || one.is_empty() {
                None
            } else {
                Some(one)
            }
        };
        if field("state").as_deref() != Some(&self.state) {
            return None;
        }
        if field("error").is_some() {
            return Some(Err("ChatGPT authorization was declined.".into()));
        }
        let issued = field("client_id").or_else(|| self.client.clone());
        let Some(id) = issued
            .filter(|id| id != NEW_CLIENT && self.client.as_ref().is_none_or(|prev| prev == id))
        else {
            return Some(Err(
                "The ChatGPT registration did not match this sign-in.".into()
            ));
        };
        Some(
            field("code")
                .map(|code| (code, id))
                .ok_or_else(|| "Missing authorization code.".into()),
        )
    }
    fn wait(&self, listener: TcpListener, cancel: &AtomicBool) -> Result<(String, String), String> {
        listener
            .set_nonblocking(true)
            .map_err(|_| "Could not start sign-in.")?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(240) {
            if cancel.load(Ordering::Relaxed) {
                return Err("Login cancelled.".into());
            }
            match listener.accept() {
                Ok((mut connection, addr)) => {
                    if !addr.ip().is_loopback() {
                        continue;
                    }
                    let _ = connection.set_nonblocking(false);
                    let _ = connection.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut reader = BufReader::new((&connection).take(32_768));
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || !line.starts_with("GET ") {
                        continue;
                    }
                    let result = line
                        .split_whitespace()
                        .nth(1)
                        .and_then(|path| self.callback(path));
                    let (status, body) = if result.is_some() {
                        (
                            "200 OK",
                            "Return to Agent Canvas to finish signing in. You can close this tab.",
                        )
                    } else {
                        (
                            "400 Bad Request",
                            "This sign-in request is no longer valid.",
                        )
                    };
                    let _ = write!(
                        connection,
                        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    if let Some(res) = result {
                        return res;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(80))
                }
                Err(_) => return Err("Sign-in listener failed.".into()),
            }
        }
        Err("ChatGPT sign-in timed out.".into())
    }
}
fn verify_identity(token: &str, client_id: &str, nonce: &str) -> Result<Claims, String> {
    const INVALID: &str = "Could not validate the ChatGPT account.";
    let header = decode_header(token).map_err(|_| INVALID)?;
    if header.alg != Algorithm::RS256 {
        return Err(INVALID.into());
    }
    let keys = client()?
        .get("https://auth.openai.com/.well-known/jwks.json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json::<JwkSet>())
        .map_err(|_| OFFLINE)?;
    let key = keys
        .find(header.kid.as_deref().ok_or(INVALID)?)
        .ok_or(INVALID)?;
    let key = DecodingKey::from_jwk(key).map_err(|_| INVALID)?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[ISSUER]);
    validation.set_audience(&[client_id]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.leeway = 10;
    let claims = decode::<Claims>(token, &key, &validation)
        .map_err(|_| INVALID)?
        .claims;
    if claims.nonce != nonce || claims.sub.is_empty() {
        return Err(INVALID.into());
    }
    Ok(claims)
}
fn exchange(form: &[(&str, &str)], initial: bool) -> Result<Grant, String> {
    let response = client()?
        .post(TOKEN)
        .form(form)
        .send()
        .map_err(|_| OFFLINE)?;
    if !response.status().is_success() {
        return Err(AGAIN.into());
    }
    let grant: Grant = response.json().map_err(|_| AGAIN)?;
    if !grant.scope.as_deref().map_or(!initial, |v| {
        v.split_whitespace().any(|scope| scope == DIRECT)
    }) {
        return Err("Your ChatGPT account didn’t grant plan usage. Reconnect and allow access to use subscription models.".into());
    }
    Ok(grant)
}
impl Grant {
    fn tokens(self) -> Tokens {
        Tokens {
            access: self.access_token,
            refresh: self.refresh_token,
            expiry: now().saturating_add(self.expires_in),
        }
    }
}
fn login(
    handle: rune::AppHandle<Studio>,
    index: Option<usize>,
    cancel: Arc<AtomicBool>,
) -> Result<Profile, String> {
    let (host, previous) = {
        let _guard = lock()?;
        let mut v = Vault::read()?;
        if v.host.is_empty() {
            v.host = format!("urn:uuid:{}", Uuid::new_v4());
            v.persist()?;
        }
        let previous = index
            .and_then(|i| v.accounts.get(i))
            .map(|a| a.client.clone());
        (v.host, previous)
    };
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "Could not start the login listener.")?;
    let port = listener
        .local_addr()
        .map_err(|_| "Missing callback address.")?
        .port();
    let flow = Attempt::new(host, previous, port);
    let url = flow.url();
    let stop = cancel.clone();
    handle.update(move |s: &mut Studio, tx: &mut Tx| {
        if s.cloud.busy != Some(Job::ChatLogin) || tx.open_url_redacted(url.as_str()).is_err() {
            stop.store(true, Ordering::Relaxed);
        }
    });
    let (code, id) = flow.wait(listener, &cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Login cancelled.".into());
    }
    let grant = exchange(
        &[
            ("grant_type", "authorization_code"),
            ("client_id", &id),
            ("code", &code),
            ("code_verifier", &flow.verifier),
            ("redirect_uri", &flow.callback),
            ("resource", RESOURCE),
        ],
        true,
    )?;
    let claims = verify_identity(grant.id_token.as_deref().ok_or(AGAIN)?, &id, &flow.nonce)?;
    let mut profile = {
        let _guard = lock()?;
        let mut v = Vault::read()?;
        if v.host != flow.host || cancel.load(Ordering::Relaxed) {
            return Err("Login cancelled.".into());
        }
        let position = v.accounts.iter().position(|a| a.client == id);
        if index.is_some() && position != index {
            return Err("The account changed during sign-in.".into());
        }
        let account = Registration {
            client: id,
            sub: claims.sub,
            email: claims.email.unwrap_or_else(|| "ChatGPT".to_owned()),
            tokens: Some(grant.tokens()),
        };
        if let Some(i) = position {
            if v.accounts[i].sub != account.sub {
                return Err("Sign in to the same ChatGPT account or add another.".into());
            }
            v.accounts[i] = account;
            v.active = Some(i);
        } else {
            v.active = Some(v.accounts.len());
            v.accounts.push(account);
        }
        v.persist()?;
        v.profile()
    };
    profile.confirmation = true;
    Ok(profile)
}

fn renew(expected: &str) -> Result<AccessToken, String> {
    let _guard = lock()?;
    let mut v = Vault::read()?;
    let account = v.accounts.get_mut(v.active.ok_or(AGAIN)?).ok_or(AGAIN)?;
    if expected != account.identity() {
        return Err(AGAIN.into());
    }
    let tokens = account.tokens.as_mut().ok_or(AGAIN)?;
    if tokens.expiry > now() + 60 {
        return Ok(tokens.access());
    }
    let grant = exchange(
        &[
            ("grant_type", "refresh_token"),
            ("client_id", &account.client),
            ("refresh_token", &tokens.refresh),
            ("resource", RESOURCE),
        ],
        false,
    )?;
    *tokens = grant.tokens();
    let access = tokens.access();
    v.persist()?;
    Ok(access)
}

fn logout() -> Result<Profile, String> {
    let _guard = lock()?;
    let mut v = Vault::read()?;
    let account = v.accounts.get_mut(v.active.ok_or(AGAIN)?).ok_or(AGAIN)?;
    let tokens = account.tokens.take().ok_or(AGAIN)?;
    let mut revoked = false;
    for i in 0..3 {
        let request = client()?
            .post("https://auth.openai.com/api/accounts/oauth/revoke")
            .timeout(Duration::from_secs(6))
            .form(&[
                ("token", tokens.refresh.as_str()),
                ("token_type_hint", "refresh_token"),
                ("client_id", &account.client),
            ])
            .send();
        match request {
            Ok(response) if response.status().as_u16() == 200 => {
                revoked = true;
                break;
            }
            Ok(response) if response.status().is_client_error() => break,
            _ => std::thread::sleep(Duration::from_millis(250 << i)),
        }
    }
    v.active = None;
    v.persist()?;
    let mut profile = v.profile();
    if !revoked {
        profile.error =
            Some("Signed out here. Open ChatGPT Settings to confirm disconnection.".into());
    }
    Ok(profile)
}

fn catalog(auth: &Authorization) -> Result<Vec<Model>, String> {
    #[derive(Deserialize)]
    struct Catalog {
        models: Vec<Model>,
    }
    let response = client()?
        .get(format!("{RESOURCE}/models"))
        .bearer_auth(auth.bearer()?)
        .send()
        .map_err(|_| OFFLINE)?;
    if response.status().as_u16() == 401 {
        return Err(AGAIN.into());
    }
    let data: Catalog = response
        .error_for_status()
        .and_then(|r| r.json())
        .map_err(|_| "Could not load ChatGPT models.")?;
    let models: Vec<_> = data
        .models
        .into_iter()
        .filter(|m| m.visibility == "list")
        .collect();
    if models.is_empty() {
        return Err("No models were returned for this subscription.".into());
    }
    Ok(models)
}

impl Studio {
    fn activate_chat(&mut self, result: Result<Profile, String>) {
        self.cloud.chat.cancel = None;
        match result {
            Ok(v) => {
                self.cloud.chat = v;
                if self.cloud.chat.connected() {
                    self.refresh_models();
                    self.resume_local();
                }
            }
            Err(e) => self.cloud.chat.error = Some(e),
        }
    }
    pub(super) fn refresh_models(&mut self) {
        let Some(auth) = self.cloud.chat.authorization() else {
            return;
        };
        self.job(
            Job::Models,
            move || catalog(&auth),
            |s, result, _| match result {
                Ok(models) => {
                    s.cloud.chat.models = models;
                    s.cloud.chat.error = None;
                }
                Err(e) => s.cloud.chat.error = Some(e),
            },
        );
    }
    fn chat_login(&mut self, index: Option<usize>) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.cloud.busy.is_some() {
            return;
        }
        self.cloud.chat.error = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cloud.chat.cancel = Some(cancel.clone());
        self.job(
            Job::ChatLogin,
            move || login(handle, index, cancel),
            |s, result, _| s.activate_chat(result),
        );
    }
    fn choose_account(&mut self, tx: &mut Tx) {
        let mut menu = PopupMenu::new();
        for (i, (label, _)) in self.cloud.chat.labels.iter().enumerate() {
            menu = menu.item(
                PopupItem::new(i.to_string(), label).checked(self.cloud.chat.active == Some(i)),
            );
        }
        menu = menu
            .separator()
            .item(PopupItem::new("add", "Add ChatGPT account…"));
        tx.popup_menu(menu, "chat-account", |s: &mut Studio, value, _| {
            if value == Some("add") {
                s.chat_login(None);
                return;
            }
            let Some(index) = value.and_then(|s| s.parse::<usize>().ok()) else {
                return;
            };
            if s.cloud.chat.labels.get(index).is_some_and(|v| v.1) {
                s.job(
                    Job::ChatLogin,
                    move || {
                        let _guard = lock()?;
                        let mut v = Vault::read()?;
                        if !v.accounts.get(index).is_some_and(|a| a.tokens.is_some()) {
                            return Err(AGAIN.into());
                        }
                        v.active = Some(index);
                        v.persist()?;
                        Ok(v.profile())
                    },
                    |s, result, _| s.activate_chat(result),
                );
            } else {
                s.chat_login(Some(index));
            }
        });
    }
}

impl Profile {
    pub fn cancel_login(&mut self) {
        if let Some(stop) = self.cancel.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

pub fn settings(s: &Studio, t: Theme, mut body: El) -> El {
    let chat = &s.cloud.chat;
    let busy = s.cloud.busy.is_some();
    let active = chat.active.and_then(|i| chat.labels.get(i));
    body=body.child(t.caption("Use subscription models on this Mac. Agent Canvas sends requests directly to OpenAI. Cloud projects still sync the chat and artwork.").w_full().wrap());
    if chat.locked {
        if let Some(e) = &chat.error {
            body = body.child(label(e, 12., 465., t.danger).wrap().w_full());
        }
        return body.child(
            t.action("unlock-chat", "Use saved ChatGPT login…", false)
                .w_full()
                .disabled(busy)
                .help("Ask Keychain for your ChatGPT login")
                .on_press(|s: &mut Studio| {
                    s.job(
                        Job::ChatLogin,
                        || restore(secrets::Access::UserRequested),
                        |s, result, _| s.activate_chat(result),
                    )
                }),
        );
    }
    if chat.confirmation && chat.connected() {
        body=body.child(label("Your ChatGPT plan is connected. Choose a subscription model in an agent tab to use it.",12.,510.,t.accent).w_full().wrap());
    }
    if let Some(e) = &chat.error {
        body = body.child(label(e, 12., 465., t.danger).wrap().w_full());
    }
    if s.cloud.busy == Some(Job::ChatLogin) {
        return body.child(
            row()
                .center_y()
                .w_full()
                .child(t.caption("Finish sign-in in your browser…"))
                .child(spacer())
                .child(
                    t.action("cancel-login", "Cancel", false)
                        .on_press(|s: &mut Studio| s.cloud.chat.cancel_login()),
                ),
        );
    }
    if !chat.labels.is_empty() {
        let name = active.map_or("Choose an account…", |a| a.0.as_str());
        body = body.child(
            row()
                .center_y()
                .w_full()
                .gap(8.)
                .child(
                    t.action("chat-account", name, false)
                        .min_w(0.)
                        .shrink()
                        .disabled(busy)
                        .on_press(Studio::choose_account),
                )
                .child(spacer())
                .children(active.map(|_| {
                    t.action("chat-logout", "Sign out", false)
                        .disabled(busy)
                        .on_press(|s: &mut Studio| {
                            s.job(Job::ChatLogout, logout, |s, result, _| {
                                s.activate_chat(result)
                            })
                        })
                })),
        );
    }
    if !chat.connected() {
        let index = (chat.labels.len() == 1).then_some(0);
        body = body.child(
            t.action("chat-login", "Continue with ChatGPT", false)
                .w_full()
                .h(38.)
                .disabled(busy)
                .on_press(move |s: &mut Studio| s.chat_login(index)),
        );
    } else {
        body = body.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(t.action("chat-usage", "Manage usage", false).on_press(
                    |_: &mut Studio, tx: &mut Tx| {
                        let _ = tx.open_url("https://chatgpt.com/settings/usage");
                    },
                ))
                .child(spacer())
                .child(
                    t.action(
                        "chat-refresh",
                        if busy { "Loading…" } else { "Refresh models" },
                        false,
                    )
                    .disabled(busy)
                    .on_press(Studio::refresh_models),
                ),
        );
    }
    body
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_tool_steps_reuse_only_the_selected_profiles_unexpired_token() {
        let profile = Vault {
            accounts: vec![Registration {
                client: "fixture".into(),
                sub: "one".into(),
                email: "a@example.test".into(),
                tokens: Some(Tokens {
                    access: "temporary".into(),
                    refresh: "unused".into(),
                    expiry: now() + 3600,
                }),
            }],
            active: Some(0),
            ..Default::default()
        }
        .profile();
        let auth = profile.authorization().unwrap();
        for _ in 0..12 {
            assert_eq!(auth.bearer().unwrap(), "temporary");
        }
        drop(profile);
        assert!(auth.bearer().is_err());
    }

    #[test]
    fn consent_url_and_callback_are_bound_to_this_attempt() {
        let flow = Attempt::new("urn:uuid:sample".to_string(), None, 59103);
        let url = flow.url();
        let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(params["client_id"], NEW_CLIENT);
        assert_eq!(
            params["redirect_uri"],
            "http://127.0.0.1:59103/auth/callback"
        );
        assert_eq!(params["resource"], RESOURCE);
        assert!(params["scope"].split_whitespace().any(|v| v == DIRECT));
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(
            params["code_challenge"],
            URL_SAFE_NO_PAD.encode(Sha256::digest(flow.verifier.as_bytes()))
        );
        assert!(!url.as_str().contains(&flow.verifier));
        assert_ne!(flow.state, flow.nonce);
        let base = format!("{PATH}?state={}&code=test", flow.state);
        assert!(flow.callback("/favicon.ico").is_none());
        assert!(
            flow.callback(&format!("{PATH}?state=invalid&code=test"))
                .is_none()
        );
        assert!(
            flow.callback(&format!("{base}&state={}", flow.state))
                .is_none()
        );
        assert!(flow.callback(&base).unwrap().is_err());
        assert!(
            flow.callback(&format!("{base}&client_id={NEW_CLIENT}"))
                .unwrap()
                .is_err()
        );
        assert!(
            flow.callback(&format!("{base}&client_id=issued&code=twice"))
                .unwrap()
                .is_err()
        );
        assert_eq!(
            flow.callback(&format!("{base}&client_id=issued"))
                .unwrap()
                .unwrap(),
            ("test".to_string(), "issued".to_string())
        );
    }

    #[test]
    fn returning_login_cannot_change_the_registration() {
        let flow = Attempt::new(
            "urn:uuid:host".into(),
            Some("registered".to_string()),
            51403,
        );
        let url = flow.url();
        assert!(!url.as_str().contains("agent_name_hint"));
        let base = format!("{PATH}?state={}", flow.state);
        assert!(
            flow.callback(&format!("{base}&error=access_denied"))
                .unwrap()
                .is_err()
        );
        assert!(
            flow.callback(&format!("{base}&code=test&client_id=other"))
                .unwrap()
                .is_err()
        );
        assert_eq!(
            flow.callback(&format!("{base}&code=test"))
                .unwrap()
                .unwrap()
                .1,
            "registered"
        );
    }
}

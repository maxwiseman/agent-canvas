//! Project sync is revision driven. Jobs use immutable snapshots and one writer
//! per open document. A late response never overwrites a different document.
mod cache;
mod chatgpt;
mod library;
mod live;
pub use live::Progress;
mod local;
mod model;
mod network;
mod room;
mod secrets;
mod ui;
use crate::{files::Request, state::Studio};
use canvas_core::{AgentModel, Document, Id, Note};
use network::{Download, Failure, Head, Pending, Session};
use rune::{TextEdit, Tx};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::mpsc,
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Initialize,
    Restore,
    SignIn,
    SignOut,
    List,
    Open,
    Save,
    Poll,
    Agent,
    ChatLogin,
    ChatLogout,
    Models,
}

struct Link {
    head: Head,
    // Which local history entry corresponds to the current remote revision?
    saved: Option<u64>,
    base: Option<Document>,
    owner: String,
    actor: Option<Id>,
    refresh: bool,
    pending: Option<Pending>,
    assets: HashSet<String>,
    failures: u32,
    blocked: bool,
    conflict: bool,
}
impl Link {
    fn new(
        owner: String,
        head: Head,
        saved: Option<u64>,
        base: Option<Document>,
        assets: HashSet<String>,
    ) -> Self {
        Self {
            head,
            owner,
            saved,
            base,
            actor: None,
            refresh: false,
            pending: None,
            assets,
            failures: 0,
            blocked: false,
            conflict: false,
        }
    }
    fn dirty(&self, revision: u64) -> bool {
        self.saved != Some(revision) || self.pending.is_some()
    }
}

#[derive(Clone)]
struct Prompt {
    agent: Id,
    index: usize,
    note: Note,
    model: AgentModel,
}
impl Prompt {
    fn current(&self, doc: &Document) -> bool {
        doc.agent(self.agent)
            .is_some_and(|a| a.model == self.model && a.notes.get(self.index) == Some(&self.note))
    }
}

pub struct Cloud {
    pub visible: bool,
    pub settings: bool,
    session: Option<Session>,
    login_locked: bool,
    projects: Vec<Head>,
    link: Option<Link>,
    queue: VecDeque<Prompt>,
    live: live::Connection,
    runs: Vec<room::Run>,
    previews: HashMap<String, room::Preview>,
    local_id: Option<Uuid>,
    local_text: String,
    local_trace: Vec<canvas_core::ToolActivity>,
    local_mood: crate::avatar::Mood,
    completion: Option<(Document, local::Completion)>,
    document_id: Uuid,
    pub running: Option<(Id, usize)>,
    failed: Option<(Id, usize, String)>,
    clock: Option<mpsc::Sender<Duration>>,
    serial: u64,
    busy: Option<Job>,
    error: Option<String>,
    email: TextEdit,
    password: TextEdit,
    invite: TextEdit,
    pub(super) join: bool,
    pub chat: chatgpt::Profile,
}

impl Default for Cloud {
    fn default() -> Self {
        Self {
            visible: false,
            settings: false,
            session: None,
            login_locked: false,
            projects: vec![],
            link: None,
            queue: VecDeque::new(),
            running: None,
            failed: None,
            clock: None,
            live: Default::default(),
            runs: vec![],
            previews: HashMap::new(),
            local_id: None,
            local_text: String::new(),
            local_trace: vec![],
            local_mood: Default::default(),
            completion: None,
            document_id: Uuid::new_v4(),
            serial: 0,
            busy: None,
            error: None,
            email: TextEdit::new(""),
            password: TextEdit::new("").secure(),
            invite: TextEdit::new("").secure(),
            join: false,
            chat: Default::default(),
        }
    }
}
impl Cloud {
    pub fn unsynced(&self, revision: u64) -> bool {
        self.link.as_ref().is_some_and(|link| link.dirty(revision))
    }
    pub fn latest_agent(&self, doc: &Document) -> Option<Id> {
        // A slow run can finish after a newer prompt. Prefer the most recent
        // starting revision, keeping the server's newest-first order on ties.
        self.runs
            .iter()
            .rev()
            .filter_map(|run| {
                let (id, index) = run.key()?;
                doc.agent(id)?.notes.get(index)?;
                Some((run.base_revision, id))
            })
            .max_by_key(|&(revision, _)| revision)
            .map(|(_, id)| id)
    }
    pub fn connected(&self) -> bool {
        self.session.is_some() && self.link.is_some()
    }
    pub fn can_run(&self, model: &canvas_core::AgentModel) -> bool {
        if model.local() {
            self.chat.connected()
        } else {
            self.connected()
        }
    }
    pub fn linked(&self) -> bool {
        self.link.is_some()
    }
    pub fn authenticated(&self) -> bool {
        self.session.is_some()
    }
    pub fn detach(&mut self) {
        self.serial += 1;
        self.link = None;
        // Startup account discovery belongs to the app and can finish after File > Open.
        self.busy = self.busy.filter(|job| *job == Job::Initialize);
        self.queue.clear();
        self.live.detach();
        self.runs.clear();
        self.previews.clear();
        self.document_id = Uuid::new_v4();
        self.local_id = None;
        self.local_text.clear();
        self.local_trace.clear();
        self.completion = None;
        self.running = None;
        self.failed = None;
        self.error = None;
        self.dismiss();
    }
    pub fn dismiss(&mut self) {
        self.chat.cancel_login();
        self.visible = false;
        self.settings = false;
        self.password = TextEdit::new("").secure();
        self.invite = TextEdit::new("").secure();
    }
    fn wake(&self, millis: u64) {
        if let Some(c) = &self.clock {
            let _ = c.send(Duration::from_millis(millis));
        }
    }
    pub fn initialize(&mut self, handle: rune::AppHandle<Studio>) {
        let (send, recv) = mpsc::channel();
        self.clock = Some(send);
        let worker = handle.clone();
        let _ = std::thread::Builder::new()
            .name("Canvas autosave".into())
            .spawn(move || {
                // A burst of commits only resets the deadline. No wakeups or UI
                // polling are needed when a local project is idle.
                while let Ok(mut delay) = recv.recv() {
                    while let Ok(next) = recv.recv_timeout(delay) {
                        delay = next;
                    }
                    worker.update(|s: &mut Studio, tx: &mut Tx| s.pump(tx));
                }
            });
        self.busy = Some(Job::Initialize);
        let _ = rune::task::spawn("Restore accounts", move || {
            let login = network::restore(secrets::Access::Silent);
            let chat = chatgpt::restore(secrets::Access::Silent);
            handle.update(move |s: &mut Studio, _: &mut Tx| {
                if s.cloud.busy != Some(Job::Initialize) {
                    return;
                }
                s.cloud.busy = None;
                match login {
                    Ok(v) => s.cloud.session = v,
                    Err(_) => s.cloud.login_locked = true,
                }
                match chat {
                    Ok(profile) => s.cloud.chat = profile,
                    Err(_) => s.cloud.chat.locked = true,
                }
                if s.library.visible {
                    s.refresh_cloud_cards();
                }
                if s.cloud.chat.connected() {
                    s.refresh_models();
                    s.resume_local();
                } else if s.cloud.session.is_some() && s.cloud.visible && !s.library.visible {
                    s.list_projects();
                }
            });
        });
    }
    fn remember_head(&mut self, head: Head) {
        self.projects.retain(|p| p.id != head.id);
        self.projects.insert(0, head);
    }
    pub fn queued(&self, id: Id, index: usize) -> bool {
        self.running == Some((id, index))
            || self
                .runs
                .iter()
                .any(|r| r.pending() && r.key() == Some((id, index)))
            || self.queue.iter().any(|p| p.agent == id && p.index == index)
    }
    pub fn agent_error(&self, id: Id, index: usize) -> Option<&str> {
        self.failed
            .as_ref()
            .filter(|(a, i, _)| (*a, *i) == (id, index))
            .map(|(_, _, e)| e.as_str())
            .or_else(|| {
                match self
                    .runs
                    .iter()
                    .find(|r| r.key() == Some((id, index)))?
                    .status
                    .as_str()
                {
                    "failed" => Some("Run paused. Retry to resume the last saved step."),
                    "conflict" => {
                        Some("Another edit touched the same property. Retry on the current design.")
                    }
                    _ => None,
                }
            })
    }
    fn failed(&mut self, f: Failure) {
        if f.status == 401 {
            self.session = None;
            self.live.detach();
        }
        if let Some(link) = &mut self.link {
            link.conflict = f.status == 409;
            link.blocked = !f.retryable();
            if f.status == 422 || f.status == 413 {
                link.pending = None;
            }
        }
        self.error = Some(f.message);
    }
}

impl Studio {
    fn job<T: Send + 'static>(
        &mut self,
        job: Job,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Studio, T, &mut Tx) + Send + 'static,
    ) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.cloud.busy.is_some() {
            return;
        }
        self.cloud.serial += 1;
        let tag = self.cloud.serial;
        self.cloud.busy = Some(job);
        if let Err(e) = rune::task::spawn("Agent Canvas", move || {
            let result = work();
            handle.update(move |s: &mut Studio, tx: &mut Tx| {
                if s.cloud.serial != tag {
                    return;
                }
                s.cloud.busy = None;
                done(s, result, tx);
                if s.cloud.busy.is_none() {
                    s.schedule_next();
                }
            });
        }) {
            self.cloud.busy = None;
            if job == Job::Agent {
                self.cloud.running = None;
            }
            self.cloud.error = Some(e.to_string());
        }
    }
    pub fn cloud_changed(&mut self) {
        if let Some(link) = &mut self.cloud.link
            && link.dirty(self.editor.revision())
        {
            if link.blocked && !link.conflict && link.pending.is_none() {
                link.blocked = false;
            }
            self.cloud.wake(480);
        }
    }
    fn schedule_next(&mut self) {
        self.ensure_room();
        if self.cloud.completion.is_some() {
            self.cloud.wake(10);
            return;
        }
        if self.cloud.running.is_none() && self.cloud.queue.front().is_some_and(|p| p.model.local())
        {
            self.cloud.wake(60);
            return;
        }
        if let Some(link) = &self.cloud.link {
            if link.blocked || self.cloud.session.is_none() {
                return;
            }
            if link.failures > 0 {
                self.cloud
                    .wake((1000u64 << link.failures.min(5)).min(30000));
            } else if link.dirty(self.editor.revision())
                || link.refresh
                || self.cloud.running.is_none() && !self.cloud.queue.is_empty()
            {
                self.cloud.wake(100);
            } else if self.cloud.live.fallback() {
                self.cloud.wake(self.cloud.live.retry_in().min(8000));
            }
        }
    }
    pub fn flush_cloud(&mut self) {
        self.cloud.wake(0);
    }
    fn pump(&mut self, tx: &mut Tx) {
        if self.cloud.busy.is_some() {
            return;
        }
        self.ensure_room();
        if self.editor.editing() {
            self.cloud.wake(400);
            tx.live_only();
            return;
        }
        if let Some((original, done)) = self.cloud.completion.take() {
            self.finish_local(original, done, tx);
            self.schedule_next();
            return;
        }
        let revision = self.editor.revision();
        if let Some(link) = &mut self.cloud.link
            && let Some(session) = self.cloud.session.clone()
            && link.owner == session.email
            && !link.blocked
            && link.dirty(revision)
        {
            // Dirty edits retain their original base through a retry. A lost
            // socket acknowledgement and an HTTP retry share a mutation ID.
            let pending = link
                .pending
                .get_or_insert_with(|| {
                    let mut p = Pending::new(&link.head, revision, &self.editor.scene.doc);
                    p.previous = link.base.clone();
                    p.agent = link.actor.take();
                    p
                })
                .clone();
            let assets = link.assets.clone();
            let room = self
                .cloud
                .live
                .room
                .as_ref()
                .filter(|r| r.ready)
                .map(|r| r.writer.clone());
            self.job(
                Job::Save,
                move || session.save(&pending, assets, room),
                move |s, res, _| {
                    match res {
                        Ok((head, assets)) => {
                            if s.cloud.link.as_ref().is_some_and(|l| l.head.revision == 0) {
                                s.record_cloud_open(head.id.clone());
                            }
                            s.cloud.remember_head(head.clone());
                            let Some(link) = &mut s.cloud.link else {
                                return;
                            };
                            let Some(saved) = link.pending.take() else {
                                return;
                            };
                            // The server may have rebased our patch on unseen edits.
                            // Fetch those properties even if an earlier event was missed.
                            link.refresh |= head.revision != saved.base + 1;
                            link.head = head;
                            link.base = Some(saved.doc);
                            link.assets = assets;
                            link.saved = Some(saved.local);
                            link.failures = 0;
                            s.cloud.error = None;
                            if s.editor.revision() == saved.local {
                                s.editor.mark_saved();
                            }
                        }
                        Err(e) => {
                            if let Some(link) = &mut s.cloud.link {
                                link.failures = link.failures.saturating_add(1);
                            }
                            s.cloud.failed(e);
                        }
                    }
                },
            );
            return;
        }
        if let (Some(session), Some(link)) = (self.cloud.session.clone(), self.cloud.link.as_ref())
            && !link.blocked
            && link.owner == session.email
            && link.head.revision > 0
            && (link.refresh || self.cloud.live.fallback() && self.cloud.queue.is_empty())
        {
            if self.field.is_some() {
                self.cloud.wake(400);
                tx.live_only();
                return;
            }
            let head = link.head.clone();
            let refresh = link.refresh;
            let include_runs = self.cloud.live.fallback();
            self.cloud.link.as_mut().unwrap().refresh = false;
            self.job(
                Job::Poll,
                move || {
                    let latest = if refresh || session.head(&head.id)?.revision > head.revision {
                        Some(session.open(&head.id)?)
                    } else {
                        None
                    };
                    let runs = if include_runs {
                        Some(session.runs(&head.id)?)
                    } else {
                        None
                    };
                    Ok((latest, runs))
                },
                move |s, res, tx| match res {
                    Ok((latest, runs)) => {
                        if let Some(l) = &mut s.cloud.link
                            && l.failures > 0
                        {
                            l.failures = 0;
                            s.cloud.error = None;
                        }
                        if let Some(data) = latest {
                            let agent = s
                                .cloud
                                .runs
                                .iter()
                                .any(|r| r.pending() || r.revision == Some(data.head.revision));
                            s.apply_remote(data, agent, tx);
                        }
                        if let Some(runs) = runs {
                            s.cloud.set_runs(runs);
                        }
                    }
                    Err(e) => {
                        if let Some(l) = &mut s.cloud.link {
                            l.failures = l.failures.saturating_add(1);
                            l.refresh |= refresh;
                        }
                        s.cloud.failed(e);
                    }
                },
            );
            return;
        }
        if self.cloud.running.is_some() {
            return;
        }
        while let Some(prompt) = self.cloud.queue.front() {
            if !prompt.current(self.doc()) {
                self.cloud.queue.pop_front();
                continue;
            }
            if !prompt.model.local()
                && (!self.cloud.connected() || self.cloud.link.as_ref().is_some_and(|l| l.blocked))
            {
                return;
            }
            let prompt = self.cloud.queue.pop_front().unwrap();
            self.run_prompt(prompt);
            return;
        }
    }

    pub fn open_cloud(&mut self, tx: &mut Tx) {
        self.finish_field(true);
        self.cloud.visible = true;
        self.cloud.settings = false;
        tx.blur();
        if self.cloud.session.is_some() {
            if self.library.visible {
                self.cloud.settings = true;
            } else {
                self.list_projects();
            }
        } else {
            tx.focus_when_shown("cloud-email", false);
        }
    }
    pub fn settings(&mut self, tx: &mut Tx) {
        self.finish_field(true);
        self.cloud.visible = true;
        self.cloud.settings = true;
        tx.blur();
        if self.cloud.chat.connected() && self.cloud.chat.models.is_empty() {
            self.refresh_models();
        }
    }
    fn use_saved_login(&mut self) {
        self.cloud.error = None;
        self.job(
            Job::Restore,
            || network::restore(secrets::Access::UserRequested),
            |s, result, _| match result {
                Ok(Some(session)) => s.accept_login(session, None),
                Ok(None) => s.cloud.login_locked = false,
                Err(error) => s.cloud.error = Some(error),
            },
        );
    }
    fn accept_login(&mut self, session: Session, warning: Option<String>) {
        self.cloud.login_locked = false;
        self.cloud.password = TextEdit::new("").secure();
        self.cloud.invite = TextEdit::new("").secure();
        if self
            .cloud
            .link
            .as_ref()
            .is_some_and(|l| l.owner != session.email)
        {
            self.cloud.detach();
            self.cloud.visible = true;
            self.cloud.error=Some("The current canvas belongs to a different account. Save a new copy to sync it here.".into());
        } else {
            self.cloud.error = warning;
        }
        self.cloud.session = Some(session);
        if self.library.visible {
            self.cloud.dismiss();
            self.refresh_cloud_cards();
            return;
        }
        if let Some(l) = &mut self.cloud.link
            && !l.conflict
        {
            l.blocked = false;
            l.failures = 0;
        }
        self.list_projects();
    }
    fn sign_in(&mut self) {
        if self.cloud.busy.is_some() {
            return;
        }
        let email = self.cloud.email.text.trim().to_owned();
        let pass = self.cloud.password.text.clone();
        let signup = self.cloud.join;
        let invite = self.cloud.invite.text.trim().to_owned();
        if !email.contains('@') || pass.encode_utf16().count() < 8 {
            self.cloud.error =
                Some("Use your email and a password of at least 8 characters.".into());
            return;
        }
        self.cloud.error = None;
        self.cloud.password = TextEdit::new("").secure();
        self.cloud.invite = TextEdit::new("").secure();
        self.job(
            Job::SignIn,
            move || {
                let code = if signup && invite.is_empty() {
                    checkout_invite().unwrap_or_default()
                } else {
                    invite
                };
                let session = network::sign_in(&email, &pass, signup.then_some(code.as_str()))?;
                let warning = network::remember(&session).err();
                Ok::<_, Failure>((session, warning))
            },
            |s, result, _| match result {
                Ok((session, warning)) => s.accept_login(session, warning),
                Err(e) => s.cloud.error = Some(e.message),
            },
        );
    }
    fn sign_out(&mut self) {
        let Some(session) = self.cloud.session.clone() else {
            return;
        };
        if self.cloud.busy.is_some() {
            return;
        }
        self.cloud.live.detach();
        self.job(
            Job::SignOut,
            move || {
                let revoked = session.sign_out();
                let forgotten = network::forget();
                forgotten.and_then(|()| {
                    revoked.map_err(|_| {
                        "Signed out here. The cloud could not confirm session revocation.".into()
                    })
                })
            },
            |s, res, _| {
                s.cloud.session = None;
                s.cloud.projects.clear();
                s.library.clear_cloud();
                s.cloud.detach();
                s.cloud.visible = true;
                s.cloud.error = res.err();
                s.cloud.join = false;
            },
        );
    }
    fn list_projects(&mut self) {
        if let Some(login) = self.cloud.session.clone() {
            self.job(
                Job::List,
                move || login.list(),
                |s, res, _| match res {
                    Ok(projects) => s.cloud.projects = projects,
                    Err(f) => {
                        if f.status == 401 {
                            s.cloud.session = None;
                            s.cloud.live.detach();
                        }
                        s.cloud.error = Some(f.message);
                    }
                },
            );
        }
    }
    pub fn save_to_cloud(&mut self) {
        if self.library.visible || !self.cloud.authenticated() || self.cloud.busy.is_some() {
            return;
        }
        let head = Head {
            id: Uuid::new_v4().to_string(),
            name: self.doc().name.clone(),
            revision: 0,
            ..Default::default()
        };
        self.cloud.live.detach();
        self.cloud.runs.clear();
        self.cloud.previews.clear();
        let owner = self.cloud.session.as_ref().unwrap().email.clone();
        self.cloud.link = Some(Link::new(owner, head, None, None, HashSet::new()));
        self.cloud.error = None;
        self.file = None;
        self.cloud.dismiss();
        self.flush_cloud();
    }
    fn retry_save(&mut self) {
        if let Some(l) = &mut self.cloud.link
            && !l.conflict
        {
            l.failures = 0;
            l.blocked = false;
            self.cloud.error = None;
            self.flush_cloud();
        }
    }
    pub fn load_cloud(&mut self, id: Uuid, tx: &mut Tx) {
        let Some(session) = self.cloud.session.clone() else {
            self.open_cloud(tx);
            return;
        };
        if self.cloud.busy.is_some() {
            return;
        }
        let at = self.editor.revision();
        self.cloud.visible = !self.library.visible;
        let owner = session.email.clone();
        self.job(
            Job::Open,
            move || {
                let data = session.open(&id.to_string())?;
                let pixels = crate::files::images(&data.doc, &Default::default())?;
                Ok::<_, Failure>((data, pixels))
            },
            move |s, data, tx| match data {
                Ok((data, pixels)) if s.editor.revision() == at && !s.editor.editing() => {
                    s.install_document(data.doc, None, pixels, tx);
                    s.record_cloud_open(data.head.id.clone());
                    s.cloud.link = Some(Link::new(
                        owner,
                        data.head,
                        Some(s.editor.revision()),
                        Some(s.doc().clone()),
                        data.assets,
                    ));
                    s.resume_local();
                }
                Ok(_) => {
                    s.cloud.error =
                        Some("The canvas changed while opening. Please try again.".into())
                }
                Err(e) => s.cloud.error = Some(e.message),
            },
        );
    }
    fn apply_remote(&mut self, data: Download, from_agent: bool, tx: &mut Tx) {
        let Some(link) = &mut self.cloud.link else {
            return;
        };
        if data.head.id != link.head.id || data.head.revision < link.head.revision || link.blocked {
            return;
        }
        if self.editor.editing() || self.field.is_some() || link.pending.is_some() {
            link.refresh = true;
            return;
        }
        let Some(base) = &link.base else {
            return;
        };
        let merged = if self.editor.scene.doc == *base {
            data.doc.clone()
        } else {
            match canvas_cloud::changes::merge(base, &data.doc, &self.editor.scene.doc) {
                Ok(doc) => doc,
                Err(_) => {
                    self.cloud.failed(Failure{status:409,message:"Another edit changed the same property. Keep a copy or open the cloud revision.".into()});
                    return;
                }
            }
        };
        let clean = merged == data.doc;
        if merged != *self.doc()
            && let Err(e) = self.apply_document(merged, from_agent, tx)
        {
            self.cloud.error = Some(e);
            if let Some(link) = &mut self.cloud.link {
                link.blocked = true;
            }
            return;
        }
        if clean {
            self.editor.mark_saved();
        }
        self.cloud.remember_head(data.head.clone());
        if let Some(link) = &mut self.cloud.link {
            link.saved = clean.then_some(self.editor.revision());
            link.head = data.head;
            link.base = Some(data.doc);
            link.assets = data.assets;
            link.failures = 0;
        }
        self.cloud.error = None;
    }
    fn apply_document(
        &mut self,
        doc: Document,
        from_agent: bool,
        tx: &mut Tx,
    ) -> Result<(), String> {
        let old_children: HashSet<Id> = self.page().children.iter().map(|l| l.id).collect();
        let label = if from_agent {
            "Agent design"
        } else {
            "Cloud update"
        };
        let mut cache = self.images.clone();
        cache.retain(|id, _| self.doc().get(*id).map(|n| &n.kind) == doc.get(*id).map(|n| &n.kind));
        let images = crate::files::images(&doc, &cache)?;
        self.editor.edit(label, |scene| {
            if !doc.pages.iter().any(|p| p.id == scene.page) {
                scene.page = doc.pages[0].id;
                scene.selection.clear();
            }
            scene.doc = doc;
            Ok(())
        })?;
        self.images = images;
        self.reconcile();
        if from_agent
            && let Some(new) = self
                .page()
                .children
                .iter()
                .find(|n| !old_children.contains(&n.id) && n.product.is_some())
                .map(|n| n.id)
        {
            self.select(new, false);
            self.fit(true);
        }
        tx.set_title(&self.doc().name);
        tx.scroll_to_bottom_instant("notes");
        Ok(())
    }
    pub fn send_note(&mut self, agent: Id, index: usize) {
        self.recent_agent = Some(agent);
        self.queue_note(agent, index);
    }
    // Background resumption must not change the user's next comment recipient.
    fn queue_note(&mut self, agent: Id, index: usize) {
        if self.cloud.queued(agent, index) {
            return;
        }
        let Some(profile) = self.doc().agent(agent) else {
            return;
        };
        let Some(note) = profile.notes.get(index) else {
            return;
        };
        if !self.cloud.can_run(&profile.model) {
            return;
        }
        let prompt = Prompt {
            agent,
            index,
            note: note.clone(),
            model: profile.model.clone(),
        };
        self.cloud.failed = None;
        self.cloud.queue.push_back(prompt);
        self.cloud.wake(30);
    }
    pub(crate) fn resume_local(&mut self) {
        let Some(auth) = self.cloud.chat.authorization() else {
            return;
        };
        if !self.doc().agents.iter().any(|a| a.model.local()) {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let original = self.doc().clone();
        let at = self.cloud.document_id;
        let _ = rune::task::spawn("Resume agent", move || {
            if let Some((agent, index)) = local::resume_for(&original, &auth.identity) {
                handle.update(move |s: &mut Studio, _: &mut Tx| {
                    if s.cloud.document_id == at
                        && s.doc() == &original
                        && s.cloud
                            .chat
                            .authorization()
                            .is_some_and(|a| a.identity == auth.identity)
                        && !s.cloud.queued(agent, index)
                    {
                        s.queue_note(agent, index);
                    }
                });
            }
        });
    }
    fn run_prompt(&mut self, prompt: Prompt) {
        let Prompt {
            agent,
            index,
            model,
            ..
        } = prompt;
        self.cloud.running = Some((agent, index));
        self.cloud.local_mood = crate::avatar::Mood::Inspect;
        self.cloud.local_text.clear();
        self.cloud.local_trace.clear();
        if model.local() {
            let (Some(handle), Some(auth)) = (self.handle.clone(), self.cloud.chat.authorization())
            else {
                self.cloud.running = None;
                return;
            };
            let original = self.doc().clone();
            let id = Uuid::new_v4();
            self.cloud.local_id = Some(id);
            if let Err(error) = rune::task::spawn("ChatGPT design", move || {
                let result = local::run(&auth, original.clone(), agent, index, |text| {
                    handle.update(move |s: &mut Studio, _: &mut Tx| {
                        if s.cloud.local_id == Some(id) {
                            s.cloud.local_text = text.0;
                            s.cloud.local_mood = text.1;
                            if let Some(rows) = text.2 {
                                s.cloud.local_trace = rows;
                            }
                        }
                    });
                });
                handle.update(move |s: &mut Studio, _: &mut Tx| {
                    if s.cloud.local_id != Some(id) {
                        return;
                    }
                    match result {
                        Ok(completed) => s.cloud.completion = Some((original, completed)),
                        Err(e) => {
                            s.cloud.local_id = None;
                            s.cloud.running = None;
                            s.cloud.failed = Some((agent, index, e));
                        }
                    }
                    s.cloud.wake(10);
                });
            }) {
                self.cloud.running = None;
                self.cloud.local_id = None;
                self.cloud.failed = Some((agent, index, error.to_string()));
            }
        } else if let (Some(session), Some(link)) =
            (self.cloud.session.clone(), self.cloud.link.as_ref())
        {
            let mut head = link.head.clone();
            if let Some(r) = self
                .cloud
                .runs
                .iter()
                .find(|r| r.key() == Some((agent, index)))
                && r.status == "failed"
            {
                head.revision = r.base_revision;
            }
            self.job(
                Job::Agent,
                move || session.agent(&head, agent, index),
                move |s, result, _| {
                    s.cloud.running = None;
                    match result {
                        Ok(run) => {
                            let mut runs = std::mem::take(&mut s.cloud.runs);
                            runs.retain(|r| r.id != run.id);
                            runs.insert(0, run);
                            s.cloud.set_runs(runs);
                        }
                        Err(e) => {
                            s.cloud.failed = Some((agent, index, e.message.clone()));
                            if e.status == 401 {
                                s.cloud.failed(e);
                            } else if e.status == 409
                                && let Some(l) = &mut s.cloud.link
                            {
                                l.refresh = true;
                            }
                        }
                    }
                },
            );
        } else {
            self.cloud.running = None;
        }
    }
    fn finish_local(&mut self, original: Document, done: local::Completion, tx: &mut Tx) {
        self.cloud.local_id = None;
        self.cloud.local_text.clear();
        let Some((agent, index)) = self.cloud.running.take() else {
            return;
        };
        let applied = canvas_cloud::changes::merge(&original, &done.document, self.doc())
            .and_then(|doc| self.apply_document(doc, true, tx));
        if let Err(error) = applied {
            self.cloud.failed = Some((
                agent,
                index,
                format!("Could not merge the local design. {error}"),
            ));
            return;
        }
        if let Some(link) = &mut self.cloud.link {
            link.actor = Some(agent);
        }
        let _ = std::fs::remove_file(done.path);
        self.cloud_changed();
    }
}

// The development bundle can discover its own invite without compiling a
// secret into the app. Distributed copies use a manually entered invite.
fn checkout_invite() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let target = exe
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "target"))?;
    let root = target.parent()?;
    if !root.join("apps/desktop/Cargo.toml").is_file() {
        return None;
    }
    std::fs::read_to_string(root.join(".vercel/invite.txt"))
        .ok()
        .map(|s| s.trim().to_owned())
}

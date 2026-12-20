use super::{
    Cloud, Download, Failure, Instant, Job, Studio, Tx, Uuid,
    room::{self, Entry, Event, Room, Run},
};
use std::time::Duration;

/// No timer is armed for a dormant connection. The window event handler
/// reopens it on the first local input or return to the foreground.
pub(super) struct Connection {
    pub room: Option<Room>,
    last: Instant,
    retry_at: Instant,
    focused: bool,
    hidden: bool,
    attempts: u32,
}

impl Default for Connection {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            room: None,
            last: now,
            retry_at: now,
            focused: true,
            hidden: false,
            attempts: 0,
        }
    }
}
impl Connection {
    pub fn active(&self) -> bool {
        self.focused && !self.hidden && self.last.elapsed() < room::IDLE
    }
    pub fn detach(&mut self) {
        self.room = None;
        self.retry_at = Instant::now();
        self.attempts = 0;
    }
    fn matches(&self, id: Uuid) -> bool {
        self.room.as_ref().is_some_and(|r| r.tag == id)
    }
    pub fn fallback(&self) -> bool {
        self.active() && self.room.is_none() && self.attempts > 0
    }
    pub fn retry_in(&self) -> u64 {
        self.retry_at
            .saturating_duration_since(Instant::now())
            .as_millis() as u64
            + 1
    }
    fn failed(&mut self) {
        self.attempts = (self.attempts + 1).min(5);
        self.retry_at = Instant::now() + Duration::from_secs(1 << self.attempts);
    }
}

pub enum Progress<'a> {
    Activity(&'a str),
    Reply(&'a str),
}

impl Cloud {
    pub fn trace(&self, id: canvas_core::Id, index: usize) -> &[canvas_core::ToolActivity] {
        if self.running == Some((id, index)) && self.local_id.is_some() {
            return &self.local_trace;
        }
        self.runs
            .iter()
            .find(|r| r.key() == Some((id, index)))
            .filter(|r| r.pending() || r.status == "failed")
            .and_then(|r| self.previews.get(&r.id))
            .map_or(&[], |p| p.trace.as_slice())
    }
    pub fn visible_window(&self) -> bool {
        self.live.focused && !self.live.hidden
    }
    pub fn mood(&self, a: &canvas_core::Agent) -> crate::avatar::Mood {
        use crate::avatar::Mood;
        if self.running.is_some_and(|key| key.0 == a.id) {
            return self.local_mood;
        }
        if let Some(run) = self
            .runs
            .iter()
            .find(|r| r.pending() && r.key().is_some_and(|key| key.0 == a.id))
        {
            return self
                .previews
                .get(&run.id)
                .map_or_else(|| Mood::during(None, Some(&run.phase)), |p| p.mood);
        }
        if self.queue.iter().any(|p| p.agent == a.id) {
            return Mood::Inspect;
        }
        if let Some((i, note)) = a.notes.iter().enumerate().next_back()
            && note.answer.is_none()
            && self.agent_error(a.id, i).is_some()
        {
            return Mood::Paused;
        }
        Mood::Idle
    }
    pub fn progress(&self, id: u64, index: usize) -> Progress<'_> {
        if self.running == Some((id, index)) {
            return if self.local_text.is_empty() {
                Progress::Activity("Starting…")
            } else if self.local_mood == crate::avatar::Mood::Reply {
                Progress::Reply(&self.local_text)
            } else {
                Progress::Activity(&self.local_text)
            };
        }
        if let Some(run) = self
            .runs
            .iter()
            .find(|r| r.pending() && r.key() == Some((id, index)))
        {
            if let Some(p) = self.previews.get(&run.id) {
                if !p.text.is_empty() {
                    return Progress::Reply(&p.text);
                }
                if !p.activity.is_empty() {
                    return Progress::Activity(&p.activity);
                }
            }
            return Progress::Activity(match run.phase.as_str() {
                "trial" => "Testing a fresh design…",
                "trainer" => "Reviewing the brand guide…",
                _ => "Designing…",
            });
        }
        Progress::Activity("Waiting to send…")
    }

    pub(super) fn set_runs(&mut self, runs: Vec<Run>) {
        if let Some(link) = &mut self.link {
            link.refresh |= runs
                .iter()
                .any(|r| r.revision.is_some_and(|v| v > link.head.revision));
        }
        self.previews
            .retain(|id, _| runs.iter().any(|r| &r.id == id && r.pending()));
        self.runs = runs;
    }
}

impl Studio {
    pub fn cloud_event(&mut self, event: &rune::WindowEvent, _: &mut Tx) -> bool {
        use rune::WindowEvent::*;
        if self.active.is_some() || self.pinned.is_some() {
            self.gaze.event(event);
        }
        let live = &mut self.cloud.live;
        match event {
            Focused(focused) => live.focused = *focused,
            Occluded(hidden) => live.hidden = *hidden,
            PointerMoved { .. }
            | PointerButton { .. }
            | Wheel { .. }
            | Touch { .. }
            | Ime(_)
            | Key(_)
            | PinchGesture { .. }
            | RotationGesture { .. }
            | DoubleTapGesture { .. } => {
                if live.last.elapsed() < Duration::from_millis(250) {
                    return false;
                }
            }
            _ => return false,
        }
        if !live.focused || live.hidden {
            live.detach();
        } else {
            live.last = Instant::now();
            if let Some(room) = &live.room {
                room.activity(live.last);
            } else {
                self.ensure_room();
            }
        }
        false
    }
    pub(super) fn ensure_room(&mut self) {
        let cloud = &mut self.cloud;
        let live = &mut cloud.live;
        if live.room.is_some() || !live.active() || Instant::now() < live.retry_at {
            return;
        }
        let (Some(handle), Some(session), Some(link)) = (
            self.handle.clone(),
            cloud.session.clone(),
            cloud.link.as_ref(),
        ) else {
            return;
        };
        if link.head.revision == 0 || link.owner != session.email || link.blocked {
            return;
        }
        live.room = Room::open(session, link.head.clone(), live.last, handle);
        if live.room.is_none() {
            live.failed();
            cloud.wake(2000);
        }
    }
    pub(super) fn room_closed(&mut self, id: Uuid, result: Result<(), Failure>) {
        let live = &mut self.cloud.live;
        if !live.matches(id) {
            return;
        }
        live.room = None;
        if let Err(f) = result {
            if f.status == 401 {
                self.cloud.failed(f);
                return;
            }
            live.failed();
        }
        if self.cloud.live.active() {
            self.cloud.wake(100);
        }
    }
    pub(super) fn receive_room(&mut self, id: Uuid, event: Event, tx: &mut Tx) {
        if !self.cloud.live.matches(id) {
            return;
        }
        match event {
            Event::Edits { entries } => self.receive_entries(entries, tx),
            Event::Snapshot { head } | Event::Synced { head } => {
                self.cloud.live.attempts = 0;
                if let Some(room) = &mut self.cloud.live.room {
                    room.ready = true;
                }
                if let Some(l) = &mut self.cloud.link
                    && head.revision > l.head.revision
                {
                    l.refresh = true;
                    self.cloud.wake(40);
                }
            }
            Event::Runs { runs } => {
                self.cloud.set_runs(runs);
                if self.cloud.link.as_ref().is_some_and(|l| l.refresh) {
                    self.cloud.wake(60);
                }
            }
            Event::Chat { frame } => {
                if let Some(id) = frame["requestId"].as_str()
                    && frame["type"] == "chunk"
                    && self.cloud.runs.iter().any(|r| r.pending() && r.id == id)
                {
                    self.cloud
                        .previews
                        .entry(id.into())
                        .or_default()
                        .consume(&frame);
                }
            }
            _ => {}
        }
    }

    fn receive_entries(&mut self, entries: Vec<Entry>, tx: &mut Tx) {
        let Some(link) = &mut self.cloud.link else {
            return;
        };
        let Some(last) = entries.last() else {
            return;
        };
        if last.revision <= link.head.revision || link.blocked {
            return;
        }
        if self.editor.editing()
            || self.field.is_some()
            || link.pending.is_some()
            || self.cloud.busy == Some(Job::Poll)
        {
            link.refresh = true;
            self.cloud.wake(200);
            return;
        }
        let Some(mut doc) = link.base.clone() else {
            return;
        };
        let mut head = link.head.clone();
        let mut agent = false;
        for entry in entries {
            if entry.revision <= head.revision {
                continue;
            }
            // A detached asset or a missing journal entry needs a full
            // snapshot, which also verifies each image digest.
            if entry.revision != head.revision + 1 {
                link.refresh = true;
                self.cloud.wake(25);
                return;
            }
            let Ok(next) = canvas_cloud::changes::apply(&doc, &entry.changes) else {
                link.refresh = true;
                self.cloud.wake(25);
                return;
            };
            if super::network::has_references(&next) {
                link.refresh = true;
                self.cloud.wake(25);
                return;
            }
            agent |= entry.actor != "user";
            head.revision = entry.revision;
            doc = next;
        }
        head.name = doc.name.clone();
        let assets = link.assets.clone();
        self.apply_remote(Download { doc, head, assets }, agent, tx);
        self.schedule_next();
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_valid_prompt_sets_the_recipient_only_until_the_user_chooses_one() {
        let mut studio = Studio::default();
        crate::demo_messages(&mut studio, false);
        let first = studio.active.take().unwrap();
        let doc = &mut studio.editor.scene.doc;
        let second = doc.add_agent("Scout".into(), true, 1);
        doc.agent_mut(second).unwrap().notes = doc.agent(first).unwrap().notes.clone();
        let run = |agent: u64, note, revision: u64| Run {
            id: revision.to_string(),
            agent_id: agent.to_string(),
            note,
            base_revision: revision,
            revision: None,
            phase: "designer".into(),
            status: "running".into(),
        };
        studio.cloud.set_runs(vec![
            run(9999, 0, 19),
            run(second, 100, 18),
            run(second, 0, 8),
            run(first, 0, 15),
        ]);
        assert_eq!(studio.comment_recipient(), Some(first));
        studio.send_note(second, 0);
        assert_eq!(studio.comment_recipient(), Some(second));
        studio.queue_note(first, 0);
        assert_eq!(studio.comment_recipient(), Some(second));
        assert!(matches!(
            studio.cloud.progress(first, 0),
            Progress::Activity(_)
        ));
        studio
            .cloud
            .previews
            .entry("15".into())
            .or_default()
            .consume(
                &serde_json::json!({"sequence":0,"chunk":{"type":"text-delta","delta":"Updated"}}),
            );
        assert!(matches!(
            studio.cloud.progress(first, 0),
            Progress::Reply("Updated")
        ));
    }
}

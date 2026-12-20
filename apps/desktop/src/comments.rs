//! Review pins are screen-space controls. Only the unzoomed anchor is persisted.
use crate::{
    avatar::still as avatar,
    camera::Camera,
    icons as i,
    state::{Bot, Studio, Tool},
    theme::*,
};
use canvas_core::{Anchor, Edit, Id, Point, Reply};
use rune::{Color, El, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text_input};

pub struct Composer {
    pub anchor: Anchor,
    pub agent: Option<Id>,
    pub thread: Option<Id>,
    pub text: TextEdit,
}

impl Studio {
    pub(crate) fn comment_recipient(&self) -> Option<Id> {
        // Closing a tab or returning to the canvas must not change who gets the next pin.
        [self.recent_agent, self.active, self.pinned]
            .into_iter()
            .flatten()
            .find(|&id| self.doc().agent(id).is_some())
            .or_else(|| self.cloud.latest_agent(self.doc()))
            .or_else(|| self.doc().agents.last().map(|a| a.id))
    }
    pub fn start_comment(&mut self, point: Point, tx: &mut Tx) {
        let zoom = self.camera(self.stage.size()).zoom;
        let anchor = Anchor::at(self.page(), point, 2. / zoom);
        let agent = self.comment_recipient();
        self.choose(Tool::Select);
        self.hide_comments = false;
        self.comment = Some(Composer {
            anchor,
            agent,
            thread: None,
            text: TextEdit::new(""),
        });
        tx.focus_when_shown("comment-text", false);
        tx.instant();
    }
    pub fn open_thread(&mut self, id: Id, locate: bool, tx: &mut Tx) {
        let Some((agent, anchor)) = self
            .doc()
            .comments()
            .find(|(_, _, c)| c.id == id)
            .map(|(a, _, c)| (a.id, c.anchor))
        else {
            return;
        };
        if !self.doc().pages.iter().any(|p| p.id == anchor.page) {
            self.error = Some("The page was removed. The thread remains in the agent tab.".into());
            return;
        }
        self.set_tab(None, tx);
        if locate || anchor.page != self.scene().page {
            self.switch_page(anchor.page);
            let point = anchor.position(self.page()).unwrap();
            if let Some(layer) = anchor.layer {
                self.select(layer, false);
            }
            let size = self.stage.size();
            let mut camera = self.camera(size);
            if let Some(r) = self.scene().bounds() {
                camera.zoom = Camera::fit(Some(r), size).zoom.clamp(0.1, 1.5);
            }
            camera.center = point + Point::new((size.x * 0.18).min(140.) / camera.zoom, 0.);
            self.camera = Some(camera);
        }
        self.hide_comments = false;
        self.recent_agent = Some(agent);
        self.comment = Some(Composer {
            anchor,
            agent: Some(agent),
            thread: Some(id),
            text: TextEdit::new(""),
        });
        tx.focus_when_shown("comment-text", false);
        tx.instant();
    }
    pub fn submit_comment(&mut self, tx: &mut Tx) {
        let Some(composer) = &self.comment else {
            return;
        };
        let text = composer.text.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let (anchor, mut agent, thread) = (composer.anchor, composer.agent, composer.thread);
        self.edit(
            if thread.is_some() {
                "Reply"
            } else {
                "Add comment"
            },
            |scene| {
                if let Some(id) = thread {
                    let pin = scene.doc.comment_mut(id)?;
                    pin.replies.push(Reply {
                        text,
                        from_agent: false,
                    });
                    pin.resolved = false;
                } else {
                    let id =
                        *agent.get_or_insert_with(|| scene.doc.add_agent("Pip".into(), false, 0));
                    scene.doc.comment(id, anchor, text)?;
                }
                Ok(())
            },
        );
        if self.error.is_some() {
            return;
        }
        if let Some(id) = agent
            && let Some(a) = self.doc().agent(id)
        {
            let index = if let Some(pin) = thread {
                a.notes
                    .iter()
                    .position(|n| n.pin.as_ref().is_some_and(|c| c.id == pin))
            } else {
                a.notes.len().checked_sub(1)
            };
            if let Some(index) = index {
                self.send_note(id, index);
            }
        }
        if let Some(id) = agent
            && !self.bots.iter().any(|b| b.id == id)
        {
            self.bots.push(Bot {
                id,
                brief: TextEdit::new(""),
            });
        }
        self.comment = None;
        tx.blur();
        tx.instant();
    }
    fn resolve(&mut self, id: Id, resolved: bool, tx: &mut Tx) {
        self.edit(
            if resolved {
                "Resolve comment"
            } else {
                "Reopen comment"
            },
            |scene| scene.apply(Edit::ResolveComment { id, resolved }),
        );
        self.comment = None;
        tx.blur();
        tx.instant();
    }
}
fn marker(t: Theme, p: Point, selected: bool, seed: u32) -> El {
    let color = if selected { t.accent } else { t.panel };
    el().size(29., 29.)
        .absolute(p.x - 1., p.y - 28.)
        .center()
        .corners([14.5, 14.5, 14.5, 2.])
        .fill(color)
        .border(1., if selected { Color::WHITE } else { t.edge })
        .shadow(2., 5., Color::BLACK.alpha(0.21))
        .child(avatar(seed, 22.))
}
pub fn overlay(mut root: El, s: &Studio, t: Theme, camera: Camera, size: Point) -> El {
    if s.hide_comments && s.tool != Tool::Comment {
        return root;
    }
    for (agent, note, comment) in s.doc().comments() {
        let id = comment.id;
        if comment.resolved || s.comment.as_ref().is_some_and(|d| d.thread == Some(id)) {
            continue;
        }
        let Some(position) = comment.anchor.position(s.page()) else {
            continue;
        };
        let pos = camera.screen(position, size);
        if pos.x < -28. || pos.y < 0. || pos.x > size.x || pos.y > size.y + 28. {
            continue;
        }
        let summary = format!(
            "{} · {}",
            agent.name,
            note.text.chars().take(90).collect::<String>()
        );
        root = root.child(
            marker(t, pos, false, agent.avatar)
                .key(format!("pin-{id}"))
                .role("button")
                .help(&summary)
                .label(summary.clone())
                .focusable(true)
                .focus_ring(2., 1., t.accent)
                .hover(t.highlight)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.open_thread(id, false, tx)),
        );
    }
    let Some(draft) = &s.comment else {
        return root;
    };
    let Some(position) = draft.anchor.position(s.page()) else {
        return root;
    };
    let pos = camera.screen(position, size);
    let person = draft.agent.and_then(|id| s.doc().agent(id));
    let seed = person.map_or(0, |a| a.avatar);
    root = root.child(marker(t, pos, true, seed).key("pending-pin"));
    const INSET: f32 = 12.;
    const GAP: f32 = 9.;
    const HEADER: f32 = 29.;
    const FIELD: f32 = 58.;
    const FOOTER: f32 = 31.;
    let width = (size.x - 2. * INSET).min(292.);
    let existing = draft
        .thread
        .and_then(|id| s.doc().comments().find(|(_, _, c)| c.id == id));
    let height = if existing.is_some() {
        (size.y - 106.).min(314.)
    } else {
        2. * INSET + HEADER + GAP + FIELD + GAP + FOOTER
    };
    let x = if pos.x + width + 46. < size.x {
        pos.x + 36.
    } else if pos.x - width > 18. {
        pos.x - width - 9.
    } else {
        (pos.x - width * 0.5).clamp(INSET, (size.x - width - INSET).max(INSET))
    };
    let mut y = pos.y - 36.;
    if pos.x > x && pos.x < x + width {
        y = if pos.y < size.y * 0.5 {
            pos.y + 14.
        } else {
            pos.y - height - 40.
        };
    }
    y = y.clamp(10., (size.y - height - 80.).max(10.));
    let mut card = col()
        .key("comment-box")
        .role("dialog")
        .label("Canvas comment")
        .absolute(x, y)
        .size(width, height)
        .padding(INSET)
        .gap(GAP)
        .fill(t.panel)
        .radius(15.)
        .continuous_corners()
        .border(1., t.edge)
        .shadow(6., 20., Color::BLACK.alpha(0.17))
        .modal(true, |s: &mut Studio| s.comment = None);
    let mut head = row()
        .w_full()
        .h(HEADER)
        .center_y()
        .gap(6.)
        .child(avatar(seed, 23.));
    if let Some((agent, note, thread)) = existing {
        let id = thread.id;
        let resolved = thread.resolved;
        head = head
            .child(t.title(&agent.name).shrink().min_w(0.).truncate())
            .child(spacer())
            .child(
                t.button(
                    "resolve-thread",
                    if resolved { "Reopen" } else { "Resolve" },
                    if resolved { &i::RELOAD } else { &i::CHECK },
                )
                .size(24., 24.)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.resolve(id, !resolved, tx)),
            );
        let chat = crate::agents::Messages::new(t, width - 2. * INSET, true);
        let mut history = col()
            .key("comment-thread")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(10.)
            .scroll(ScrollSpec { stick_bottom: true })
            .child(chat.user(format!("thread-{id}"), &note.text));
        if let Some(index) = agent
            .notes
            .iter()
            .position(|note| note.pin.as_ref().is_some_and(|p| p.id == id))
        {
            let aid = agent.id;
            history = history.children(chat.trace(s, aid, index, note));
            if !resolved
                && note.can_continue()
                && !s.cloud.queued(aid, index)
                && s.cloud.can_run(&agent.model)
            {
                if let Some(text) = note.pause_caption() {
                    history = history.child(t.caption(text).w_full().wrap());
                }
                history = history.child(
                    row().child(
                        t.action("continue-thread", "Continue", false)
                            .on_press(move |s: &mut Studio| s.send_note(aid, index)),
                    ),
                );
            }
        }
        for (index, reply) in thread.replies.iter().enumerate() {
            let key = format!("thread-{id}-{index}");
            history = history.child(if reply.from_agent {
                chat.reply(key, &reply.text)
            } else {
                chat.user(key, &reply.text)
            });
        }
        card = card.child(head.child(close(t))).child(history);
    } else {
        let mut options = s
            .doc()
            .agents
            .iter()
            .map(|a| (Some(a.id), a.name.clone()))
            .collect::<Vec<_>>();
        options.push((
            None,
            if options.is_empty() {
                "Pip · new agent".into()
            } else {
                "New agent".into()
            },
        ));
        head = head
            .child(t.caption("To"))
            .child(choice(t, "comment-agent", draft.agent, options, |s, id| {
                if let Some(c) = &mut s.comment {
                    c.agent = id;
                }
            }))
            .child(close(t));
        card = card.child(head);
    }
    let hint = if draft.thread.is_some() {
        "Write a reply…"
    } else {
        "Leave feedback here…"
    };
    let input = text_input(&draft.text, TextStyle::new(13., 440.).lh(18.))
        .key("comment-text")
        .label(hint)
        .w_full()
        .h(FIELD)
        .padding(8.)
        .radius(8.)
        .fill(t.field)
        .color(t.text)
        .placeholder(hint, t.faint)
        .no_focus_ring()
        .on_edit_opt(|s: &mut Studio| s.comment.as_mut().map(|d| &mut d.text))
        .on_submit(Studio::submit_comment);
    let target = draft
        .anchor
        .layer
        .and_then(|id| s.page().get(id))
        .unwrap_or_else(|| s.page());
    let anchor = row()
        .w_full()
        .h(FOOTER)
        .gap(7.)
        .center_y()
        .child(icon(&i::CROSS, 14.).color(t.faint))
        .child(t.caption(&target.name).min_w(0.).shrink().truncate())
        .child(spacer())
        .child(
            t.action(
                "post-comment",
                if draft.thread.is_some() {
                    "Reply"
                } else {
                    "Comment"
                },
                true,
            )
            .disabled(draft.text.text.trim().is_empty())
            .on_press(Studio::submit_comment),
        );
    root.child(card.child(input).child(anchor))
}
fn close(t: Theme) -> El {
    t.button("close-comment", "Close comment", &i::CLOSE)
        .size(24., 24.)
        .on_press(|s: &mut Studio, tx: &mut Tx| {
            s.comment = None;
            tx.blur();
        })
}

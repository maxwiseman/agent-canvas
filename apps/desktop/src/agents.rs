//! The tab and canvas popover share one project conversation.
mod trace;
use crate::{
    fields::{self, Field},
    icons as i,
    state::Studio,
    theme::*,
};
use canvas_core::{Agent, Edit, Id, Note, Point};
use rune::{Color, El, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text_input};

impl Studio {
    pub fn pin(&mut self, id: Id, tx: &mut Tx) {
        self.set_tab(None, tx);
        self.pinned = Some(id);
        self.recent_agent = Some(id);
        tx.focus_when_shown("agent-brief", false);
    }
    fn note(&mut self, id: Id, tx: &mut Tx) {
        let Some(bot) = self.bots.iter().find(|b| b.id == id) else {
            return;
        };
        let text = bot.brief.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let layer = self.scene().primary();
        let context = layer.map_or_else(
            || self.page().name.clone(),
            |n| format!("{} / {}", self.page().name, n.name),
        );
        let layer = Some(layer.map_or(self.scene().page, |n| n.id));
        self.edit("Save note", |s| {
            let profile = s.doc.agent_mut(id)?;
            profile.notes.push(Note {
                text,
                answer: None,
                trace: vec![],
                pause: None,
                context,
                layer,
                feedback: profile.trainer,
                pin: None,
            });
            Ok(())
        });
        if self.error.is_none()
            && let Some(bot) = self.bots.iter_mut().find(|b| b.id == id)
        {
            bot.brief = TextEdit::new("");
            if let Some(a) = self.doc().agent(id) {
                self.send_note(id, a.notes.len() - 1);
            }
            tx.scroll_to_bottom_instant("notes");
            tx.focus_when_shown("agent-brief", false);
        }
    }
}

pub fn panel(s: &Studio, id: Id, t: Theme, size: Point, pip: bool) -> El {
    let Some(agent) = s.doc().agent(id) else {
        return el();
    };
    let Some(bot) = s.bots.iter().find(|b| b.id == id) else {
        return el();
    };
    let side = if !pip && s.summary {
        (size.x * 0.215).clamp(230., 304.)
    } else {
        0.
    };
    let w = if pip {
        (size.x - 28.).min(343.)
    } else {
        (size.x - side).min(748.)
    };
    let h = if pip {
        (size.y - 118.).min(432.)
    } else {
        size.y
    };
    let mut body = col()
        .key("conversation")
        .size(w, h)
        .px(if pip { 14. } else { 26. })
        .pt(if pip { 10. } else { 18. })
        .pb(if pip { 14. } else { 24. })
        .gap(12.);
    let mut header = row().w_full().gap(9.).center_y().h(32.).child(
        el().key("shuffle-avatar")
            .size(29., 29.)
            .center()
            .role("button")
            .help("Change avatar")
            .on_press(move |s: &mut Studio| {
                s.edit("Change avatar", |scene| {
                    let seed = scene.doc.agent(id).unwrap().avatar.wrapping_add(1);
                    scene.apply(Edit::SetAvatar { id, seed })
                })
            })
            .child(crate::avatar::agent(
                s,
                t,
                agent,
                29.,
                !agent.notes.is_empty(),
            )),
    );
    if s.editing(Field::AgentName(id)) {
        header = header.child(fields::field(s, t, "agent-name", Field::AgentName(id)));
    } else {
        header = header
            .child(
                el().key("agent-name")
                    .h(26.)
                    .center_y()
                    .radius(6.)
                    .hover(t.hover)
                    .px(8.)
                    .shrink()
                    .min_w(0.)
                    .on_press(move |s: &mut Studio, tx: &mut Tx| {
                        s.start_field(Field::AgentName(id), tx)
                    })
                    .child(t.title(&agent.name).min_w(0.).shrink().truncate()),
            )
            .child(spacer());
    }
    let connected = s.cloud.can_run(&agent.model);
    header = header.child(s.model_button(agent, t, pip));
    if !pip && connected {
        let place = if agent.model.local() {
            "This Mac"
        } else {
            "Cloud"
        };
        header = header.child(label(place, 11.5, 480., t.faint));
    }
    if pip {
        header = header
            .child(
                t.button("expand-agent", "Open tab", &i::EXPAND)
                    .size(24., 24.)
                    .on_press(move |s: &mut Studio, tx: &mut Tx| s.set_tab(Some(id), tx)),
            )
            .child(
                t.button("unpin-agent", "Dismiss", &i::CLOSE)
                    .size(24., 24.)
                    .on_press(|s: &mut Studio| s.pinned = None),
            );
    } else {
        header = header.child(
            t.button("pin-agent", "Show on canvas", &i::PIP)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.pin(id, tx)),
        );
    }
    body = body.child(header);
    if agent.notes.is_empty() {
        body = body.child(empty(s, t, agent, pip, h, connected));
    } else {
        let chat = Messages::new(t, w - if pip { 28. } else { 52. }, pip);
        let mut history = col()
            .key("notes")
            .w_full()
            .py(if pip { 3. } else { 8. })
            .gap(if pip { 20. } else { 28. })
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec { stick_bottom: true });
        for (index, note) in agent.notes.iter().enumerate() {
            history = history.child(chat.turn(s, agent, index, note, connected));
        }
        body = body.child(history);
        if !connected {
            body = body.child(connect(s, t, agent));
        }
    }
    let note = if !connected {
        "Write a note without sending it to the agent…"
    } else if agent.trainer {
        "Give feedback or ask for a design…"
    } else {
        "Describe a design…"
    };
    let submit = if !connected {
        "Save in project"
    } else if agent.model.local() {
        "Send via ChatGPT"
    } else {
        "Send to agent"
    };
    let tools = row()
        .w_full()
        .gap(if pip { 10. } else { 14. })
        .center_y()
        .child(role_picker(agent, t))
        .child(spacer())
        .child(crate::summary::picker(s, t, pip))
        .child(
            el().key("save-note")
                .size(28., 28.)
                .radius(14.)
                .center()
                .fill(if bot.brief.text.trim().is_empty() {
                    t.faint
                } else {
                    t.accent
                })
                .role("button")
                .label(submit)
                .help(submit)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.note(id, tx))
                .child(icon(&i::SEND, 15.).color(Color::WHITE)),
        );
    let composer = col()
        .w_full()
        .padding(10.)
        .gap(6.)
        .radius(15.)
        .continuous_corners()
        .border(1., t.line)
        .fill(t.field)
        .child(
            text_input(&bot.brief, TextStyle::new(13., 440.).lh(18.))
                .key("agent-brief")
                .label(note)
                .w_full()
                .px(4.)
                .h(if pip { 38. } else { 66. })
                .placeholder(note, t.faint)
                .color(t.text)
                .no_focus_ring()
                .on_edit_opt(move |s: &mut Studio| {
                    s.bots.iter_mut().find(|b| b.id == id).map(|b| &mut b.brief)
                })
                .on_submit(move |s: &mut Studio, tx| s.note(id, tx)),
        )
        .child(tools);
    body = body.child(composer);
    if pip {
        body.absolute(size.x - w - 14., size.y - h - 84.)
            .fill(t.panel)
            .radius(18.)
            .continuous_corners()
            .border(1., t.edge)
            .shadow(5., 24., Color::BLACK.alpha(0.16))
    } else {
        row()
            .key("agent-view")
            .size(size.x, size.y)
            .fill(t.panel)
            .child(el().grow(1.).min_w(0.).h_full().center().child(body))
            .children(s.summary.then(|| crate::summary::sidebar(s, t, side, h)))
    }
}

fn connect(s: &Studio, t: Theme, a: &Agent) -> El {
    if a.model.local() {
        return t
            .action("connect-agent", "Connect ChatGPT", false)
            .on_press(Studio::settings);
    }
    let title = if s.cloud.authenticated() {
        "Save project to Cloud"
    } else {
        "Sign in to Cloud"
    };
    t.action("connect-agent", title, false)
        .on_press(Studio::open_cloud)
}
fn empty(s: &Studio, t: Theme, a: &Agent, pip: bool, h: f32, connected: bool) -> El {
    let mut content = col()
        .key("agent-start")
        .grow(1.)
        .min_h(0.)
        .w_full()
        .center()
        .gap(if pip { 6. } else { 13. });
    if !pip || h > 390. {
        content = content.child(crate::avatar::agent(
            s,
            t,
            a,
            if pip { 62. } else { 113. },
            true,
        ));
    }
    if !pip || h > 350. {
        content = content.child(label(
            if a.trainer {
                "What should change?"
            } else {
                "What are we making?"
            },
            if pip { 15. } else { 24. },
            600.,
            t.text,
        ));
    }
    if !connected {
        content = content.child(connect(s, t, a));
    }
    content.child(
        label(
            if !connected && a.model.local() {
                "Connect your ChatGPT account in Settings to run this model on your Mac."
            } else if !connected {
                "Cloud models need a project saved to Cloud."
            } else if a.trainer {
                "Select a product and describe what you want the brand guide to capture."
            } else if a.model.local() {
                "Runs on this Mac using your ChatGPT plan."
            } else {
                "Your agent can create products and edit your selection."
            },
            12.,
            450.,
            t.dim,
        )
        .wrap(),
    )
}
fn role_picker(agent: &Agent, t: Theme) -> El {
    let id = agent.id;
    const ROW: RoundedRow = RoundedRow::new(32., 10.);
    const SIDE: f32 = 28.;
    let mut modes = ROW
        .row()
        .key("agent-role")
        .label("Agent mode")
        .role("group")
        .px(ROW.inset(SIDE))
        .gap(2.)
        .fill(t.canvas);
    for (trainer, name, glyph) in [(false, "Designer", &i::PEN), (true, "Trainer", &i::TRAINER)] {
        let selected = agent.trainer == trainer;
        let mut slot = ROW
            .square(el(), SIDE)
            .key(format!("mode-{name}"))
            .role("button")
            .label(name)
            .help(name)
            .checked(selected)
            .focusable(true)
            .center()
            .child(icon(glyph, 16.).color(if selected { t.text } else { t.dim }));
        if selected {
            slot = slot
                .fill(if t.dark { t.down } else { t.panel })
                .border(0.7, t.line)
        } else {
            slot = slot.hover(t.hover)
        }
        modes = modes.child(slot.on_press(move |s: &mut Studio, tx: &mut Tx| {
            if !selected {
                s.edit("Change role", |scene| {
                    scene.doc.agent_mut(id)?.trainer = trainer;
                    Ok(())
                });
            }
            tx.focus_when_shown("agent-brief", false);
        }));
    }
    modes
}
/// A transcript is a series of messages. Only the user's words get a
/// background. Streaming and committed replies share the same text layout.
#[derive(Clone, Copy)]
pub struct Messages {
    t: Theme,
    compact: bool,
    limit: f32,
}

impl Messages {
    pub fn new(t: Theme, width: f32, compact: bool) -> Self {
        Self {
            t,
            compact,
            limit: (width * if compact { 0.86 } else { 0.76 }).floor(),
        }
    }

    fn text(self, content: &str) -> El {
        let style = if self.compact {
            TextStyle::new(13., 400.).lh(18.)
        } else {
            TextStyle::new(14., 400.).lh(21.)
        };
        rune::text(content.to_owned())
            .font(style)
            .color(self.t.text)
            .wrap()
            .selectable(true)
    }

    pub fn user(self, key: String, content: &str) -> El {
        let (x, y, radius) = if self.compact {
            (12., 7., 15.)
        } else {
            (16., 9., 18.)
        };
        row().w_full().child(spacer()).child(
            el().key(key)
                .max_w(self.limit)
                .px(x)
                .py(y)
                .radius(radius)
                .continuous_corners()
                .fill(self.t.field)
                .child(self.text(content).max_w(self.limit - 2. * x)),
        )
    }

    pub fn reply(self, key: String, content: &str) -> El {
        crate::markdown::message(content, self.t, self.compact).key(key)
    }

    fn actions(self, s: &Studio, agent: &Agent, index: usize, note: &Note) -> Option<El> {
        let id = agent.id;
        let t = self.t;
        let mut actions = row()
            .key(format!("message-actions-{index}"))
            .w_full()
            .center_y()
            .gap(2.)
            .child(spacer());
        let teach = agent.trainer || note.feedback;
        let context = |key: String, desc: String, name: &str, glyph: &'static rune::Icon| {
            row()
                .key(key)
                .role("button")
                .focusable(true)
                .label(desc.clone())
                .help(desc)
                .h(24.)
                .px(6.)
                .gap(4.)
                .center_y()
                .max_w(self.limit - if teach { 26. } else { 0. })
                .min_w(0.)
                .shrink()
                .radius(7.)
                .continuous_corners()
                .hover(t.hover)
                .press(t.down)
                .child(icon(glyph, 13.).color(t.faint).a11y_hidden())
                .child(label(name, 11.5, 460., t.dim).min_w(0.).shrink().truncate())
        };
        if let Some(pin) = &note.pin {
            let pin_id = pin.id;
            let title = if pin.resolved { "Resolved" } else { "View pin" };
            let name = format!("{title} · {}", note.context);
            let help = format!(
                "Show comment at {:.0}, {:.0}",
                pin.anchor.point.x, pin.anchor.point.y
            );
            actions = actions.child(
                context(format!("show-pin-{pin_id}"), help, &name, &i::COMMENT)
                    .on_press(move |s: &mut Studio, tx: &mut Tx| s.open_thread(pin_id, true, tx)),
            );
        } else if let Some(layer) = note.layer.and_then(|id| s.doc().get(id)) {
            let layer_id = layer.id;
            let glyph = if s.doc().pages.iter().any(|p| p.id == layer_id) {
                &i::PAGE
            } else {
                &i::LAYERS
            };
            actions = actions.child(
                context(
                    format!("focus-{index}"),
                    format!("Show on canvas · {}", note.context),
                    &layer.name,
                    glyph,
                )
                .on_press(move |s: &mut Studio, tx: &mut Tx| {
                    s.pin(id, tx);
                    s.go_to_layer(layer_id);
                }),
            );
        } else if !teach {
            return None;
        }
        if teach {
            actions = actions.child(
                t.button(
                    format!("teach-{index}"),
                    "Create rule from feedback",
                    &i::CHECKLIST,
                )
                .size(24., 24.)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.rule_from_note(id, index, tx)),
            );
        }
        Some(actions)
    }

    fn turn(self, s: &Studio, agent: &Agent, index: usize, note: &Note, connected: bool) -> El {
        let id = agent.id;
        let t = self.t;
        let mut turn = col()
            .key(format!("note-{index}"))
            .w_full()
            .gap(if self.compact { 10. } else { 14. })
            .child(
                col()
                    .w_full()
                    .gap(3.)
                    .child(self.user(format!("user-{index}"), &note.text))
                    .children(self.actions(s, agent, index, note)),
            );
        turn = turn.children(self.trace(s, id, index, note));
        if let Some(pin) = &note.pin {
            for (n, reply) in pin.replies.iter().enumerate() {
                let key = format!("reply-{}-{n}", pin.id);
                turn = turn.child(if reply.from_agent {
                    self.reply(key, &reply.text)
                } else {
                    self.user(key, &reply.text)
                });
            }
        }
        let answer_key = format!("answer-{index}");
        let live = s.cloud.queued(id, index);
        if !live && let Some(caption) = note.pause_caption() {
            turn = turn.child(t.caption(caption).w_full().wrap());
        }
        if let Some(text) = &note.answer
            && (!note.can_continue() || !live)
        {
            turn = turn.child(self.reply(answer_key.clone(), text));
        }
        if live {
            use crate::cloud::Progress;
            turn = turn.child(match s.cloud.progress(id, index) {
                Progress::Reply(text) => self.reply(answer_key, text),
                Progress::Activity(status) => row()
                    .key(format!("progress-{index}"))
                    .w_full()
                    .center_y()
                    .gap(7.)
                    .child(crate::avatar::agent(
                        s,
                        t,
                        agent,
                        if self.compact { 26. } else { 34. },
                        false,
                    ))
                    .child(
                        label(status, if self.compact { 12. } else { 13. }, 450., t.dim)
                            .w(0.)
                            .grow(1.)
                            .min_w(0.)
                            .wrap(),
                    ),
            });
        } else if connected
            && (note.answer.is_none() || note.can_continue())
            && note.pin.as_ref().is_none_or(|p| {
                !p.resolved
                    && (note.can_continue() || !p.replies.last().is_some_and(|r| r.from_agent))
            })
        {
            let problem = s.cloud.agent_error(id, index);
            if let Some(error) = problem {
                turn = turn.child(label(error, 12., 460., t.danger).w_full().wrap());
            }
            let label = if problem.is_some() {
                "Retry"
            } else if note.can_continue() {
                "Continue"
            } else {
                "Send to agent"
            };
            turn = turn.child(
                row().w_full().child(
                    t.action(&format!("send-{id}-{index}"), label, false)
                        .on_press(move |s: &mut Studio| s.send_note(id, index)),
                ),
            );
        }
        turn
    }
}

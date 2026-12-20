//! The tab and canvas popover share one project conversation.
use crate::{
    commands::Command,
    fields::{self, Field},
    icons as i,
    state::Studio,
    theme::*,
};
use canvas_core::{Agent, Edit, Id, Note, Point};
use rune::{
    Color, El, ScrollSpec, Shape, TextEdit, TextStyle, Tx, canvas, col, el, icon, row, text_input,
};
use std::f32::consts::TAU;

pub fn avatar(seed: u32, size: f32) -> El {
    let palette = [
        0x39D3AB, 0xFFA64D, 0x9189FF, 0xFF7594, 0x56B8FF, 0xC4D84B, 0xDA85EE, 0xFC7855,
    ];
    let hue = palette[seed as usize % palette.len()];
    let petals = 5. + (seed % 5) as f32;
    let phase = seed as f32 * 0.94;
    let points = (0..100)
        .map(|index| {
            let t = TAU * index as f32 / 100.;
            let r = 0.435 + 0.042 * (petals * t + phase).cos() + 0.018 * (3. * t - phase).sin();
            [(0.5 + r * t.cos()) * size, (0.5 + r * t.sin()) * size]
        })
        .collect::<Vec<_>>();
    let mut art = canvas(Shape::new().fill(points, rgb(hue))).size(size, size);
    for j in [0., 1.] {
        let w = size * 0.175;
        let h = w * 1.45;
        let eye = el()
            .size(w, h)
            .absolute(size * (0.29 + j * 0.225), size * 0.345)
            .radius(w * 0.5)
            .fill(Color::WHITE)
            .child(
                el().size(w * 0.57, h * 0.62)
                    .absolute(w * (0.2 + phase.sin() * 0.14), h * 0.23)
                    .radius(w * 0.4)
                    .fill(rgb(0x171722)),
            );
        art = art.child(eye);
    }
    art.a11y_hidden()
}
impl Studio {
    pub fn pin(&mut self, id: Id, tx: &mut Tx) {
        self.set_tab(None, tx);
        self.pinned = Some(id);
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
    let w = if pip {
        (size.x - 28.).min(343.)
    } else {
        size.x.min(748.)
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
            .child(avatar(agent.avatar, 29.)),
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
                    .px(4.)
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
                    .size(23., 24.)
                    .on_press(move |s: &mut Studio, tx: &mut Tx| s.set_tab(Some(id), tx)),
            )
            .child(
                t.button("unpin-agent", "Dismiss", &i::CLOSE)
                    .size(23., 24.)
                    .on_press(|s: &mut Studio| s.pinned = None),
            );
    } else {
        header = header.child(
            t.button("pin-agent", "Show on canvas", &i::PIP)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.pin(id, tx)),
        );
    }
    body = body.child(header).child(el().w_full().center().child(
        el().w(if pip { w - 28. } else { 272. }).child(segments(
            t,
            "agent-role",
            &["Designer", "Trainer"],
            usize::from(agent.trainer),
            move |s, j, _| {
                s.edit("Change role", |scene| {
                    scene.doc.agent_mut(id)?.trainer = j == 1;
                    Ok(())
                })
            },
        )),
    ));
    if agent.notes.is_empty() {
        body = body.child(empty(s, t, agent, pip, h, connected));
    } else {
        let mut history = col()
            .key("notes")
            .w_full()
            .gap(16.)
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec { stick_bottom: true });
        for (index, note) in agent.notes.iter().enumerate() {
            let target = note.layer.filter(|&id| s.doc().get(id).is_some());
            let head = label(
                format!(
                    "{}  ·  {}",
                    if note.pin.is_some() {
                        "Comment"
                    } else if note.feedback {
                        "Feedback"
                    } else {
                        "Brief"
                    },
                    note.context
                ),
                11.,
                515.,
                t.dim,
            )
            .truncate();
            let mut bubble = col()
                .key(format!("note-{index}"))
                .w_full()
                .gap(7.)
                .padding(12.)
                .fill(t.field)
                .radius(12.)
                .continuous_corners()
                .child(head)
                .child(
                    label(&note.text, 13., 445., t.text)
                        .w_full()
                        .wrap()
                        .selectable(true),
                );

            if let Some(pin) = &note.pin {
                let id = pin.id;
                let subtitle = if pin.resolved { "Resolved" } else { "View pin" };
                bubble = bubble.child(
                    row()
                        .key(format!("show-pin-{id}"))
                        .gap(6.)
                        .h(23.)
                        .center_y()
                        .on_press(move |s: &mut Studio, tx: &mut Tx| s.open_thread(id, true, tx))
                        .child(icon(&i::COMMENT, 14.).color(t.accent))
                        .child(label(
                            format!(
                                "{subtitle}  ·  {:.0}, {:.0}",
                                pin.anchor.point.x, pin.anchor.point.y
                            ),
                            11.5,
                            520.,
                            t.accent,
                        )),
                );
                for reply in &pin.replies {
                    bubble = bubble
                        .child(t.caption(if reply.from_agent { &agent.name } else { "You" }))
                        .child(
                            label(&reply.text, 13., 440., t.text)
                                .w_full()
                                .wrap()
                                .selectable(true),
                        );
                }
            } else if let Some(layer) = target {
                bubble = bubble.child(
                    row()
                        .key(format!("review-{index}"))
                        .w_full()
                        .center_y()
                        .gap(6.)
                        .child(
                            el().key(format!("focus-{index}"))
                                .h(23.)
                                .center_y()
                                .on_press(move |s: &mut Studio, tx: &mut Tx| {
                                    s.pin(id, tx);
                                    s.go_to_layer(layer);
                                })
                                .child(label("Show on canvas", 11.5, 540., t.accent)),
                        ),
                );
            }
            if let Some(answer) = &note.answer {
                bubble = bubble.child(label(&agent.name, 12., 580., t.accent)).child(
                    label(answer, 13., 450., t.text)
                        .w_full()
                        .wrap()
                        .selectable(true),
                );
            } else if s.cloud.queued(id, index) {
                bubble = bubble.child(
                    label(s.cloud.progress(id, index), 13., 450., t.dim)
                        .w_full()
                        .wrap(),
                );
            } else if note
                .pin
                .as_ref()
                .is_none_or(|p| !p.resolved && !p.replies.last().is_some_and(|r| r.from_agent))
                && connected
            {
                if let Some(e) = s.cloud.agent_error(id, index) {
                    bubble = bubble.child(label(e, 12., 460., t.danger).w_full().wrap());
                }
                bubble = bubble.child(
                    t.action(
                        &format!("send-{id}-{index}"),
                        if s.cloud.agent_error(id, index).is_some() {
                            "Retry"
                        } else {
                            "Send to agent"
                        },
                        false,
                    )
                    .on_press(move |s: &mut Studio| s.send_note(id, index)),
                );
            }
            if agent.trainer || note.feedback {
                bubble = bubble.child(
                    el().key(format!("teach-{index}"))
                        .role("button")
                        .label("Create rule from feedback")
                        .h(23.)
                        .center_y()
                        .on_press(move |s: &mut Studio, tx: &mut Tx| {
                            s.rule_from_note(id, index, tx)
                        })
                        .child(label("Create rule from feedback", 11.5, 545., t.accent)),
                );
            }
            history = history.child(bubble);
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
    let mut tools = row()
        .w_full()
        .gap(5.)
        .center_y()
        .child(
            t.button("agent-guide", "Project design guide", &i::BOOK)
                .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Guide, tx)),
        )
        .child(
            t.button(
                "agent-rules",
                "Show brand checks on the canvas",
                &i::CHECKLIST,
            )
            .on_press(move |s: &mut Studio, tx: &mut Tx| {
                s.pin(id, tx);
                s.inspector = true;
                s.checks = true;
            }),
        )
        .child(spacer());
    let (context, glyph, kind) = match s.scene().primary() {
        Some(layer) => (layer, &i::LAYERS, "Layer"),
        None => (s.page(), &i::PAGE, "Page"),
    };
    let description = format!("{kind} · {}", context.name);
    tools = tools
        .child(
            row()
                .key("agent-context")
                .center_y()
                .gap(4.)
                .shrink()
                .min_w(0.)
                .help(description.clone())
                .label(description)
                .child(icon(glyph, 14.).color(t.dim))
                .child(t.caption(&context.name).shrink().min_w(0.).truncate()),
        )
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
                .child(icon(if connected { &i::SEND } else { &i::PLUS }, 15.).color(Color::WHITE)),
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
        el().key("agent-view")
            .size(size.x, size.y)
            .center()
            .fill(t.panel)
            .child(body)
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
        content = content.child(avatar(a.avatar, if pip { 48. } else { 86. }));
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

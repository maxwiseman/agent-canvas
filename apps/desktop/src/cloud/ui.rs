use super::{Cloud, Job, Request};
use crate::{
    dialogs::{actions, card, overlay, title},
    icons as i,
    state::Studio,
    theme::*,
};
use rune::{El, ScrollSpec, TextStyle, Tx, col, el, icon, row, text_input};
use uuid::Uuid;

impl Studio {
    pub fn cloud_button(&self, t: Theme, wide: bool) -> El {
        let c = &self.cloud;
        let problem = c.error.is_some() || c.link.as_ref().is_some_and(|l| l.conflict);
        let status = if problem {
            "Check sync"
        } else if c.busy == Some(Job::Agent) {
            "Designing…"
        } else if let Some(link) = &c.link {
            if link.dirty(self.editor.revision()) {
                "Saving…"
            } else {
                "Saved"
            }
        } else {
            "Cloud"
        };
        let ink = if problem {
            t.danger
        } else if c.connected() {
            t.accent
        } else {
            t.dim
        };
        let mut button = row()
            .key("cloud")
            .center_y()
            .gap(6.)
            .h(28.)
            .center()
            .radius(7.)
            .continuous_corners()
            .hover(t.hover)
            .role("button")
            .label("Cloud projects")
            .help(format!("Cloud projects · {status}"))
            .focusable(true)
            .on_press(Studio::open_cloud)
            .child(
                icon(
                    if problem {
                        &i::CLOUD_ALERT
                    } else if status == "Saved" {
                        &i::CLOUD_OK
                    } else {
                        &i::CLOUD
                    },
                    17.,
                )
                .color(ink),
            );
        if wide {
            button = button.px(7.).child(label(status, 11.5, 510., ink));
        } else {
            button = button.w(28.);
        }
        button
    }

    pub fn cloud_dialog(&self, t: Theme, height: f32) -> El {
        let cloud = &self.cloud;
        let busy = cloud.busy.is_some();
        let settings = cloud.settings;
        let head = row()
            .w_full()
            .center_y()
            .gap(9.)
            .child(title(
                t,
                if settings {
                    "Settings"
                } else {
                    "Cloud projects"
                },
            ))
            .child(spacer())
            .children((!settings).then(|| {
                t.button("cloud-settings", "Settings", &i::SETTINGS)
                    .on_press(Studio::settings)
            }))
            .child(
                t.button("close-cloud", "Close", &i::CLOSE)
                    .on_press(Studio::dismiss),
            );
        let mut body = card(t, "cloud-panel", 448., true).gap(12.).child(head);
        if settings {
            body = body
                .child(t.rule())
                .child(t.title("Agent Canvas"))
                .child(
                    row()
                        .center_y()
                        .w_full()
                        .child(
                            t.caption(
                                cloud
                                    .session
                                    .as_ref()
                                    .map_or("Local projects only", |p| p.email.as_str()),
                            )
                            .min_w(0.)
                            .shrink()
                            .truncate(),
                        )
                        .child(spacer())
                        .child(
                            t.action(
                                "cloud-manage",
                                if cloud.session.is_some() && self.library.visible {
                                    "Sign out"
                                } else if cloud.session.is_some() {
                                    "Projects"
                                } else {
                                    "Sign in"
                                },
                                false,
                            )
                            .on_press(|s: &mut Studio, tx: &mut Tx| {
                                if s.library.visible && s.cloud.session.is_some() {
                                    s.sign_out();
                                } else {
                                    s.open_cloud(tx);
                                }
                            }),
                        ),
                )
                .child(t.rule())
                .child(t.title("ChatGPT"));
            body = super::chatgpt::settings(self, t, body);
        } else if let Some(session) = &cloud.session {
            body = body.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.)
                    .child(t.caption(&session.email).min_w(0.).shrink().truncate())
                    .child(spacer())
                    .child(
                        t.action("sign-out", "Sign out", false)
                            .disabled(
                                busy || cloud
                                    .link
                                    .as_ref()
                                    .is_some_and(|l| l.dirty(self.editor.revision())),
                            )
                            .on_press(Studio::sign_out),
                    ),
            );
            if let Some(link) = &cloud.link {
                if link.conflict {
                    body=body.child(t.title("A newer cloud version is available"))
                        .child(t.caption("Keep both to save your current work as a new project, or open the cloud version.").wrap().w_full());
                    let id = Uuid::parse_str(&link.head.id).ok();
                    body = body.child(
                        actions()
                            .child(spacer())
                            .child(
                                t.action("reload-cloud", "Open cloud version", false)
                                    .disabled(busy)
                                    .on_press(move |s: &mut Studio, tx: &mut Tx| {
                                        if let Some(id) = id {
                                            s.request(Request::Cloud(id), tx);
                                        }
                                    }),
                            )
                            .child(
                                t.action("keep-both", "Keep both", true)
                                    .disabled(busy)
                                    .on_press(Studio::save_to_cloud),
                            ),
                    );
                } else {
                    let message = if link.dirty(self.editor.revision()) {
                        "Changes waiting to sync".into()
                    } else {
                        format!("Saved to cloud  ·  Revision {}", link.head.revision)
                    };
                    body = body.child(t.caption(message));
                    if cloud.error.is_some() {
                        body = body.child(
                            t.action("retry-save", "Retry sync", false)
                                .disabled(busy)
                                .on_press(Studio::retry_save),
                        );
                    }
                }
            } else if !self.library.visible {
                body=body.child(t.caption("Save this canvas to sync edits, chat, comments and brand assets. Choose where each agent runs from its model menu.").wrap().w_full())
                    .child(t.action("save-cloud","Save to Cloud",true).w_full().disabled(busy).on_press(Studio::save_to_cloud));
            }
            body = body.child(t.rule()).child(
                row()
                    .center_y()
                    .w_full()
                    .child(t.title("Your projects"))
                    .child(spacer())
                    .child(
                        t.button("refresh-projects", "Refresh projects", &i::REFRESH)
                            .disabled(busy)
                            .on_press(Studio::list_projects),
                    ),
            );
            let mut list = col()
                .key("project-list")
                .w_full()
                .h((height - 390.).clamp(80., 212.))
                .gap(3.)
                .scroll(ScrollSpec::default());
            if cloud.projects.is_empty() {
                list = list.child(t.caption(if busy {
                    "Loading projects…"
                } else {
                    "Your saved projects will appear here."
                }));
            }
            for p in &cloud.projects {
                let Ok(id) = Uuid::parse_str(&p.id) else {
                    continue;
                };
                let opened = cloud.link.as_ref().is_some_and(|l| l.head.id == p.id);
                let mut item = row()
                    .key(format!("project-{id}"))
                    .h(40.)
                    .w_full()
                    .pl(11.)
                    .pr(14.)
                    .gap(11.)
                    .center_y()
                    .radius(9.)
                    .role("button")
                    .label(&p.name)
                    .hover(t.hover)
                    .disabled(busy || opened)
                    .on_press(move |s: &mut Studio, tx: &mut Tx| s.request(Request::Cloud(id), tx))
                    .child(icon(&i::CANVAS, 17.).color(if opened { t.accent } else { t.dim }))
                    .child(t.title(&p.name).min_w(0.).shrink().truncate())
                    .child(spacer());
                if opened {
                    item = item.child(t.caption("Open"));
                } else {
                    item = item.child(t.caption(format!("Rev {}", p.revision)));
                }
                list = list.child(item);
            }
            body = body.child(list);
        } else {
            body = body
                .child(
                    t.caption("Sign in to sync projects and work with cloud agents.")
                        .w_full()
                        .wrap(),
                )
                .children((cloud.login_locked && !cloud.join).then(|| {
                    t.action("unlock-cloud", "Use saved login…", false)
                        .w_full()
                        .disabled(busy)
                        .help("Ask Keychain for your Agent Canvas login")
                        .on_press(Studio::use_saved_login)
                }))
                .child(login_input(cloud, t, 0))
                .child(login_input(cloud, t, 1));
            if cloud.join {
                body = body.child(login_input(cloud, t, 2));
                // Only a development build can fill in the invite by itself.
                if cfg!(debug_assertions) {
                    body = body.child(
                        t.caption("Leave the code blank to use this checkout’s private invite.")
                            .wrap()
                            .w_full(),
                    );
                }
            }
            body = body.child(
                actions()
                    .child(
                        t.action(
                            "toggle-sign-up",
                            if cloud.join {
                                "Use existing account"
                            } else {
                                "Create account"
                            },
                            false,
                        )
                        .disabled(busy)
                        .on_press(|s: &mut Studio| {
                            s.cloud.join = !s.cloud.join;
                            s.cloud.error = None;
                        }),
                    )
                    .child(spacer())
                    .child(
                        t.action(
                            "cloud-enter",
                            if busy {
                                "Connecting…"
                            } else if cloud.join {
                                "Create account"
                            } else {
                                "Sign in"
                            },
                            true,
                        )
                        .disabled(busy)
                        .on_press(Studio::sign_in),
                    ),
            );
        }
        if !settings && let Some(error) = &cloud.error {
            body = body.child(label(error, 12., 490., t.danger).wrap().w_full());
        }
        overlay(body)
    }
}

fn login_input(c: &Cloud, t: Theme, n: u8) -> El {
    let (key, prompt, buffer) = match n {
        0 => ("cloud-email", "Email", &c.email),
        1 => (
            "cloud-password",
            if c.join {
                "Password · 8 or more characters"
            } else {
                "Password"
            },
            &c.password,
        ),
        _ => ("cloud-invite", "Invite code", &c.invite),
    };
    el().h(38.)
        .w_full()
        .px(10.)
        .center_y()
        .fill(t.field)
        .border(1., t.line)
        .radius(9.)
        .child(
            text_input(buffer, TextStyle::new(13., 450.))
                .key(key)
                .w_full()
                .h(30.)
                .single_line()
                .align_y(rune::Align::Center)
                .label(prompt)
                .color(t.text)
                .placeholder(prompt, t.faint)
                .no_focus_ring()
                .on_edit_opt(move |s: &mut Studio| {
                    Some(match n {
                        0 => &mut s.cloud.email,
                        1 => &mut s.cloud.password,
                        _ => &mut s.cloud.invite,
                    })
                })
                .on_submit(move |s: &mut Studio, tx: &mut Tx| {
                    if n == 0 {
                        tx.focus_when_shown("cloud-password", false);
                    } else {
                        s.sign_in();
                    }
                }),
        )
}

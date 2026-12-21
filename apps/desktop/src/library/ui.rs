use super::{Action, Card, Library, Scope, Sheet, Source, Studio, local::millis};
use crate::{dialogs, files::Request, icons as i, theme::*, window};
use rune::{
    Color, Cx, El, Icon, Pixels, ScrollSpec, TextStyle, Tx, col, el, icon, row, text_input,
};
use std::time::SystemTime;

pub fn view(s: &Studio, t: Theme, cx: &mut Cx<Studio>, size: canvas_core::Point) -> El {
    let chrome = cx.chrome_insets();
    let home = &s.library;
    let bar = row()
        .key("titlebar")
        .w_full()
        .h(window::TITLEBAR)
        .center_y()
        .pl(chrome.leading + 18.)
        .pr(chrome.trailing + 13.)
        .gap(9.)
        .window_drag()
        .child(icon(&i::CANVAS, 18.).color(t.text))
        .child(label("Agent Canvas", 13., 630., t.text))
        .child(spacer())
        .child(
            t.button("refresh-projects", "Refresh projects", &i::REFRESH)
                .disabled(home.fetching || home.local_busy)
                .on_press(Studio::refresh_library),
        )
        .child(
            t.button("library-settings", "Settings…   ⌘,", &i::SETTINGS)
                .on_press(Studio::settings),
        );
    let width = size.x - 2. * window::EDGE;
    let sidebar = (width * 0.17).clamp(182., 242.);
    let work = width - sidebar - 1.;
    let inset = (work * 0.046).floor().clamp(24., 60.);
    let inner = work - 2. * inset;
    let title = match home.scope {
        Scope::All => "Projects",
        Scope::Cloud => "Cloud",
        Scope::Local => "On this Mac",
        Scope::Recent => "Recent",
    };
    let top = row()
        .w_full()
        .center_y()
        .gap(12.)
        .child(label(title, 25., 660., t.text))
        .child(spacer())
        .child(search(home, t, (inner * 0.32).clamp(148., 234.)))
        .child(
            row()
                .key("new-project")
                .role("button")
                .label("New project")
                .focusable(true)
                .px(13.)
                .h(34.)
                .center_y()
                .gap(7.)
                .radius(10.)
                .continuous_corners()
                .fill(t.accent)
                .hover(Color::WHITE.alpha(0.11))
                .press(Color::BLACK.alpha(0.1))
                .child(icon(&i::PLUS, 15.).color(Color::WHITE))
                .child(label("New project", 13., 570., Color::WHITE))
                .on_press(Studio::new_project),
        );
    let mut body = col()
        .key("project-grid")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .pb(30.)
        .gap(22.)
        .scroll(ScrollSpec::default());
    if let Some(error) = s.cloud.home_error().or(home.warning.as_deref()) {
        body = body.child(t.caption(error).wrap().w_full().color(t.danger));
    }
    let list = home.cards(s.cloud.authenticated());
    let all = matches!(home.scope, Scope::All) && home.search.text.trim().is_empty();
    let recent = list.iter().take_while(|p| p.opened > 0).count();
    let cols = (inner / 245.).floor().clamp(2., 5.) as usize;
    let featured = if all { recent.min(cols.min(3)) } else { 0 };
    if !list.is_empty() {
        if featured > 0 {
            body = body.child(grid(
                "Recently opened",
                &list[..featured],
                inner,
                cols.min(3),
                true,
                t,
                0,
            ));
        }
        if featured < list.len() {
            let caption = if featured > 0 {
                "More projects"
            } else if all {
                "All projects"
            } else {
                ""
            };
            body = body.child(grid(
                caption,
                &list[featured..],
                inner,
                cols,
                false,
                t,
                featured,
            ));
        }
    } else if home.local_busy || home.fetching || s.cloud.busy() {
        body = body.child(t.caption("Loading projects…"));
    } else if !home.search.text.trim().is_empty() {
        body = body.child(t.caption("No projects match your search."));
    } else if all {
        body = body.child(welcome(s, t, inner));
    } else if home.scope == Scope::Cloud && !s.cloud.authenticated() {
        body = body.child(
            col()
                .w_full()
                .gap(12.)
                .child(label(
                    "Sign in to see your cloud projects.",
                    16.,
                    550.,
                    t.text,
                ))
                .child(
                    t.action("sign-in-cloud", "Sign in", true)
                        .on_press(Studio::open_cloud),
                ),
        );
    } else {
        body = body.child(t.caption(if home.scope == Scope::Recent {
            "Open a project to see it here."
        } else {
            "No projects here yet."
        }));
    }
    let panel = col()
        .w(work)
        .h_full()
        .fill(t.panel)
        .px(inset)
        .pt(inset.min(36.))
        .gap(30.)
        .on_drop_files(Studio::drop_files)
        .child(top)
        .child(body);
    let content = row()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(rail(s, t, sidebar))
        .child(el().w(1.).h_full().fill(t.line))
        .child(panel);
    let dialog = dialogs::show(s, t, size.x, size.y).or_else(|| sheet(s, t, size.y));
    window::shell(bar, content, t.material, t.edge, cx.is_full_screen()).children(dialog)
}

fn search(home: &Library, t: Theme, w: f32) -> El {
    let mut box_ = row()
        .w(w)
        .h(34.)
        .fill(t.field)
        .radius(10.)
        .continuous_corners()
        .pl(10.)
        .pr(5.)
        .gap(6.)
        .center_y()
        .child(icon(&i::SEARCH, 15.).color(t.faint))
        .child(
            text_input(&home.search, TextStyle::new(13., 430.))
                .key("project-search")
                .single_line()
                .grow(1.)
                .min_w(0.)
                .h(30.)
                .align_y(rune::Align::Center)
                .color(t.text)
                .placeholder("Search projects", t.faint)
                .no_focus_ring()
                .label("Search projects")
                .on_edit_opt(|s: &mut Studio| Some(&mut s.library.search)),
        );
    if !home.search.text.is_empty() {
        box_ = box_.child(
            t.button("clear-search", "Clear search", &i::CLOSE)
                .size(24., 24.)
                .on_press(|s: &mut Studio| s.library.search = rune::TextEdit::new("")),
        );
    }
    box_
}

fn rail(s: &Studio, t: Theme, w: f32) -> El {
    let mut view = col().w(w).h_full().px(10.).py(18.).fill(t.panel).gap(4.);
    let row_for = |key: &str, name: &str, glyph: &'static Icon, checked: bool| {
        row()
            .key(key.to_owned())
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .w_full()
            .h(35.)
            .px(11.)
            .center_y()
            .gap(10.)
            .radius(9.)
            .continuous_corners()
            .fill(if checked {
                t.highlight
            } else {
                Color::TRANSPARENT
            })
            .hover(t.hover)
            .press(t.down)
            .child(icon(glyph, 17.).color(if checked { t.accent } else { t.dim }))
            .child(
                label(name, 13., if checked { 580. } else { 480. }, t.text)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
    };
    for (key, name, glyph, scope) in [
        ("all-projects", "All projects", &i::CANVAS, Scope::All),
        ("recent-projects", "Recent", &i::CLOCK, Scope::Recent),
        ("cloud-projects", "Cloud", &i::CLOUD, Scope::Cloud),
        ("local-projects", "On this Mac", &i::DRIVE, Scope::Local),
    ] {
        view = view.child(
            row_for(key, name, glyph, s.library.scope == scope).on_press(
                move |s: &mut Studio, tx: &mut Tx| {
                    s.library.scope = scope;
                    s.library.search = rune::TextEdit::new("");
                    tx.blur();
                },
            ),
        );
    }
    view.child(el().w_full().padding(9.).child(t.rule()))
        .child(
            row_for("open-canvas", "Open file…", &i::FOLDER, false)
                .on_press(|s: &mut Studio, tx: &mut Tx| s.request(Request::Open, tx)),
        )
        .child(
            row_for("open-example", "Forma example", &i::POSTER, false)
                .on_press(|s: &mut Studio, tx: &mut Tx| s.request(Request::Example, tx)),
        )
        .child(spacer())
        .child(
            row_for(
                "library-account",
                s.cloud.email().unwrap_or("Sign in"),
                if s.cloud.authenticated() {
                    &i::CLOUD_OK
                } else {
                    &i::CLOUD
                },
                false,
            )
            .on_press(Studio::open_cloud),
        )
}

fn welcome(s: &Studio, t: Theme, width: f32) -> El {
    let gap = 16.;
    let w = (width - gap) * 0.5;
    let mut view = col().w_full().gap(24.);
    let create = row()
        .w_full()
        .gap(gap)
        .child(option(
            t,
            w,
            "blank-shortcut",
            "Start from scratch",
            "Open an empty canvas",
            &i::PEN,
            false,
        ))
        .child(option(
            t,
            w,
            "brand-shortcut",
            "Import a brand",
            "Create a guide from assets",
            &i::BOOK,
            true,
        ));
    let sample = Card {
        source: Source::Example,
        name: "Forma Festival".into(),
        opened: 0,
        updated: 0,
        pixels: s.library.sample.clone(),
    };
    view = view.child(create).child(grid(
        "Example",
        &[&sample],
        width,
        if width < 770. { 2 } else { 3 },
        true,
        t,
        0,
    ));
    view
}

fn option(
    t: Theme,
    width: f32,
    key: &str,
    title: &str,
    detail: &str,
    glyph: &'static Icon,
    brand: bool,
) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .w(width)
        .h(84.)
        .px(15.)
        .center_y()
        .gap(13.)
        .fill(t.field)
        .radius(14.)
        .continuous_corners()
        .hover(t.hover)
        .press(t.down)
        .child(
            el().size(39., 39.)
                .radius(11.)
                .fill(t.panel)
                .center()
                .child(icon(glyph, 21.).color(t.accent)),
        )
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(4.)
                .child(label(title, 14., 610., t.text).w_full().truncate())
                .child(t.caption(detail).w_full().truncate()),
        )
        .child(icon(&i::RIGHT, 14.).color(t.faint))
        .on_press(move |s: &mut Studio, tx: &mut Tx| {
            if s.library.sheet.is_none() {
                s.new_project();
            }
            s.library.sheet = Some(if brand { Sheet::Brand } else { Sheet::Blank });
            tx.focus_when_shown("project-name", false);
        })
}

fn grid(
    title: &str,
    items: &[&Card],
    width: f32,
    cols: usize,
    featured: bool,
    t: Theme,
    offset: usize,
) -> El {
    let gap = if width < 740. { 16. } else { 22. };
    let w = ((width + gap) / cols as f32).floor() - gap;
    let h = (w * if featured { 0.625 } else { 0.54 }).round().min(255.);
    let mut group = col().w_full().gap(17.);
    if !title.is_empty() {
        group = group.child(label(title, 15., 605., t.text));
    }
    for (n, chunk) in items.chunks(cols).enumerate() {
        let mut line = row().w_full().gap(gap);
        for (j, item) in chunk.iter().enumerate() {
            line = line.child(tile(item, w, h, t, offset + n * cols + j));
        }
        group = group.child(line);
    }
    group
}

fn fitted(p: &Pixels, w: f32, h: f32) -> El {
    let (x, y) = p.size();
    let scale = (w / x as f32).min(h / y as f32);
    el().size((x as f32 * scale).round(), (y as f32 * scale).round())
        .pixels(p)
}

fn relative(time: i64) -> String {
    let minutes = (millis(SystemTime::now()) - time).max(0) / 60_000;
    match minutes {
        0 => "just now".into(),
        1..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        1440..10080 => format!("{}d ago", minutes / 1440),
        _ => chrono::DateTime::from_timestamp_millis(time)
            .map(|d| d.format("%b %-d, %Y").to_string())
            .unwrap_or_default(),
    }
}
fn tile(item: &Card, w: f32, h: f32, t: Theme, index: usize) -> El {
    let sample = item.source == Source::Example;
    let source = item.source.clone();
    let (glyph, location) = match source {
        Source::Cloud { .. } => (&i::CLOUD, "Cloud"),
        Source::Local { .. } => (&i::DRIVE, "On this Mac"),
        Source::Example => (&i::POSTER, "Example"),
    };
    let mut caption = location.to_string();
    if item.opened > 0 {
        caption.push_str(&format!("  ·  Opened {}", relative(item.opened)));
    } else if item.updated > 0 {
        caption.push_str(&format!("  ·  Edited {}", relative(item.updated)));
    }
    let mut preview = el()
        .w_full()
        .h(h)
        .center()
        .radius(12.)
        .continuous_corners()
        .fill(if item.pixels.is_some() {
            rgb(crate::preview::MATTE)
        } else {
            t.field
        })
        .border(1., t.line)
        .clip_corners([12.; 4]);
    preview = if let Some(p) = &item.pixels {
        preview.child(fitted(p, w - 40., h - 36.))
    } else {
        preview.child(icon(&i::PAGE, 34.).color(t.faint))
    };
    let mut info = row().w_full().center_y().gap(6.).pl(2.).child(
        col()
            .grow(1.)
            .min_w(0.)
            .gap(4.)
            .child(label(&item.name, 14., 590., t.text).w_full().truncate())
            .child(
                row()
                    .w_full()
                    .gap(5.)
                    .center_y()
                    .child(icon(glyph, 13.).color(t.faint))
                    .child(
                        label(caption, 11.5, 430., t.faint)
                            .shrink()
                            .min_w(0.)
                            .truncate(),
                    ),
            ),
    );
    if !sample {
        let key = format!("project-more-{index}");
        let card = item.clone();
        info = info.child(
            t.button(&key, "Project actions", &i::ELLIPSIS)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut Studio, tx: &mut Tx| {
                    s.project_menu(card.clone(), &key, tx)
                }),
        );
    }
    col()
        .key(format!("project-{index}"))
        .role("button")
        .label(item.name.clone())
        .focusable(true)
        .w(w)
        .gap(10.)
        .cursor(rune::Cursor::Pointer)
        .focus_ring(2., 2., t.accent)
        .radius(12.)
        .continuous_corners()
        .pb(5.)
        .child(preview)
        .child(info)
        .on_press(move |s: &mut Studio, tx: &mut Tx| s.open_project(&source, tx))
}
fn sheet(s: &Studio, t: Theme, height: f32) -> Option<El> {
    let home = &s.library;
    let sheet = home.sheet.as_ref()?;
    let mut card = dialogs::card(t, "library-dialog", 478., true);
    let mut actions = dialogs::actions();
    let mut action = String::from("Create project");
    let mut danger = false;
    let mut with_name = true;
    let creating = matches!(sheet, Sheet::Blank | Sheet::Brand);
    let title = match sheet {
        Sheet::Choose => "New project",
        Sheet::Blank => "Start from scratch",
        Sheet::Brand => "Import a brand",
        Sheet::Edit(_, Action::Rename) => {
            action = "Rename".into();
            "Rename project"
        }
        Sheet::Edit(_, Action::Duplicate) => {
            action = "Duplicate".into();
            "Duplicate project"
        }
        Sheet::Edit(p, Action::Delete) => {
            with_name = false;
            danger = true;
            if matches!(p.source, Source::Local { managed: false, .. }) {
                action = "Remove".into();
                "Remove from library?"
            } else {
                action = "Delete".into();
                "Delete project?"
            }
        }
    };
    let mut header = row().w_full().center_y().gap(9.);
    if creating {
        header = header.child(
            t.button("project-back", "Back", &i::LEFT)
                .size(24., 24.)
                .on_press(|s: &mut Studio| s.library.sheet = Some(Sheet::Choose)),
        );
    }
    card = card.child(
        header
            .child(dialogs::title(t, title))
            .child(spacer())
            .child(
                t.button("project-cancel", "Close", &i::CLOSE)
                    .size(24., 24.)
                    .on_press(Studio::dismiss),
            ),
    );
    if matches!(sheet, Sheet::Choose) {
        return Some(dialogs::overlay(
            card.child(option(
                t,
                438.,
                "choose-blank",
                "Start from scratch",
                "Create a project with an empty canvas",
                &i::PEN,
                false,
            ))
            .child(option(
                t,
                438.,
                "choose-brand",
                "Import a brand",
                "Build a design guide from logos, images and PDFs",
                &i::BOOK,
                true,
            )),
        ));
    }
    if with_name {
        let name = el()
            .grow(1.)
            .min_w(0.)
            .h(38.)
            .px(10.)
            .center_y()
            .fill(t.field)
            .border(1., t.line)
            .radius(9.)
            .child(
                text_input(&home.name, TextStyle::new(13., 450.))
                    .key("project-name")
                    .w_full()
                    .h(30.)
                    .single_line()
                    .align_y(rune::Align::Center)
                    .label("Project name")
                    .color(t.text)
                    .placeholder("Project name", t.faint)
                    .no_focus_ring()
                    .on_edit_opt(|s: &mut Studio| Some(&mut s.library.name))
                    .on_submit(Studio::submit_library),
            );
        let mut fields = row().w_full().gap(10.).center_y().child(name);
        if creating && s.cloud.authenticated() {
            let mut locations = row()
                .padding(3.)
                .h(38.)
                .center_y()
                .radius(10.)
                .fill(t.field);
            for (online, key, name) in [
                (false, "create-local", "Mac"),
                (true, "create-cloud", "Cloud"),
            ] {
                locations = locations.child(
                    el().key(key)
                        .role("button")
                        .label(name)
                        .checked(online == home.online)
                        .center()
                        .h(32.)
                        .px(13.)
                        .radius(7.)
                        .hover(t.hover)
                        .fill(if online == home.online {
                            t.down
                        } else {
                            Color::TRANSPARENT
                        })
                        .child(label(
                            name,
                            12.,
                            560.,
                            if online == home.online { t.text } else { t.dim },
                        ))
                        .on_press(move |s: &mut Studio| s.library.online = online),
                );
            }
            fields = fields.child(locations);
        }
        card = card.child(fields);
    }
    if let Sheet::Edit(p, Action::Delete) = sheet {
        let detail = match p.source {
            Source::Local { managed: false, .. } => format!(
                "Remove “{}” from this list? The original file stays where it is.",
                p.name
            ),
            Source::Cloud { .. } => format!(
                "Permanently delete “{}” and its history from the cloud? This affects every device.",
                p.name
            ),
            _ => format!(
                "Permanently delete “{}” from this Mac? This cannot be undone.",
                p.name
            ),
        };
        card = card.child(t.caption(detail).wrap().w_full());
    }
    if matches!(sheet, Sheet::Brand) {
        let mut picker = col()
            .key("add-brand-files")
            .role("button")
            .label("Add files")
            .w_full()
            .center()
            .gap(5.)
            .h(if home.assets.is_empty() { 100. } else { 50. })
            .fill(t.field)
            .radius(11.)
            .border(1., t.line)
            .hover(t.hover)
            .on_press(Studio::browse_brand)
            .on_drop_files(Studio::drop_files);
        if home.assets.is_empty() {
            picker = picker.child(icon(&i::FOLDER, 23.).color(t.accent));
        }
        picker = picker.child(label(
            if home.picking {
                "Reading files…"
            } else if home.assets.is_empty() {
                "Choose files or drop them here"
            } else {
                "Add more files"
            },
            13.,
            560.,
            t.accent,
        ));
        if home.assets.is_empty() {
            picker = picker.child(t.caption("PNG, JPEG, WebP, SVG or PDF  ·  Up to 8 files"));
        }
        if home.assets.len() < 8 {
            card = card.child(picker.disabled(home.picking));
        }
        if !home.assets.is_empty() {
            let h = (home.assets.len() as f32 * 46.).min((height - 423.).clamp(80., 224.));
            let mut rows = col()
                .key("imported-files")
                .w_full()
                .h(h)
                .scroll(ScrollSpec::default());
            for (j, file) in home.assets.iter().enumerate() {
                let pdf = file.artwork.collection == Some(canvas_core::Product::Pdf);
                let mut thumb = el().size(38., 34.).center().radius(6.).fill(t.field);
                if let Some(p) = &file.pixels {
                    thumb = thumb.child(fitted(p, 34., 30.));
                }
                let mut item = row()
                    .w_full()
                    .h(46.)
                    .center_y()
                    .gap(10.)
                    .child(thumb)
                    .child(
                        label(&file.artwork.name, 13., 490., t.text)
                            .min_w(0.)
                            .shrink()
                            .truncate(),
                    )
                    .child(spacer());
                if pdf {
                    item = item.child(t.caption("PDF  ·  All pages"));
                } else {
                    item = item.child(
                        row()
                            .key(format!("brand-logo-{j}"))
                            .role("checkbox")
                            .label("Use as logo")
                            .help("Add this file as a reusable logo variant")
                            .checked(file.logo)
                            .h(27.)
                            .px(9.)
                            .gap(5.)
                            .radius(7.)
                            .center_y()
                            .hover(t.hover)
                            .fill(if file.logo { t.highlight } else { t.field })
                            .child(
                                icon(if file.logo { &i::CHECK } else { &i::PLUS }, 12.)
                                    .color(if file.logo { t.accent } else { t.dim }),
                            )
                            .child(label(
                                "Logo",
                                12.,
                                520.,
                                if file.logo { t.accent } else { t.dim },
                            ))
                            .on_press(move |s: &mut Studio| {
                                if let Some(r) = s.library.assets.get_mut(j) {
                                    r.logo = !r.logo;
                                }
                            }),
                    );
                }
                rows = rows.child(
                    item.child(
                        t.button(format!("remove-import-{j}"), "Remove", &i::CLOSE)
                            .size(24., 24.)
                            .on_press(move |s: &mut Studio| {
                                if j < s.library.assets.len() {
                                    s.library.assets.remove(j);
                                }
                            }),
                    ),
                );
            }
            card = card.child(rows.on_drop_files(Studio::drop_files));
        }
        card = card.on_drop_files(Studio::drop_files).child(
            el().w_full()
                .h(74.)
                .padding(10.)
                .radius(10.)
                .fill(t.field)
                .child(
                    text_input(&home.brief, TextStyle::new(13., 420.).lh(18.))
                        .key("brand-brief")
                        .w_full()
                        .h_full()
                        .label("Brand brief")
                        .placeholder(
                            "What should the agent know about your brand? (Optional)",
                            t.faint,
                        )
                        .color(t.text)
                        .no_focus_ring()
                        .on_edit_opt(|s: &mut Studio| Some(&mut s.library.brief)),
                ),
        );
        let info = if home.online {
            action = "Generate guide".into();
            "Pip will read the selected files with GPT-6.3 Astra and save the guide and colors to this cloud project."
        } else if s.local_model().is_some() {
            action = "Generate guide".into();
            "Pip will send the selected files to your ChatGPT subscription. The project stays on this Mac."
        } else {
            action = "Save on Mac".into();
            "Save the files on this Mac. Sign in to Cloud or connect ChatGPT in Settings to generate the guide."
        };
        card = card.child(t.caption(info).w_full().wrap());
    } else if matches!(sheet, Sheet::Blank) && !home.online {
        card = card.child(t.caption("This project will be saved on this Mac."));
    }
    let disabled = s.cloud.busy()
        || home.picking
        || with_name && home.name.text.trim().is_empty()
        || home.accepts_images() && home.assets.is_empty();
    let mut primary = t
        .action("project-submit", &action, true)
        .disabled(disabled)
        .on_press(Studio::submit_library);
    if danger {
        primary = primary.fill(t.danger);
    }
    actions = actions
        .child(spacer())
        .child(
            t.action("cancel-project", "Cancel", false)
                .on_press(Studio::dismiss),
        )
        .child(primary);
    Some(dialogs::overlay(card.child(actions)))
}

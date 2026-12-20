#![forbid(unsafe_code)]

mod agents;
mod avatar;
mod camera;
mod checks;
mod cloud;
mod commands;
mod comments;
mod deck;
mod dialogs;
mod header;
mod import;
mod inspector;
mod layers;
mod library;
mod logos;
mod output;
const FAMILIES: (&str, &str) = ("system-ui, Inter", "ui-monospace");
mod fields;
mod files;
mod icons;
#[path = "../../../packages/canvas-rune/src/surface/mod.rs"]
mod surface;
use surface::interaction;
mod markdown;
use canvas_rune as paint;
mod preview;
mod product;
mod state;
mod summary;
mod theme;
mod toolbar;
mod viewport;
mod window;

use camera::Metrics;
use rune::{App, AppSpec, ColorScheme, Cx, El, Titlebar, row};
use state::Studio;
use theme::Theme;
use window::TITLEBAR;

fn view(s: &Studio, cx: &mut Cx<Studio>) -> El {
    let mut t = Theme::new(cx.system_dark());
    t.motion = !cx.is_reduced_motion() && s.cloud.visible_window();
    let m = Metrics::new(cx.window_size(), s.layers, s.inspector);
    if s.library.visible {
        return library::view(s, t, cx, m.window);
    }
    if let Some(view) = deck::presentation(s, t, m.window) {
        return view;
    }
    let header = header::header(s, t, m, cx.chrome_insets());
    let content = if let Some(id) = s.active {
        agents::panel(
            s,
            id,
            t,
            Metrics::new(cx.window_size(), false, false).stage.size(),
            false,
        )
    } else {
        row()
            .key("workspace")
            .grow(1.)
            .w_full()
            .min_h(0.)
            .children(s.layers.then(|| layers::panel(s, t, m)))
            .child(viewport::stage(s, m, t))
            .children(s.inspector.then(|| inspector::panel(s, t, m)))
    };
    window::shell(header, content, t.material, t.edge, cx.is_full_screen())
        .children(dialogs::show(s, t, m.window.x, m.window.y))
}

fn demo_bot(s: &mut Studio, pin: bool) {
    let id = s.editor.scene.doc.add_agent("Pip".into(), pin, 0);
    s.bots.push(state::Bot {
        id,
        brief: rune::TextEdit::new(""),
    });
    if pin {
        s.pinned = Some(id);
    } else {
        s.active = Some(id);
    }
}

fn demo_messages(s: &mut Studio, pip: bool) {
    demo_bot(s, pip);
    let page = s.page().id;
    let agent = s.editor.scene.doc.agents.last_mut().unwrap();
    agent.notes=vec![
        canvas_core::Note{
            pause:None,trace:vec![],text:"Create a design reference based on the current designs".into(),
            answer:Some("I added a reference to the design guide using the festival poster, social post, and pass. The guide covers the type hierarchy, color palette, and spacing around the Forma mark.".into()),
            context:"Campaign".into(),layer:Some(page),feedback:true,pin:None,
        },
        canvas_core::Note{
            pause:None,trace:vec![],text:"What about typography?".into(),
            answer:Some("The poster uses Helvetica Neue. The large wordmark sets the scale, and the smaller text groups the dates and location along the bottom edge.".into()),
            context:"Campaign / Poster".into(),layer:Some(20),feedback:false,pin:None,
        },
    ];
}

fn demo_trace(s: &mut Studio, pip: bool) {
    demo_messages(s, pip);
    let agent = s.editor.scene.doc.agents.last_mut().unwrap();
    for (tool, title, detail) in [
        ("inspect_canvas", "Inspected layers", "32 layers"),
        ("preview_artwork", "Requested artwork", "3 previews"),
        ("write_guide", "Updated the design guide", "4 colors"),
    ] {
        agent.notes[0].trace.push(canvas_core::ToolActivity {
            tool: tool.into(),
            title: title.into(),
            detail: detail.into(),
            status: canvas_core::ToolStatus::Complete,
        });
    }
    if pip {
        agent.notes.truncate(1);
        agent.notes[0].answer = Some("The design guide is up to date.".into());
    } else {
        s.trace_expansion.insert((agent.id, 0, 1), true);
    }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--render") {
        if let Err(e) = output::run(&args[1..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    rune::set_app_id("dev.agentcanvas.desktop");
    let spec = AppSpec {
        scenes: &[
            ("deck", |s: &mut Studio| {
                s.add_product(canvas_core::Product::Deck);
                let first = s.scene().primary().unwrap().id;
                let root = s.doc().parent(first).unwrap().id;
                s.edit("Add slides", |scene| {
                    for _ in 0..2 {
                        scene.doc.edit_surface(
                            root,
                            canvas_core::SurfaceEdit::Add {
                                after: None,
                                template: None,
                            },
                        )?;
                    }
                    Ok(())
                });
            }),
            ("settings", |s: &mut Studio| {
                s.cloud.visible = true;
                s.cloud.settings = true;
            }),
            ("cloud", |s: &mut Studio| s.cloud.visible = true),
            ("join", |s: &mut Studio| {
                s.cloud.visible = true;
                s.cloud.join = true;
            }),
            ("checks", |s: &mut Studio| s.checks = true),
            ("rule", |s: &mut Studio| {
                s.rule = Some(checks::Draft::feedback(
                    s.doc(),
                    "Leave at least 42 px around this artwork.",
                    Some(21),
                ))
            }),
            ("comment", |s: &mut Studio| {
                let point = canvas_core::Point::new(207., 460.);
                s.comment = Some(comments::Composer {
                    anchor: canvas_core::Anchor::at(s.page(), point, 0.),
                    agent: None,
                    thread: None,
                    text: rune::TextEdit::new("Leave more space around this mark."),
                });
            }),
            ("agent", |s| demo_bot(s, false)),
            ("library", |s| library::demo(s, None)),
            ("library-empty", library::empty),
            ("library-new", |s| library::demo(s, Some(false))),
            ("library-brand", |s| library::demo(s, Some(true))),
            ("conversation", |s| demo_messages(s, false)),
            ("trace", |s| demo_trace(s, false)),
            ("trace-pip", |s| demo_trace(s, true)),
            ("markdown", |s| {
                demo_messages(s, false);
                let notes = &mut s.editor.scene.doc.agents.last_mut().unwrap().notes;
                notes.truncate(1);
                notes[0].answer=Some("## Forma Festival\nUse **Ultramarine** for the primary mark and *warm paper* as the base.\n\n- Leave `24 px` of clear space on each side.\n- Check the [design system](https://example.com).\n\n> Use the reversed mark on dark backgrounds.\n\n| Color | Value |\n|:---|:---|\n| Ink | `#141416` |\n| Paper | `#F9F5EC` |\n\n```css\n--accent: #2038ed;\n```".into());
            }),
            ("conversation-pip", |s| demo_messages(s, true)),
            ("reference", |s: &mut Studio| {
                s.select(20, false);
                demo_bot(s, false)
            }),
            ("pip", |s| demo_bot(s, true)),
            ("apparel", |s: &mut Studio| {
                s.switch_page(s.doc().pages[1].id)
            }),
            ("color", |s: &mut Studio| {
                s.select(21, false);
                s.picker = Some(fields::ColorTarget::Fill);
            }),
            ("type", |s: &mut Studio| s.select(22, false)),
            ("poster", |s: &mut Studio| s.select(20, false)),
            ("assets", |s: &mut Studio| s.assets = true),
            ("blank", |s: &mut Studio| {
                *s = Studio::new(canvas_core::Document::new("Untitled"))
            }),
        ],
        on_key: Some(Studio::key),
        min_size: Some((852., 540.)),
        families: FAMILIES,
        ..AppSpec::new("Agent Canvas", (1360., 860.), Studio::default, view)
    };
    let app = commands::install(App::new(spec));
    let handle = app.handle();
    app.init(move || {
        let mut s = Studio::default();
        // Rune calls init for offscreen snapshots, scripts and scene inspection too.
        // These fixtures must never start account, network or autosave work.
        if !rune::is_headless() {
            s.cloud.initialize(handle.clone());
            s.handle = Some(handle);
            s.start_library();
        }
        s
    })
    .on_open_files(|s, paths, tx| {
        if let Some(path) = paths.first() {
            s.open_or_confirm(path.clone(), tx);
        }
    })
    .on_window_event(Studio::cloud_event)
    .on_close_request(Studio::on_close)
    .on_quit_request(Studio::on_quit)
    .on_key_capture(Studio::capture)
    .on_key_up_capture(|s, e, _| {
        if let rune::Key::Text(k) = &e.key
            && k == " "
        {
            s.space = false;
            return true;
        }
        false
    })
    .titlebar(Titlebar::new(TITLEBAR))
    .color_scheme(ColorScheme::System)
    .transparent(cfg!(target_os = "macos"))
    .run();
}
#[cfg(test)]
mod tests;

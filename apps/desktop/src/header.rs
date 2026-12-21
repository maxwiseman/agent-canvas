use crate::{
    camera::Metrics,
    commands::Command,
    fields::{self, Field},
    icons as i,
    state::Studio,
    theme::*,
    window::TITLEBAR,
};
use rune::{ChromeInsets, Color, El, PopupItem, PopupMenu, Tx, el, icon, row};

pub fn header(s: &Studio, t: Theme, m: Metrics, chrome: ChromeInsets) -> El {
    const TAB_SIDE: f32 = 32.;
    const TAB: RoundedRow = RoundedRow::new(TAB_SIDE, 10.);
    const CLOSE: f32 = 22.;
    let leading = chrome.leading + 14.;
    let trailing = chrome.trailing + 13.;
    let width = m.window.x - leading - trailing;
    let mut bar = row()
        .key("titlebar")
        .h(TITLEBAR)
        .w_full()
        .pl(leading)
        .pr(trailing)
        .center_y()
        .gap(5.)
        .window_drag()
        .child(
            TAB.square(
                t.button("projects-home", "Projects   ⇧⌘O", &i::HOME),
                TAB_SIDE,
            )
            .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Library, tx)),
        )
        .child(
            TAB.square(el(), TAB_SIDE)
                .key("canvas-tab")
                .role("tab")
                .label("Canvas")
                .help("Canvas   ⌘1")
                .checked(s.active.is_none())
                .focusable(true)
                .center()
                .fill(if s.active.is_none() {
                    t.down
                } else {
                    Color::TRANSPARENT
                })
                .hover(t.hover)
                .on_press(|s: &mut Studio, tx: &mut Tx| s.set_tab(None, tx))
                .child(icon(&i::CANVAS, 18.).color(t.text)),
        );
    let room = (width - if width > 920. { 627. } else { 575. }).max(112.);
    let max = (room / 100.).floor() as usize;
    let tab_width = (room / s.bots.len().clamp(1, max) as f32 - 5.).clamp(94., 158.);
    let first = s
        .active
        .and_then(|id| s.bots.iter().position(|b| b.id == id))
        .unwrap_or(0)
        .saturating_sub(max - 1);
    for bot in s.bots.iter().skip(first).take(max) {
        let id = bot.id;
        let Some(profile) = s.doc().agent(id) else {
            continue;
        };
        let active = s.active == Some(id);
        bar = bar.child(
            TAB.row()
                .key(format!("agent-tab-{id}"))
                .w(tab_width)
                .px(TAB.inset(CLOSE))
                .gap(6.)
                .fill(if active { t.down } else { Color::TRANSPARENT })
                .hover(t.hover)
                .role("tab")
                .checked(active)
                .label(&profile.name)
                .focusable(true)
                .on_press(move |s: &mut Studio, tx: &mut Tx| s.set_tab(Some(id), tx))
                .child(crate::avatar::agent(s, t, profile, 22., false))
                .child(
                    label(&profile.name, 12., if active { 570. } else { 490. }, t.text)
                        .shrink()
                        .min_w(0.)
                        .truncate(),
                )
                .child(spacer())
                .child(
                    TAB.square(el(), CLOSE)
                        .key(format!("close-tab-{id}"))
                        .center()
                        .role("button")
                        .label("Close tab")
                        .hover(t.down)
                        .on_press(move |s: &mut Studio, tx: &mut Tx| s.close_bot(id, tx))
                        .child(icon(&i::CLOSE, 13.).color(t.dim)),
                ),
        );
    }
    if s.bots.len() > max || s.doc().agents.len() > s.bots.len() {
        bar = bar.child(
            TAB.square(t.button("agent-menu", "Project agents", &i::DOWN), TAB_SIDE)
                .on_press(|s: &mut Studio, tx: &mut Tx| {
                    let mut menu = PopupMenu::new();
                    for agent in &s.doc().agents {
                        menu = menu.item(
                            PopupItem::new(agent.id.to_string(), &agent.name)
                                .checked(s.active == Some(agent.id)),
                        );
                    }
                    tx.popup_menu(menu, "agent-menu", |s: &mut Studio, p, tx| {
                        if let Some(id) = p.and_then(|v| v.parse().ok()) {
                            s.open_bot(id, tx);
                        }
                    });
                }),
        );
    }
    bar = bar
        .child(
            TAB.square(
                t.button("add-agent", "New agent tab   ⌘T", &i::PLUS),
                TAB_SIDE,
            )
            .on_press(Studio::new_bot),
        )
        .child(spacer());
    let mut name = row()
        .key("file-menu")
        .gap(6.)
        .center_y()
        .h(29.)
        .px(9.)
        .radius(7.)
        .continuous_corners()
        .hover(t.hover)
        .role("button")
        .label(&s.doc().name)
        .help("Canvas menu")
        .focusable(true)
        .shrink()
        .min_w(96.)
        .max_w((width * 0.26).min(315.))
        .on_press(|s: &mut Studio, tx: &mut Tx| s.file_menu(tx));
    if s.editing(Field::Document) {
        name =
            name.w(192.)
                .fill(t.panel)
                .child(fields::field(s, t, "canvas-name", Field::Document));
    } else {
        if s.editor.dirty() {
            name = name.child(
                el().size(6., 6.)
                    .radius(3.)
                    .fill(t.faint)
                    .label("Unsaved changes"),
            );
        }
        name = name
            .child(t.title(&s.doc().name).min_w(0.).shrink().truncate())
            .child(icon(&i::DOWN, 12.).color(t.faint));
    }
    bar = bar
        .child(name)
        .child(spacer())
        .child(s.cloud_button(t, width > 920.))
        .child(t.divider());
    if s.active.is_none() {
        bar = bar
            .child(
                available(
                    t.button("undo", "Undo   ⌘Z", &i::UNDO),
                    s.editor.undo_label().is_some(),
                )
                .on_press(|s: &mut Studio| s.undo(false)),
            )
            .child(
                available(
                    t.button("redo", "Redo   ⇧⌘Z", &i::REDO),
                    s.editor.redo_label().is_some(),
                )
                .on_press(|s: &mut Studio| s.undo(true)),
            )
            .child(t.divider())
            .child(
                t.button("left", "Layers", &i::LEFT_PANEL)
                    .on_press(|s: &mut Studio| s.layers = !s.layers),
            )
            .child(
                t.button("right", "Inspector", &i::RIGHT_PANEL)
                    .on_press(|s: &mut Studio| s.inspector = !s.inspector),
            )
            .child(
                t.button("export", "Export   ⇧⌘E", &i::EXPORT)
                    .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Export, tx)),
            );
    } else {
        bar = bar
            .child(
                t.button("guide", "Design guide", &i::GUIDE)
                    .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Guide, tx)),
            )
            .child(
                t.button(
                    "show-checks",
                    "Show brand checks on the canvas",
                    &i::CHECKLIST,
                )
                .on_press(|s: &mut Studio, tx: &mut Tx| s.run(Command::Checks, tx)),
            )
            .child(
                t.button(
                    "toggle-summary",
                    if s.summary {
                        "Hide summary"
                    } else {
                        "Show summary"
                    },
                    &i::RIGHT_PANEL,
                )
                .checked(s.summary)
                .on_press(|s: &mut Studio| s.summary = !s.summary),
            );
    }
    bar
}

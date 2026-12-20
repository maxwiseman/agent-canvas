use rune::{Color, El, Icon, TextStyle, el, icon, text};

pub fn rgb(v: u32) -> Color {
    fn linear(x: u32) -> f32 {
        let c = (x & 255) as f32 / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    Color {
        r: linear(v >> 16),
        g: linear(v >> 8),
        b: linear(v),
        a: 1.,
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub motion: bool,
    pub material: Color,
    pub edge: Color,
    pub panel: Color,
    pub canvas: Color,
    pub grid: Color,
    pub field: Color,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub line: Color,
    pub accent: Color,
    pub highlight: Color,
    pub hover: Color,
    pub down: Color,
    pub component: Color,
    pub danger: Color,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        let color = |light, darker| rgb(if dark { darker } else { light });
        let ink = if dark { Color::WHITE } else { Color::BLACK };
        Self {
            dark,
            motion: true,
            material: color(0xE3E4E7, 0x29292B),
            edge: color(0xC9CACE, 0x444447),
            panel: color(0xFCFCFD, 0x252527),
            canvas: color(0xEDEEF0, 0x19191B),
            grid: color(0xCFD1D6, 0x343437),
            field: color(0xF0F0F2, 0x323235),
            text: color(0x1C1C20, 0xF1F1F3),
            dim: color(0x595B64, 0xBFC0C5),
            faint: color(0x747680, 0x999BA2),
            line: color(0xDFE0E4, 0x39393B),
            accent: color(0x0079F9, 0x0A84FF),
            highlight: color(0xE0EDFF, 0x203E61),
            hover: ink.alpha(if dark { 0.075 } else { 0.055 }),
            down: ink.alpha(0.13),
            component: color(0x8042CC, 0xCA98FF),
            danger: color(0xC62628, 0xFF6A68),
        }
    }
    pub fn title(self, s: impl Into<String>) -> El {
        label(s, 13., 610., self.text)
    }
    pub fn caption(self, s: impl Into<String>) -> El {
        label(s, 12., 460., self.dim)
    }
    pub fn rule(self) -> El {
        el().w_full().h(1.).fill(self.line)
    }
    pub fn divider(self) -> El {
        el().w(1.).h(18.).fill(self.line)
    }
    pub fn button(self, key: impl Into<String>, help: &str, i: &'static Icon) -> El {
        el().key(key.into())
            .role("button")
            .label(help.to_owned())
            .help(help.to_owned())
            .focusable(true)
            .focus_ring(2., 0., self.accent)
            .size(28., 28.)
            .center()
            .radius(7.)
            .continuous_corners()
            .hover(self.hover)
            .press(self.down)
            .child(icon(i, 16.).color(self.dim).a11y_hidden())
    }
    pub fn action(self, key: &str, name: &str, primary: bool) -> El {
        let fg = if primary { Color::WHITE } else { self.text };
        let bg = if primary { self.accent } else { self.field };
        el().key(key.to_owned())
            .role("button")
            .label(name.to_owned())
            .h(31.)
            .px(12.)
            .radius(8.)
            .continuous_corners()
            .focusable(true)
            .focus_ring(2., 0., self.accent)
            .center()
            .fill(bg)
            .hover(if primary {
                bg.brightness(1.08)
            } else {
                self.hover
            })
            .press(self.down)
            .child(label(name, 12., 550., fg).a11y_hidden())
    }
}
pub fn label(s: impl Into<String>, size: f32, weight: f32, c: Color) -> El {
    text(s.into()).font(TextStyle::new(size, weight)).color(c)
}
use crate::{icons, state::Studio};
use rune::{PopupItem, PopupMenu, ScrollSpec, Tx, col, row};

/// Use the same inset for the outside edge and both vertical edges.
/// Subtracting it from the row's corner keeps the two curves concentric.
#[derive(Clone, Copy)]
pub struct RoundedRow {
    height: f32,
    radius: f32,
}
impl RoundedRow {
    pub const fn new(height: f32, radius: f32) -> Self {
        Self { height, radius }
    }

    pub fn row(self) -> El {
        row()
            .h(self.height)
            .center_y()
            .radius(self.radius)
            .continuous_corners()
    }

    pub const fn inset(self, side: f32) -> f32 {
        (self.height - side) * 0.5
    }

    pub const fn inner_radius(self, side: f32) -> f32 {
        self.radius - self.inset(side)
    }

    pub fn square(self, child: El, side: f32) -> El {
        child
            .size(side, side)
            .radius(self.inner_radius(side))
            .continuous_corners()
    }
}

pub fn spacer() -> El {
    el().grow(1.)
}
pub fn scroll(key: impl Into<String>) -> El {
    col()
        .key(key.into())
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
}
pub fn section(key: impl Into<String>) -> El {
    col().key(key.into()).w_full().px(14.).py(12.).gap(8.)
}
pub fn heading(t: Theme, title: impl Into<String>) -> El {
    row()
        .w_full()
        .h(24.)
        .gap(6.)
        .center_y()
        .child(t.title(title).min_w(0.).shrink().truncate())
        .child(spacer())
}
pub fn segments(
    t: Theme,
    key: &str,
    items: &[&str],
    current: usize,
    choose: impl Fn(&mut Studio, usize, &mut Tx) + Copy + 'static,
) -> El {
    let mut bar = row()
        .key(key.to_string())
        .w_full()
        .h(30.)
        .padding(2.)
        .gap(2.)
        .radius(9.)
        .fill(t.field)
        .continuous_corners();
    for (j, &name) in items.iter().enumerate() {
        let selected = current == j;
        let mut btn = el()
            .key(format!("{key}-{j}"))
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .h(26.)
            .center()
            .radius(7.)
            .continuous_corners()
            .role("tab")
            .label(name.to_owned())
            .checked(selected)
            .focusable(true)
            .focus_ring(2., 0., t.accent)
            .on_press(move |s: &mut Studio, tx: &mut Tx| {
                choose(s, j, tx);
                tx.instant();
            });
        if selected {
            btn = btn
                .fill(if t.dark { rgb(0x505054) } else { Color::WHITE })
                .shadow(1., 2., Color::BLACK.alpha(0.09))
                .border(0.6, t.hover);
        } else {
            btn = btn.hover(t.hover);
        }
        bar = bar.child(
            btn.child(
                label(
                    name,
                    12.,
                    if selected { 590. } else { 490. },
                    if selected { t.text } else { t.dim },
                )
                .truncate(),
            ),
        );
    }
    bar
}
pub fn toggle(
    t: Theme,
    key: &str,
    name: &str,
    value: bool,
    change: impl Fn(&mut Studio) + 'static,
) -> El {
    let box_el = el().size(15., 15.).radius(4.).continuous_corners().center();
    let box_el = if value {
        box_el
            .fill(t.accent)
            .child(icon(&icons::CHECK, 12.).color(Color::WHITE))
    } else {
        box_el.border(1., t.faint.alpha(0.65))
    };
    row()
        .key(key.to_owned())
        .w_full()
        .h(24.)
        .center_y()
        .gap(8.)
        .radius(5.)
        .role("checkbox")
        .label(name.to_owned())
        .checked(value)
        .focusable(true)
        .focus_ring(2., 0., t.accent)
        .on_press(move |s: &mut Studio, tx: &mut Tx| {
            change(s);
            tx.instant();
        })
        .child(box_el)
        .child(label(name, 12., 460., t.text))
}
pub fn choice<T: Copy + PartialEq + 'static>(
    t: Theme,
    key: &'static str,
    value: T,
    choices: Vec<(T, String)>,
    update: impl Fn(&mut Studio, T) + Clone + 'static,
) -> El {
    let current = choices
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| "Choose".into());
    row()
        .key(key)
        .min_w(0.)
        .w(0.)
        .grow(1.)
        .h(29.)
        .center_y()
        .pl(9.)
        .pr(7.)
        .gap(4.)
        .radius(7.)
        .continuous_corners()
        .fill(t.field)
        .hover(t.hover)
        .role("button")
        .label(current.clone())
        .focusable(true)
        .focus_ring(2., 0., t.accent)
        .child(
            label(current, 12., 500., t.text)
                .shrink()
                .truncate()
                .min_w(0.),
        )
        .child(spacer())
        .child(icon(&icons::CHEVRONS, 15.).color(t.dim))
        .on_press(move |_: &mut Studio, tx: &mut Tx| {
            let mut menu = PopupMenu::new();
            for (index, (v, item)) in choices.iter().enumerate() {
                menu = menu.item(PopupItem::new(index.to_string(), item).checked(*v == value));
            }
            let values: Vec<_> = choices.iter().map(|(v, _)| *v).collect();
            let update = update.clone();
            tx.popup_menu(menu, key, move |s: &mut Studio, picked, _| {
                if let Some(v) = picked
                    .and_then(|p| p.parse::<usize>().ok())
                    .and_then(|i| values.get(i))
                {
                    update(s, *v);
                }
            });
        })
}

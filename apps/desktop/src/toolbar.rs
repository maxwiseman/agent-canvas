use crate::{
    icons as i,
    state::{Studio, Tool},
    theme::{Theme, label},
};
use canvas_core::Point;
use rune::{Color, El, Icon, Tx, el, icon, row};

impl Tool {
    pub fn info(self) -> (&'static str, &'static Icon) {
        match self {
            Self::Comment => ("Leave a comment  C", &i::COMMENT),
            Self::Select => ("Move  V", &i::POINTER),
            Self::Frame => ("Frame  F", &i::FRAME),
            Self::Section => ("Section  ⇧S", &i::SECTION),
            Self::Rectangle => ("Rectangle  R", &i::RECT),
            Self::Ellipse => ("Ellipse  O", &i::CIRCLE),
            Self::Line => ("Line  L", &i::LINE),
            Self::Arrow => ("Arrow  ⇧L", &i::ARROW),
            Self::Star => ("Star", &i::STAR),
            Self::Polygon => ("Polygon", &i::POLYGON),
            Self::Pen => ("Pen  P", &i::PEN),
            Self::Pencil => ("Pencil  ⇧P", &i::PENCIL),
            Self::Text => ("Text  T", &i::TEXT),
            Self::Hand => ("Hand  H", &i::HAND),
        }
    }
}
fn floating(t: Theme) -> El {
    row()
        .fill(t.panel)
        .border(1., t.line)
        .continuous_corners()
        .radius(14.)
        .center()
        .shadow(3., 13., Color::BLACK.alpha(0.13))
        .shadow(1., 2., Color::BLACK.alpha(0.06))
}
pub fn tools(s: &Studio, t: Theme, size: Point) -> El {
    const FRAME: &[Tool] = &[Tool::Frame, Tool::Section];
    const SHAPE: &[Tool] = &[
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Polygon,
        Tool::Star,
        Tool::Line,
        Tool::Arrow,
    ];
    const DRAW: &[Tool] = &[Tool::Pen, Tool::Pencil];
    let buttons = [
        (Tool::Select, &[][..]),
        (s.last_frame, FRAME),
        (s.last_shape, SHAPE),
        (s.last_draw, DRAW),
        (Tool::Text, &[]),
        (Tool::Hand, &[]),
        (Tool::Comment, &[]),
    ];
    const INSET: f32 = 6.;
    const CORNER: f32 = 16.;
    const MORE: f32 = 16.;
    const DIVIDER: f32 = 6.;
    const GAP: f32 = 1.;
    let side = if size.x < 445. { 33. } else { 36. };
    let menus = buttons
        .iter()
        .filter(|(_, options)| !options.is_empty())
        .count() as f32;
    let tools = (buttons.len() + 1) as f32; // The image picker is a separate action.
    let gaps = tools + menus; // One divider, one fewer gap than children.
    let width = tools * side + menus * MORE + DIVIDER + gaps * GAP + 2. * INSET;
    let height = side + 2. * INSET;
    let mut bar = floating(t)
        .key("tools")
        .role("toolbar")
        .label("Drawing tools")
        .size(width, height)
        .radius(CORNER)
        .gap(GAP)
        .absolute(((size.x - width) * 0.5).round(), size.y - height - 20.);
    for (tool, options) in buttons {
        let (title, glyph) = tool.info();
        let selected = if s.space {
            tool == Tool::Hand
        } else {
            s.tool == tool
        };
        if tool == Tool::Hand {
            bar = bar
                .child(el().size(DIVIDER, 22.).center().child(t.divider()))
                .child(
                    t.button("tool-image", "Place image   ⇧⌘K", &i::IMAGE)
                        .size(side, side)
                        .radius(CORNER - INSET)
                        .continuous_corners()
                        .on_press(Studio::place_images),
                );
        }
        bar = bar.child(
            el().key(format!("tool-{tool:?}"))
                .role("button")
                .label(title)
                .help(title)
                .focusable(true)
                .checked(selected)
                .size(side, side)
                .center()
                .radius(CORNER - INSET)
                .continuous_corners()
                .fill(if selected {
                    t.accent
                } else {
                    Color::TRANSPARENT
                })
                .hover(t.hover)
                .press(t.down)
                .on_press(move |s: &mut Studio, tx: &mut Tx| {
                    s.choose(tool);
                    tx.instant();
                })
                .child(icon(glyph, 20.).color(if selected { Color::WHITE } else { t.text })),
        );
        if !options.is_empty() {
            let key = format!("more-{tool:?}");
            bar = bar.child(
                el().key(key.clone())
                    .role("button")
                    .label("More tools")
                    .size(MORE, side)
                    .center()
                    .radius(6.)
                    .hover(t.hover)
                    .focusable(true)
                    .child(icon(&i::DOWN, 12.).color(t.dim))
                    .on_press(move |_: &mut Studio, tx: &mut Tx| {
                        let mut menu = rune::PopupMenu::new();
                        for (j, choice) in options.iter().enumerate() {
                            menu = menu.item(
                                rune::PopupItem::new(j.to_string(), choice.info().0)
                                    .checked(*choice == tool),
                            );
                        }
                        tx.popup_menu(menu, key.clone(), move |s: &mut Studio, p, _| {
                            if let Some(choice) = p
                                .and_then(|v| v.parse::<usize>().ok())
                                .and_then(|j| options.get(j))
                            {
                                s.choose(*choice);
                            }
                        });
                    }),
            );
        }
    }
    bar
}
pub fn zoom(_s: &Studio, t: Theme, size: Point, zoom: f32) -> El {
    let y = if size.x < 630. { 15. } else { size.y - 60. };
    floating(t)
        .key("zoom")
        .size(114., 32.)
        .radius(10.)
        .absolute(size.x - 130., y)
        .child(
            t.button("zoom-out", "Zoom out", &i::MINUS)
                .on_press(|s: &mut Studio| s.zoom(0.8, None)),
        )
        .child(
            el().key("fit")
                .role("button")
                .label("Zoom to fit")
                .help("Zoom to fit")
                .size(53., 26.)
                .center()
                .radius(6.)
                .hover(t.hover)
                .on_press(|s: &mut Studio| s.fit(false))
                .child(label(format!("{:.0}%", zoom * 100.), 12., 550., t.text)),
        )
        .child(
            t.button("zoom-in", "Zoom in", &i::PLUS)
                .on_press(|s: &mut Studio| s.zoom(1.25, None)),
        )
}

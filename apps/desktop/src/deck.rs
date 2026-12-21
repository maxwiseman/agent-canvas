use crate::{
    fields::{Field, field},
    icons as i,
    paint::Painter,
    state::Studio,
    theme::*,
};
use canvas_core::{Id, Layer, Point, Product, SurfaceEdit as Edit, Transition};
use rune::{Color, El, Tx, col, el, row};

impl Studio {
    fn surface_change(&mut self, root: Id, edit: Edit) {
        self.edit("Edit product", |scene| {
            let id = scene.doc.edit_surface(root, edit)?;
            scene.select(id, false);
            Ok(())
        });
        self.fit(true);
    }
    pub fn step_slide(&mut self, dir: isize) {
        if let Some((root, current)) = self.presenting {
            let ids: Vec<_> = self
                .doc()
                .get(root)
                .into_iter()
                .flat_map(Layer::playback)
                .map(|f| f.id)
                .collect();
            self.presenting = ids
                .iter()
                .position(|&v| v == current)
                .map(|at| (root, ids[at.saturating_add_signed(dir).min(ids.len() - 1)]));
        }
    }
}
fn preview(s: &Studio, f: &Layer, w: f32, h: f32) -> El {
    let zoom = (w / f.bounds.w.max(1.)).min(h / f.bounds.h.max(1.));
    let p = Painter {
        doc: s.doc(),
        images: &s.images,
        zoom,
        editing: None,
        artboard_shadows: false,
        flat: s.flat,
        folds: s.folds,
    };
    el().w(w).h(h).clip_rounded(0.).child(p.layer(
        f,
        Point::new(w, h) * 0.5 - f.bounds.center() * zoom,
        true,
    ))
}
/// Slides are often as white as the panel, so each thumbnail has an outline.
fn thumbnail(s: &Studio, t: Theme, f: &Layer) -> El {
    let zoom = (64. / f.bounds.w.max(1.)).min(36. / f.bounds.h.max(1.));
    let (w, h) = (f.bounds.w * zoom, f.bounds.h * zoom);
    el().size(64., 36.).center().child(
        el().size(w + 2., h + 2.)
            .center()
            .border(1., t.edge)
            .radius(2.)
            .child(preview(s, f, w, h)),
    )
}
pub fn presentation(s: &Studio, t: Theme, size: Point) -> Option<El> {
    let (root, current) = s.presenting?;
    let parent = s.doc().get(root)?;
    let mut slides = parent.playback();
    let count = parent.playback().count();
    let at = slides.position(|n| n.id == current)?;
    let f = parent.get(current)?;
    let mut slide = preview(s, f, size.x, (size.y - 44.).max(1.)).key(format!("slide-{current}"));
    if t.motion && f.surface.transition != Transition::Cut {
        let effect = if f.surface.transition == Transition::Push {
            rune::Transition::slide()
        } else {
            rune::Transition::opacity()
        };
        let curve = rune::Curve::tween(0.24, rune::Easing::EASE_OUT);
        slide = slide
            .transition(effect)
            .transition_motion(curve, curve)
            .enter_in_instant();
    }
    // The stage is black, so its controls stay dark in both appearances.
    let t = Theme::new(true);
    Some(
        col()
            .w_full()
            .h_full()
            .fill(Color::BLACK)
            .child(slide)
            .child(
                row()
                    .w_full()
                    .h(44.)
                    .center()
                    .gap(10.)
                    .fill(t.panel)
                    .child(
                        available(t.button("prev", "Previous", &i::LEFT), at > 0)
                            .on_press(|s: &mut Studio| s.step_slide(-1)),
                    )
                    .child(t.caption(format!("{} / {}", at + 1, count)))
                    .child(
                        available(t.button("next", "Next", &i::RIGHT), at + 1 < count)
                            .on_press(|s: &mut Studio| s.step_slide(1)),
                    )
                    .child(
                        t.button("exit", "End presentation", &i::CLOSE)
                            .on_press(|s: &mut Studio| s.presenting = None),
                    ),
            ),
    )
}
pub fn controls(s: &Studio, t: Theme, parent: &Layer, frame: Option<&Layer>) -> El {
    let root = parent.id;
    let product = parent.collection.unwrap();
    let selected = frame.map(|n| n.id);
    let frames: Vec<_> = parent.surfaces().collect();
    let mut pane = section("surfaces").child(
        heading(t, format!("{}s · {}", product.unit(), frames.len()))
            .child(
                t.button("overview", "Show all", &i::CANVAS)
                    .on_press(move |s: &mut Studio| {
                        s.select(root, false);
                        s.fit(true)
                    }),
            )
            .child(
                t.button("arrange", "Arrange in reading order", &i::LAYOUT)
                    .on_press(move |s: &mut Studio| s.surface_change(root, Edit::Arrange)),
            )
            .child(t.button("new-surface", "Add blank", &i::PLUS).on_press(
                move |s: &mut Studio| {
                    s.surface_change(
                        root,
                        Edit::Add {
                            after: selected,
                            template: None,
                        },
                    )
                },
            )),
    );
    let at = frames
        .iter()
        .position(|f| Some(f.id) == selected)
        .unwrap_or(0);
    if frames.len() > 5 {
        let choices = frames
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, format!("{} · {}", i + 1, f.name)))
            .collect();
        pane = pane.child(row().w_full().child(choice(
            t,
            "jump-surface",
            frames[at].id,
            choices,
            move |s, id| {
                s.select(id, false);
                s.fit(true)
            },
        )));
    }
    let start = at.saturating_sub(2).min(frames.len().saturating_sub(5));
    for (index, f) in frames.iter().enumerate().skip(start).take(5) {
        let id = f.id;
        if !f.surface.section.is_empty() {
            pane = pane.child(t.caption(f.surface.section.clone()).truncate())
        }
        let mut item = row()
            .key(format!("surface-{id}"))
            .w_full()
            .h(46.)
            .pl(4.)
            .pr(8.)
            .center_y()
            .gap(8.)
            .radius(9.)
            .continuous_corners()
            .role("button")
            .label(f.name.clone())
            .focusable(true)
            .focus_ring(2., 0., t.accent)
            .fill(if Some(id) == selected {
                t.highlight
            } else {
                t.panel
            })
            .hover(if Some(id) == selected {
                t.highlight
            } else {
                t.field
            })
            .on_press(move |s: &mut Studio| {
                s.select(id, false);
                s.fit(true)
            })
            .child(
                row()
                    .w(18.)
                    .child(spacer())
                    .child(t.caption(format!("{}", index + 1))),
            )
            .child(thumbnail(s, t, f))
            .child(
                label(f.name.clone(), 12., 530., t.text)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .child(spacer());
        if f.surface.skipped || f.hidden {
            item = item.child(label("Skipped", 11., 460., t.faint))
        }
        pane = pane.child(item);
    }
    if let Some(f) = frame {
        let id = f.id;
        // Every action keeps its place, so repeated clicks never hit a neighbor.
        let tool = |key: &str, help: &str, i, on: bool| {
            available(t.button(key, help, i).w(0.).grow(1.), on)
        };
        let mut earlier = tool("earlier", "Move earlier", &i::EARLIER, at > 0);
        if at > 0 {
            earlier = earlier.on_press(move |s: &mut Studio| {
                s.surface_change(root, Edit::Move { id, index: at - 1 })
            });
        }
        let mut later = tool("later", "Move later", &i::LATER, at + 1 < frames.len());
        if at + 1 < frames.len() {
            later = later.on_press(move |s: &mut Studio| {
                s.surface_change(root, Edit::Move { id, index: at + 1 })
            });
        }
        let mut remove = tool("remove-surface", "Remove", &i::TRASH, frames.len() > 1);
        if frames.len() > 1 {
            remove =
                remove.on_press(move |s: &mut Studio| s.surface_change(root, Edit::Remove { id }));
        }
        let actions = row()
            .center_y()
            .w_full()
            .fill(t.field)
            .radius(7.)
            .continuous_corners()
            .child(earlier)
            .child(later)
            .child(
                tool("copy-surface", "Duplicate", &i::COPY, true)
                    .on_press(move |s: &mut Studio| s.surface_change(root, Edit::Duplicate { id })),
            )
            .child(tool("template", "Reuse layout", &i::LAYOUT, true).on_press(
                move |s: &mut Studio| {
                    s.surface_change(
                        root,
                        Edit::Add {
                            after: Some(id),
                            template: Some(id),
                        },
                    )
                },
            ))
            .child(remove);
        let skipped = f.surface.skipped;
        pane = pane.child(actions).child(toggle(
            t,
            "skip",
            "Skip in presentation and PDF",
            skipped,
            move |s| {
                s.surface_change(
                    root,
                    Edit::Update {
                        id,
                        skipped: Some(!skipped),
                        name: None,
                        section: None,
                        notes: None,
                        transition: None,
                    },
                )
            },
        ));
        if product == Product::Deck {
            pane = pane
                .child(t.caption("Section"))
                .child(
                    field(s, t, "Section", Field::Section(id))
                        .w_full()
                        .fill(t.field)
                        .px(8.)
                        .radius(7.),
                )
                .child(t.caption("Speaker notes"))
                .child(
                    field(s, t, "Speaker notes", Field::Notes(id))
                        .w_full()
                        .fill(t.field)
                        .h(56.)
                        .px(8.)
                        .py(6.)
                        .radius(7.),
                )
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.)
                        .child(t.caption("Transition"))
                        .child(choice(
                            t,
                            "transition",
                            f.surface.transition,
                            vec![
                                (Transition::Cut, "Cut".into()),
                                (Transition::Fade, "Fade".into()),
                                (Transition::Push, "Push".into()),
                            ],
                            move |s, v| {
                                s.surface_change(
                                    root,
                                    Edit::Update {
                                        id,
                                        skipped: None,
                                        name: None,
                                        section: None,
                                        notes: None,
                                        transition: Some(v),
                                    },
                                )
                            },
                        )),
                );
        }
    }
    if let Some(first) = parent.playback().next() {
        let start = first.id;
        pane = pane.child(
            row()
                .w_full()
                .gap(6.)
                .child(
                    t.action("present", "Present", true)
                        .w(0.)
                        .grow(1.)
                        .on_press(move |s: &mut Studio, tx: &mut Tx| {
                            tx.blur();
                            s.presenting = Some((root, start))
                        }),
                )
                .child(
                    t.action("print", "Export PDF", false)
                        .w(0.)
                        .grow(1.)
                        .on_press(move |s: &mut Studio, tx: &mut Tx| {
                            s.select(root, false);
                            s.export_format = crate::files::Format::Pdf;
                            s.export(tx)
                        }),
                ),
        );
    }
    pane
}

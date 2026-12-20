use crate::{
    state::Studio,
    theme::{Theme, label},
};
use canvas_core::{Edit, Id, Ink, Kind, Layer, parse_rgb};
use rune::{Color, El, Phase, TextEdit, TextStyle, Tx, el, row, text_input};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    X,
    Y,
    Width,
    Height,
    Angle,
    Radius,
    Opacity,
    Size,
    Tracking,
    Leading,
    Stroke,
    Gap,
    Padding,
    Columns,
    Sides,
    Inner,
    GradientAngle,
    ShadowX,
    ShadowY,
    Blur,
    ShadowOpacity,
}
impl Property {
    pub fn value(self, n: &Layer) -> f32 {
        match self {
            Self::X => n.bounds.x,
            Self::Y => n.bounds.y,
            Self::Width => n.bounds.w,
            Self::Height => n.bounds.h,
            Self::Angle => n.rotation,
            Self::Radius => n.radius,
            Self::Opacity => n.opacity * 100.,
            Self::Stroke => n.stroke.map_or(0., |s| s.width),
            Self::GradientAngle => n.gradient.map_or(0., |g| g.angle),
            Self::Gap => n.layout.map_or(0., |l| l.gap),
            Self::Padding => n.layout.map_or(0., |l| l.padding),
            Self::Columns => n.layout.map_or(1., |l| l.columns as f32),
            Self::Sides => {
                if let Kind::Polygon { sides, .. } = n.kind {
                    sides as f32
                } else {
                    0.
                }
            }
            Self::Inner => {
                if let Kind::Polygon { inner: Some(i), .. } = n.kind {
                    i * 100.
                } else {
                    0.
                }
            }
            Self::Size | Self::Tracking | Self::Leading => {
                if let Kind::Text(t) = &n.kind {
                    match self {
                        Self::Size => t.size,
                        Self::Tracking => t.tracking,
                        _ => t.line_height * 100.,
                    }
                } else {
                    0.
                }
            }
            Self::ShadowX => n.shadow.map_or(0., |s| s.offset.x),
            Self::ShadowY => n.shadow.map_or(0., |s| s.offset.y),
            Self::Blur => n.shadow.map_or(0., |s| s.blur),
            Self::ShadowOpacity => n.shadow.map_or(0., |s| s.opacity * 100.),
        }
    }
    pub fn set(self, n: &mut Layer, v: f32, locked: bool) {
        let mut b = n.bounds;
        match self {
            Self::X => n.bounds.x = v,
            Self::Y => n.bounds.y = v,
            Self::Width | Self::Height => {
                let new = v.clamp(1., 100000.);
                if self == Self::Width {
                    if locked {
                        b.h *= new / b.w;
                    }
                    b.w = new;
                } else {
                    if locked {
                        b.w *= new / b.h;
                    }
                    b.h = new;
                }
                n.resize(b, false);
            }
            Self::Angle => n.rotation = v % 360.,
            Self::Radius => n.radius = v.max(0.),
            Self::Opacity => n.opacity = v.clamp(0., 100.) / 100.,
            Self::Stroke => {
                if let Some(s) = &mut n.stroke {
                    s.width = v.clamp(0.01, 10000.);
                }
            }
            Self::GradientAngle => {
                if let Some(g) = &mut n.gradient {
                    g.angle = v % 360.;
                }
            }
            Self::Padding | Self::Gap | Self::Columns => {
                if let Some(l) = &mut n.layout {
                    match self {
                        Self::Padding => l.padding = v.clamp(0., 10000.),
                        Self::Gap => l.gap = v.clamp(0., 10000.),
                        _ => l.columns = v.round().clamp(1., 64.) as u8,
                    }
                }
            }
            Self::Sides => {
                if let Kind::Polygon { sides, .. } = &mut n.kind {
                    *sides = v.round().clamp(3., 100.) as u8;
                }
            }
            Self::Inner => {
                if let Kind::Polygon { inner, .. } = &mut n.kind {
                    *inner = Some(v.clamp(1., 100.) / 100.);
                }
            }
            Self::Size | Self::Tracking | Self::Leading => {
                if let Kind::Text(t) = &mut n.kind {
                    match self {
                        Self::Size => {
                            let height = t.size * t.line_height;
                            t.size = v.clamp(1., 4096.);
                            if b.h <= height * 1.5 {
                                n.bounds.h = n.bounds.h.max(t.size * t.line_height);
                            }
                        }
                        Self::Tracking => t.tracking = v.clamp(-t.size * 0.5, 4096.),
                        _ => t.line_height = v.clamp(50., 600.) / 100.,
                    }
                }
            }
            _ => {
                if let Some(s) = &mut n.shadow {
                    match self {
                        Self::ShadowX => s.offset.x = v,
                        Self::ShadowY => s.offset.y = v,
                        Self::Blur => s.blur = v.clamp(0., 1000.),
                        _ => s.opacity = v.clamp(0., 100.) / 100.,
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Fill,
    Stroke,
    Gradient,
    Shadow,
    Swatch(Id),
    New,
}
impl ColorTarget {
    pub fn current(self, s: &Studio) -> Option<Ink> {
        match self {
            Self::Swatch(id) => s
                .doc()
                .swatches
                .iter()
                .find(|sw| sw.id == id)
                .map(|sw| Ink::Rgb(sw.rgb)),
            Self::New => Some(Ink::Rgb(s.new_color)),
            Self::Fill => s.scene().primary()?.fill,
            Self::Stroke => s.scene().primary()?.stroke.map(|st| st.ink),
            Self::Gradient => s.scene().primary()?.gradient.map(|g| g.end),
            Self::Shadow => s.scene().primary()?.shadow.map(|e| e.ink),
        }
    }
    pub fn color(self, s: &Studio) -> u32 {
        self.current(s).map_or(s.new_color, |ink| s.doc().rgb(ink))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Document,
    Name(Id),
    Text(Id),
    Number(Id, Property),
    Color(ColorTarget),
    SwatchName(Id),
    Override(Id, Id),
    DesignGuide,
    AgentName(Id),
}

pub struct Editing {
    pub field: Field,
    pub buffer: TextEdit,
}

pub fn number(n: f32) -> String {
    let s = format!("{n:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Studio {
    pub fn set_color(&mut self, target: ColorTarget, ink: Ink) {
        let rgb = self.doc().rgb(ink);
        match target {
            ColorTarget::New => self.new_color = rgb,
            ColorTarget::Swatch(id) => {
                self.edit("Edit brand color", |s| s.apply(Edit::SetSwatch { id, rgb }))
            }
            _ => self.change("Change color", |n| match target {
                ColorTarget::Fill if n.kind.can_fill() => n.fill = Some(ink),
                ColorTarget::Stroke => {
                    if let Some(e) = &mut n.stroke {
                        e.ink = ink;
                    }
                }
                ColorTarget::Gradient => {
                    if let Some(e) = &mut n.gradient {
                        e.end = ink;
                    }
                }
                ColorTarget::Shadow => {
                    if let Some(e) = &mut n.shadow {
                        e.ink = ink;
                    }
                }
                _ => {}
            }),
        }
    }
    pub fn field_value(&self, f: Field) -> Option<String> {
        let d = self.doc();
        Some(match f {
            Field::Document => d.name.clone(),
            Field::AgentName(id) => d.agent(id)?.name.clone(),
            Field::DesignGuide => d.design_md.clone(),
            Field::Name(id) => d.get(id)?.name.clone(),
            Field::SwatchName(id) => d.swatches.iter().find(|sw| sw.id == id)?.name.clone(),
            Field::Text(id) => {
                if let Kind::Text(t) = &d.get(id)?.kind {
                    t.text.clone()
                } else {
                    return None;
                }
            }
            Field::Override(id, key) => {
                if let Kind::Instance { overrides, .. } = &d.get(id)?.kind {
                    overrides
                        .get(&key)
                        .cloned()
                        .or_else(|| self.field_value(Field::Text(key)))?
                } else {
                    return None;
                }
            }
            Field::Color(target) => format!("{:06X}", target.color(self)),
            Field::Number(id, p) => number(p.value(d.get(id)?)),
        })
    }
    pub fn start_field(&mut self, field: Field, tx: &mut Tx) {
        self.finish_field(true);
        let Some(value) = self.field_value(field) else {
            return;
        };
        let mut buffer = TextEdit::new(value);
        if field != Field::DesignGuide {
            buffer.set_selection(0, buffer.text.len());
        }
        self.field = Some(Editing { field, buffer });
        tx.focus_when_shown("active-input", false);
        tx.instant();
    }
    pub fn editing(&self, field: Field) -> bool {
        self.field.as_ref().is_some_and(|e| e.field == field)
    }
    pub fn finish_field(&mut self, commit: bool) {
        let Some(Editing { field, buffer }) = self.field.take() else {
            return;
        };
        if !commit || self.field_value(field).as_ref() == Some(&buffer.text) {
            return;
        }
        let value = buffer.text.trim().to_owned();
        let lock = self.constrain;
        match field {
            Field::AgentName(id) if !value.is_empty() => self.edit("Rename agent", |s| {
                s.doc.agent_mut(id)?.name = value;
                Ok(())
            }),
            Field::Document if !value.is_empty() => self.edit("Rename document", |s| {
                s.doc.name = value;
                Ok(())
            }),
            Field::Name(id) if !value.is_empty() => {
                self.edit("Rename", |s| s.apply(Edit::Rename { id, name: value }))
            }
            Field::SwatchName(id) if !value.is_empty() => self.edit("Rename swatch", |s| {
                s.doc
                    .swatches
                    .iter_mut()
                    .find(|sw| sw.id == id)
                    .ok_or("Missing swatch.")?
                    .name = value;
                Ok(())
            }),
            Field::DesignGuide => self.edit("Edit design guide", |s| {
                s.apply(Edit::SetDesignGuide {
                    markdown: buffer.text.clone(),
                })
            }),
            Field::Text(id) => self.edit("Edit text", |s| {
                let n = s.doc.get_mut(id).ok_or("Unknown text.")?;
                if let Kind::Text(t) = &mut n.kind {
                    if n.name == "Text"
                        || n.name == t.text.replace('\n', " ")
                        || n.name.starts_with("Text ")
                    {
                        let name = buffer.text.trim().replace('\n', " ");
                        if !name.is_empty() {
                            n.name = name.chars().take(56).collect();
                        }
                    }
                    t.text = buffer.text.clone();
                    n.bounds.h = n
                        .bounds
                        .h
                        .max(t.size * t.line_height * t.text.lines().count() as f32);
                }
                Ok(())
            }),
            Field::Override(id, key) => self.edit("Override text", |s| {
                let n = s.doc.get_mut(id).ok_or("Missing instance.")?;
                if let Kind::Instance { overrides, .. } = &mut n.kind {
                    overrides.insert(key, buffer.text.clone());
                }
                Ok(())
            }),
            Field::Number(id, p) => {
                if let Ok(v) = value.trim_end_matches(['%', '°']).parse::<f32>()
                    && v.is_finite()
                {
                    self.edit("Set property", |s| {
                        let n = s.doc.get_mut(id).ok_or("Layer no longer exists.")?;
                        p.set(n, v, lock);
                        Ok(())
                    });
                } else if !value.is_empty() {
                    self.error = Some("Enter a valid number.".into());
                }
            }
            Field::Color(target) => {
                if let Some(c) = parse_rgb(&value) {
                    self.set_color(target, Ink::Rgb(c));
                } else {
                    self.error = Some("Enter a three or six digit hex color.".into());
                }
            }
            _ => {}
        }
    }
}

pub fn input(s: &Studio, style: TextStyle, fg: Color) -> El {
    let editing = s.field.as_ref().unwrap();
    let field = editing.field;
    let mut input = text_input(&editing.buffer, style)
        .key("active-input")
        .label(match field {
            Field::Text(_) => "Text",
            Field::Number(_, _) => "Value",
            Field::Color(_) => "Hex color",
            Field::DesignGuide => "Design guide",
            _ => "Name",
        })
        .color(fg)
        .on_edit_opt(move |s: &mut Studio| {
            s.field
                .as_mut()
                .filter(|e| e.field == field)
                .map(|e| &mut e.buffer)
        })
        .on_submit(|s: &mut Studio, tx| {
            s.show_guide = false;
            s.finish_field(true);
            tx.blur();
            tx.instant();
        })
        .on_focus_change(move |s: &mut Studio, on, tx: &mut Tx| {
            if !on && field != Field::DesignGuide && s.editing(field) {
                s.finish_field(true);
                tx.instant();
            }
        });
    if matches!(field, Field::Text(_) | Field::DesignGuide) {
        input = input.return_inserts_newline(true);
    } else {
        input = input.single_line().align_y(rune::Align::Center);
    }
    input
}

pub fn field(s: &Studio, t: Theme, key: &str, f: Field) -> El {
    if s.editing(f) {
        input(s, TextStyle::new(12., 500.), t.text)
            .min_w(0.)
            .grow(1.)
            .h(24.)
            .px(3.)
    } else {
        el().key(key.to_owned())
            .min_w(0.)
            .grow(1.)
            .h(26.)
            .center_y()
            .role("button")
            .label(format!("Edit {key}"))
            .focusable(true)
            .cursor(rune::Cursor::Text)
            .on_press(move |s: &mut Studio, tx: &mut Tx| s.start_field(f, tx))
            .child(
                label(s.field_value(f).unwrap_or_default(), 12., 500., t.text)
                    .min_w(0.)
                    .truncate(),
            )
    }
}

pub fn numeric(s: &Studio, t: Theme, n: &Layer, p: Property, prefix: &str) -> El {
    let id = n.id;
    let key = format!("prop-{p:?}");
    let f = Field::Number(id, p);
    let value = p.value(n);
    let mut row = row()
        .key(format!("box-{p:?}"))
        .min_w(0.)
        .grow(1.)
        .w(0.)
        .h(29.)
        .px(7.)
        .gap(6.)
        .center_y()
        .fill(t.field)
        .radius(7.)
        .continuous_corners();
    if s.editing(f) {
        row = row.border(1.4, t.accent);
    }
    row.child(
        el().key(format!("drag-{p:?}"))
            .h_full()
            .center()
            .help("Drag to adjust")
            .cursor(rune::Cursor::ResizeEw)
            .on_drag(move |s: &mut Studio, d, tx| {
                match d.phase {
                    Phase::Down => {
                        s.finish_field(true);
                        s.freeze();
                        s.editor.begin("Adjust property");
                        d.data = value;
                    }
                    Phase::Move | Phase::Up => {
                        if d.cancelled() {
                            s.editor.cancel();
                            return;
                        }
                        s.editor.reset_preview();
                        let step = if tx.mods().shift {
                            10.
                        } else if tx.mods().alt {
                            0.1
                        } else {
                            1.
                        };
                        if let Some(n) = s.editor.scene.doc.get_mut(id) {
                            p.set(n, d.data + (d.dx * step).round(), s.constrain);
                        }
                        if d.phase == Phase::Up {
                            if let Err(e) = s.editor.commit() {
                                s.error = Some(e);
                            }
                            s.cloud_changed();
                        }
                    }
                }
                tx.instant();
            })
            .child(label(prefix, 11.5, 500., t.faint)),
    )
    .child(field(s, t, &key, f))
}

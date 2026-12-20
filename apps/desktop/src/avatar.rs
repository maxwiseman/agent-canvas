//! The shader samples a Live cursor. Animation never writes to Studio, the
//! document journal or the WebSocket activity timer.
use crate::{state::Studio, theme::Theme};
use canvas_core::{Agent, Point};
use rune::{El, ElementShader, Live, el};

const SHADER: &str = concat!(
    include_str!(concat!(env!("OUT_DIR"), "/portrait.wgsl")),
    r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let pose = vec4<f32>(u_rune.time, u_rune.pixel_size.x, u_rune.params[2].xy);
    return rune_from_srgb(portrait(in.uv, u_rune.params[0], pose, u_rune.params[1]));
}
"#
);

pub struct Gaze {
    target: Live<[f32; 2]>,
    anchor: Point,
}
impl Default for Gaze {
    fn default() -> Self {
        Self {
            target: Live::new([0., 0.]),
            anchor: Point::ZERO,
        }
    }
}
impl Gaze {
    pub fn event(&self, event: &rune::WindowEvent) {
        use rune::WindowEvent::*;
        match event {
            PointerMoved { x, y, .. } => {
                let delta = Point::new(*x, *y) - self.anchor;
                let scale = 1. / (delta.x * delta.x + delta.y * delta.y + 115. * 115.).sqrt();
                self.target.set([delta.x * scale, delta.y * scale]);
            }
            PointerLeft { .. } | Focused(false) | Occluded(true) => {
                self.target.set([0., 0.]);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    #[default]
    Idle,
    Inspect,
    Design,
    Check,
    Reply,
    Paused,
}
impl Mood {
    pub fn caption(tool: Option<&str>, phase: Option<&str>) -> &'static str {
        match tool.and_then(|s| s.rsplit('.').next()) {
            Some("inspect_canvas") => "Inspecting layers…",
            Some("preview_artwork") => "Reviewing artwork…",
            Some("inspect_vector") => "Reading path points…",
            Some("edit_vector") => "Editing vector points…",
            Some("check_design") => "Checking brand rules…",
            Some("edit_layers") => "Editing layers…",
            Some("add_rule") => "Adding a brand rule…",
            Some("switch_logo") => "Switching logo variants…",
            Some("change_avatar") => "Changing appearance…",
            Some("write_guide") => "Updating the design guide…",
            Some("ignore_here" | "restore_check") => "Updating rule exceptions…",
            _ => match phase {
                Some("trial") => "Testing a fresh design…",
                Some("trainer") => "Reviewing the brand guide…",
                _ => "Designing…",
            },
        }
    }
    pub fn during(tool: Option<&str>, phase: Option<&str>) -> Self {
        match tool.map(|name| name.rsplit('.').next().unwrap_or(name)) {
            Some("inspect_canvas" | "preview_artwork" | "inspect_vector") => Self::Inspect,
            Some("check_design" | "train_style" | "ignore_here" | "restore_check" | "add_rule") => {
                Self::Check
            }
            Some(
                "edit_layers" | "edit_vector" | "change_avatar" | "switch_logo" | "write_guide",
            ) => Self::Design,
            _ => match phase {
                Some("trainer") => Self::Inspect,
                Some("trial") => Self::Check,
                _ => Self::Design,
            },
        }
    }
    fn weights(self) -> [f32; 4] {
        match self {
            Self::Idle => [0.; 4],
            Self::Inspect => [1., 0., 0., 0.],
            Self::Design => [0., 1., 0., 0.],
            Self::Check => [0., 0., 1., 0.],
            Self::Reply => [0., 0., 0., 1.],
            Self::Paused => [0., 0., 0., -1.],
        }
    }
}

fn render(seed: u32, size: f32, state: Mood, moving: bool, cursor: Option<&Gaze>) -> El {
    let palette = [
        0x33DAB1, 0xFFAB48, 0x9789FF, 0xFF6F99, 0x50B7FF, 0xC4DA39, 0xDD7AF8, 0xFF7753,
    ];
    let rgb: u32 = palette[seed as usize % palette.len()];
    let tint = [
        (rgb >> 16) as f32 / 255.,
        ((rgb >> 8) & 255) as f32 / 255.,
        (rgb & 255) as f32 / 255.,
        (seed % 997) as f32 * 0.94,
    ];
    let mut shader = ElementShader::new(SHADER)
        .uniform_vec4(tint)
        .uniform_vec4(state.weights())
        .clock(moving);
    shader = if let Some(eyes) = cursor.filter(|_| moving) {
        shader.live_vec2(&eyes.target)
    } else {
        shader.uniform_vec2([0., 0.])
    };
    el().size(size, size).shader(shader).a11y_hidden()
}

pub fn still(seed: u32, size: f32) -> El {
    render(seed, size, Mood::Idle, false, None)
}

pub fn agent(s: &Studio, t: Theme, profile: &Agent, size: f32, main: bool) -> El {
    let mood = s.cloud.mood(profile);
    let foreground = s.active == Some(profile.id) || s.pinned == Some(profile.id);
    let moving = t.motion && (foreground || !matches!(mood, Mood::Idle | Mood::Paused));
    let view = render(
        profile.avatar,
        size,
        mood,
        moving,
        foreground.then_some(&s.gaze),
    );
    if main {
        view.on_layout(|s: &mut Studio, [x, y, w, h]| {
            s.gaze.anchor = Point::new(x + w * 0.5, y + h * 0.5)
        })
    } else {
        view
    }
}

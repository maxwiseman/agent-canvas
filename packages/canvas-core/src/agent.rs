//! Local project history used by both the designer and trainer. An agent runner
//! supplies new designs separately. Draft text and tab visibility stay client-side.
use crate::{Document, Id, Layer, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub id: Id,
    pub name: String,
    pub avatar: u32,
    pub trainer: bool,
    #[serde(default)]
    pub model: AgentModel,
    #[serde(default)]
    pub notes: Vec<Note>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<Pause>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<ToolActivity>,
    pub feedback: bool,
    pub text: String,
    pub context: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    pub layer: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<Comment>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pause {
    pub reason: PauseReason,
    pub key: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    Budget,
    Steps,
    Tokens,
    Length,
}

/// Public activity contains only tool names and short, allowlisted summaries.
/// Inputs, model messages and raw tool outputs belong to private checkpoints.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ToolActivity {
    pub tool: String,
    pub title: String,
    pub status: ToolStatus,
    pub detail: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    Complete,
    Failed,
}

pub const LEGACY_PAUSE: &str = "I kept the edits so far. I reached the run limit before finishing.";
impl Note {
    pub fn can_continue(&self) -> bool {
        self.pause.is_some()
            || self.answer.as_deref() == Some(LEGACY_PAUSE)
            || self
                .pin
                .as_ref()
                .and_then(|p| p.replies.last())
                .is_some_and(|r| r.from_agent && r.text == LEGACY_PAUSE)
    }
    pub fn pause_caption(&self) -> Option<&'static str> {
        Some(match self.pause.as_ref()?.reason {
            PauseReason::Budget => "Paused near the $1 estimate. Your changes are saved.",
            PauseReason::Steps => "Paused after a long sequence of tools. Your changes are saved.",
            PauseReason::Tokens => "Paused at the context limit. Your changes are saved.",
            PauseReason::Length => {
                "The model ran out of room for its response. Your changes are saved."
            }
        })
    }
}

impl Document {
    pub fn agent(&self, id: Id) -> Option<&Agent> {
        self.agents.iter().find(|b| b.id == id)
    }
    pub fn agent_mut(&mut self, id: Id) -> Result<&mut Agent, String> {
        self.agents
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or_else(|| "Missing agent.".to_string())
    }
    pub fn add_agent(&mut self, name: String, trainer: bool, avatar: u32) -> Id {
        let id = self.reserve_id();
        self.agents.push(Agent {
            id,
            name,
            trainer,
            avatar,
            model: AgentModel::default(),
            notes: vec![],
        });
        id
    }
}
/// Store a point in the layer's unrotated local coordinates, independent of
/// camera, device scale, and garment preview deformation. Keep the last page
/// position so deleting the layer does not delete its feedback.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub page: Id,
    pub layer: Option<Id>,
    pub uv: Point,
    pub point: Point,
}

impl Anchor {
    pub fn at(page: &Layer, point: Point, tolerance: f32) -> Self {
        fn target(layer: &Layer, p: Point, t: f32) -> Option<Id> {
            for n in layer
                .children
                .iter()
                .rev()
                .filter(|n| !n.hidden && n.opacity > 0.)
            {
                let inside = n.contains(p, t);
                if n.kind.container()
                    && (!n.clip || inside)
                    && let Some(id) = target(n, p - n.bounds.origin(), t)
                {
                    return Some(id);
                }
                if inside {
                    return Some(n.id);
                }
            }
            None
        }
        let layer = target(page, point, tolerance);
        let uv = if let Some(id) = layer {
            let bounds = page.world(id).unwrap();
            point
                .at(bounds.center(), -page.get(id).unwrap().rotation)
                .normalized_in(bounds)
        } else {
            Point::ZERO
        };
        Self {
            page: page.id,
            layer,
            uv,
            point,
        }
    }
    pub fn position(self, page: &Layer) -> Option<Point> {
        if page.id != self.page {
            return None;
        }
        if let Some(id) = self.layer
            && let Some(bounds) = page.world(id)
        {
            return Some(
                self.uv
                    .placed_in(bounds)
                    .at(bounds.center(), page.get(id)?.rotation),
            );
        }
        Some(self.point)
    }
    pub fn valid(self) -> bool {
        self.uv.len().is_finite() && self.uv.len() < 1e6 && self.point.len() < 1e9 && self.page != 0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Comment {
    pub id: Id,
    pub anchor: Anchor,
    pub resolved: bool,
    #[serde(default)]
    pub replies: Vec<Reply>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub text: String,
    pub from_agent: bool,
}
impl Document {
    pub fn comments(&self) -> impl Iterator<Item = (&Agent, &Note, &Comment)> {
        self.agents.iter().flat_map(|a| {
            a.notes
                .iter()
                .filter_map(move |n| n.pin.as_ref().map(|c| (a, n, c)))
        })
    }
    pub fn comment_mut(&mut self, id: Id) -> Result<&mut Comment, String> {
        self.agents
            .iter_mut()
            .flat_map(|a| &mut a.notes)
            .filter_map(|n| n.pin.as_mut())
            .find(|c| c.id == id)
            .ok_or_else(|| "Unknown comment.".into())
    }
    pub fn comment(&mut self, agent: Id, anchor: Anchor, text: String) -> Result<Id, String> {
        let page = self
            .pages
            .iter()
            .find(|p| p.id == anchor.page)
            .ok_or("Unknown page.")?;
        let context = match anchor.layer {
            Some(id) => format!(
                "{} / {}",
                page.name,
                page.get(id).ok_or("Unknown comment target.")?.name
            ),
            None => page.name.clone(),
        };
        if !anchor.valid() || text.trim().is_empty() || text.len() > 100_000 {
            return Err("Invalid comment.".into());
        }
        let id = self.reserve_id();
        let profile = self.agent_mut(agent)?;
        profile.notes.push(Note {
            text,
            answer: None,
            trace: vec![],
            pause: None,
            context,
            layer: Some(anchor.layer.unwrap_or(anchor.page)),
            feedback: profile.trainer,
            pin: Some(Comment {
                id,
                anchor,
                resolved: false,
                replies: vec![],
            }),
        });
        Ok(id)
    }
    pub(crate) fn refresh_anchors(&mut self) {
        for c in self
            .agents
            .iter_mut()
            .flat_map(|a| &mut a.notes)
            .filter_map(|n| n.pin.as_mut())
        {
            if let Some(page) = self.pages.iter().find(|p| p.id == c.anchor.page) {
                if let Some(point) = c.anchor.position(page) {
                    c.anchor.point = point;
                }
                if c.anchor.layer.is_some_and(|id| page.get(id).is_none()) {
                    c.anchor.layer = None;
                }
            }
        }
    }
}
/// The first entry is the default for new agents. A retired option can
/// remain available for saved agents without appearing in new pickers.
#[derive(Debug, Deserialize, Serialize)]
pub struct HostedModel {
    pub id: String,
    pub name: String,
    pub input: f64,
    pub output: f64,
    pub legacy: bool,
}

pub fn hosted_models() -> &'static [HostedModel] {
    static CATALOG: std::sync::OnceLock<Vec<HostedModel>> = std::sync::OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../models.json")).expect("bundled model catalog")
    })
}

/// Only the model preference travels with a project. Host and account
/// identities, credentials and lists of subscription models stay local.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "provider", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentModel {
    Cloud {
        model: String,
    },
    #[serde(rename = "chatgpt")]
    ChatGpt {
        model: String,
    },
}
impl Default for AgentModel {
    fn default() -> Self {
        Self::Cloud {
            model: hosted_models()[0].id.clone(),
        }
    }
}
impl AgentModel {
    pub fn id(&self) -> &str {
        match self {
            Self::Cloud { model } | Self::ChatGpt { model } => model,
        }
    }
    pub fn local(&self) -> bool {
        matches!(self, Self::ChatGpt { .. })
    }
    pub fn valid(&self) -> bool {
        let model = self.id();
        !model.trim().is_empty()
            && model.len() <= 128
            && model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:/".contains(&b))
    }
}

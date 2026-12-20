pub const HOSTED: &[(&str, &str)] = &[
    ("openai/gpt-5-mini", "GPT-5 mini"),
    ("openai/gpt-5.4-mini", "GPT-5.4 mini"),
    ("google/gemini-3.5-flash", "Gemini 3.5 Flash"),
    ("anthropic/claude-sonnet-4.6", "Claude Sonnet 4.6"),
];
use super::{Cloud, Job};
use crate::{icons as i, state::Studio, theme::*};
use canvas_core::{Agent, AgentModel, Id};
use rune::{El, PopupItem, PopupMenu, Tx, icon, row};

impl Cloud {
    pub fn model_label<'a>(&'a self, model: &'a AgentModel) -> &'a str {
        if model.local() {
            return self
                .chat
                .models
                .iter()
                .find(|n| n.slug == model.id())
                .map_or(model.id(), |n| n.display_name.as_str());
        }
        HOSTED
            .iter()
            .find(|(id, _)| *id == model.id())
            .map_or(model.id(), |(_, name)| *name)
    }
}
impl Studio {
    fn model_menu(&mut self, id: Id, tx: &mut Tx) {
        let Some(agent) = self.doc().agent(id) else {
            return;
        };
        let current = agent.model.clone();
        let mut menu =
            PopupMenu::new().item(PopupItem::new("hosted", "Cloud models").enabled(false));
        for (key, label) in HOSTED {
            menu = menu.item(
                PopupItem::new(format!("cloud:{key}"), *label)
                    .checked(!current.local() && current.id() == *key),
            );
        }
        menu = menu
            .separator()
            .item(PopupItem::new("plan", "ChatGPT subscription  ·  This Mac").enabled(false));
        for model in &self.cloud.chat.models {
            menu = menu.item(
                PopupItem::new(format!("local:{}", model.slug), &model.display_name)
                    .checked(current.local() && current.id() == model.slug),
            );
        }
        let connected = self.cloud.chat.connected();
        let loading = self.cloud.busy == Some(Job::Models);
        let label = if loading {
            "Loading models…"
        } else if connected {
            "Manage ChatGPT…"
        } else {
            "Continue with ChatGPT…"
        };
        menu = menu.item(PopupItem::new("settings", label).enabled(!loading));
        if connected && self.cloud.chat.models.is_empty() && !loading {
            self.refresh_models();
        }
        tx.popup_menu(menu, "model-menu", move |s: &mut Studio, choice, tx| {
            let Some(selection) = choice else {
                return;
            };
            if selection == "settings" {
                s.settings(tx);
                return;
            }
            let Some((provider, key)) = selection.split_once(':') else {
                return;
            };
            let model = match provider {
                "cloud" => AgentModel::Cloud { model: key.into() },
                "local" => AgentModel::ChatGpt { model: key.into() },
                _ => return,
            };
            s.edit("Change model", |scene| {
                scene.doc.agent_mut(id)?.model = model;
                Ok(())
            });
        });
    }
    pub fn model_button(&self, a: &Agent, t: Theme, pip: bool) -> El {
        let id = a.id;
        let name = self.cloud.model_label(&a.model);
        let place = if a.model.local() { "This Mac" } else { "Cloud" };
        row()
            .key("model-menu")
            .center_y()
            .gap(4.)
            .px(6.)
            .h(26.)
            .max_w(if pip { 119. } else { 220. })
            .radius(7.)
            .hover(t.hover)
            .focusable(true)
            .role("button")
            .label("Choose model")
            .help(format!("{name} · {place}"))
            .on_press(move |s: &mut Studio, tx: &mut Tx| s.model_menu(id, tx))
            .child(label(name, 11.5, 510., t.dim).shrink().min_w(0.).truncate())
            .child(icon(&i::DOWN, 11.).color(t.faint))
    }
}

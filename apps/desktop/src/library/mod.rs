pub(crate) mod brand;
mod local;
mod ui;
use crate::{
    files::{self, Request},
    state::Studio,
};
use canvas_core::{AgentModel, Document, Layer};
use rune::{Pixels, PopupItem, PopupMenu, TextEdit, Tx};
use std::{path::PathBuf, sync::Arc, time::SystemTime};
pub use ui::view;
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub enum Source {
    Cloud {
        id: Uuid,
        revision: u64,
    },
    Local {
        path: PathBuf,
        stamp: SystemTime,
        managed: bool,
    },
    Example,
}

#[derive(Clone)]
pub struct Card {
    pub source: Source,
    pub name: String,
    pub opened: i64,
    pub updated: i64,
    pub pixels: Option<Pixels>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Rename,
    Duplicate,
    Delete,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Scope {
    #[default]
    All,
    Recent,
    Local,
    Cloud,
}
enum Sheet {
    Choose,
    Blank,
    Brand,
    Edit(Card, Action),
}
struct Reference {
    artwork: Layer,
    logo: bool,
    pixels: Option<Pixels>,
}

pub struct Library {
    pub visible: bool,
    pub store: Option<local::Store>,
    pub cloud: Vec<Card>,
    pub fetching: bool,
    pub cloud_ticket: Arc<()>,
    local: Vec<Card>,
    local_ticket: Arc<()>,
    sample: Option<Pixels>,
    local_busy: bool,
    sheet: Option<Sheet>,
    search: TextEdit,
    name: TextEdit,
    brief: TextEdit,
    online: bool,
    scope: Scope,
    assets: Vec<Reference>,
    picking: bool,
    import_id: Uuid,
    warning: Option<String>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            visible: false,
            store: None,
            cloud: vec![],
            local: vec![],
            fetching: false,
            cloud_ticket: Arc::new(()),
            local_ticket: Arc::new(()),
            sample: None,
            local_busy: false,
            sheet: None,
            search: TextEdit::new(""),
            name: TextEdit::new(""),
            brief: TextEdit::new(""),
            online: false,
            scope: Scope::All,
            assets: vec![],
            picking: false,
            import_id: Uuid::new_v4(),
            warning: None,
        }
    }
}
impl Library {
    pub fn has_dialog(&self) -> bool {
        self.sheet.is_some()
    }
    pub fn accepts_images(&self) -> bool {
        matches!(self.sheet, Some(Sheet::Brand))
    }
    pub fn clear_cloud(&mut self) {
        self.cloud_ticket = Arc::new(());
        self.cloud.clear();
        self.fetching = false;
        self.online = false;
    }
    pub fn dismiss(&mut self) {
        if self.sheet.take().is_none() {
            self.search = TextEdit::new("");
            return;
        }
        self.assets.clear();
        self.brief = TextEdit::new("");
        self.name = TextEdit::new("");
        self.picking = false;
        self.import_id = Uuid::new_v4();
    }
    fn cards(&self, include_cloud: bool) -> Vec<&Card> {
        let query = self.search.text.trim().to_lowercase();
        let mut list: Vec<_> = self
            .local
            .iter()
            .chain(self.cloud.iter().filter(|_| include_cloud))
            .filter(|p| match self.scope {
                Scope::All => true,
                Scope::Recent => p.opened > 0,
                Scope::Cloud => matches!(p.source, Source::Cloud { .. }),
                Scope::Local => matches!(p.source, Source::Local { .. }),
            })
            .filter(|p| p.name.to_lowercase().contains(&query))
            .collect();
        list.sort_by(|a, b| {
            b.opened
                .cmp(&a.opened)
                .then_with(|| b.updated.cmp(&a.updated))
                .then_with(|| a.name.cmp(&b.name))
        });
        list
    }
}

fn thumbnail(doc: &Document) -> Option<Pixels> {
    let page = doc
        .pages
        .iter()
        .find(|p| p.children.iter().any(|c| !c.hidden))?;
    let svg = canvas_core::export::preview_svg(doc, page.id, 560, None).ok()?;
    let png = crate::preview::png(&svg).ok()?;
    files::decode(&png).ok()
}

impl Studio {
    pub fn start_library(&mut self) {
        self.library.visible = true;
        if self.library.store.is_none() {
            match local::Store::system() {
                Ok(store) => self.library.store = Some(store),
                Err(e) => self.library.warning = Some(e),
            }
        }
        self.refresh_library();
    }
    pub fn enter_library(&mut self, new: bool, tx: &mut Tx) {
        if !self.library.visible {
            if let Err(e) = self.replace_document(Document::new("Untitled"), None, tx) {
                self.error = Some(e);
                return;
            }
            if rune::is_headless() {
                self.library.visible = true;
            } else {
                self.start_library();
            }
        }
        tx.set_title("Agent Canvas");
        tx.blur();
        if new {
            self.new_project();
        }
    }
    pub fn remember_file(&mut self) {
        if let (Some(store), Some(path)) = (&self.library.store, &self.file)
            && let Err(e) = store.remember(path)
        {
            self.error = Some(e);
        }
    }
    fn refresh_library(&mut self) {
        self.refresh_local_cards();
        self.refresh_cloud_cards();
    }
    fn refresh_local_cards(&mut self) {
        let (Some(store), Some(handle)) = (self.library.store.clone(), self.handle.clone()) else {
            return;
        };
        self.library.local_ticket = Arc::new(());
        self.library.local_busy = true;
        let token = Arc::downgrade(&self.library.local_ticket);
        if let Err(e) = rune::task::spawn("Local project previews", move || {
            let mut list = vec![];
            let result = store.load(|p| {
                if token.upgrade().is_none() {
                    return false;
                }
                list.push(p);
                if list.len() <= 3 || list.len().is_multiple_of(10) {
                    let snapshot = list.clone();
                    let current = token.clone();
                    handle.update(move |s: &mut Studio, _: &mut Tx| {
                        if current.upgrade().is_some() {
                            s.library.local = snapshot;
                        }
                    });
                }
                true
            });
            if token.upgrade().is_none() {
                return;
            }
            let sample = thumbnail(&canvas_core::example::festival());
            handle.update(move |s: &mut Studio, _: &mut Tx| {
                if token.upgrade().is_none() {
                    return;
                }
                s.library.sample = sample;
                s.library.warning = result.err();
                s.library.local = list;
                s.library.local_busy = false;
            });
        }) {
            self.library.local_busy = false;
            self.library.warning = Some(e.to_string());
        }
    }
    fn new_project(&mut self) {
        self.library.dismiss();
        self.library.online = self.cloud.authenticated() && self.library.scope != Scope::Local;
        self.library.sheet = Some(Sheet::Choose);
    }
    pub fn begin_brand(&mut self) {
        if !self.library.has_dialog() {
            self.new_project();
        }
        self.library.sheet = Some(Sheet::Brand);
    }
    fn open_project(&mut self, source: &Source, tx: &mut Tx) {
        match source {
            Source::Example => self.request(Request::Example, tx),
            Source::Local { path, .. } => self.open_or_confirm(path.clone(), tx),
            Source::Cloud { id, .. } => self.request(Request::Cloud(*id), tx),
        }
    }
    fn project_menu(&mut self, card: Card, key: &str, tx: &mut Tx) {
        let external = matches!(card.source, Source::Local { managed: false, .. });
        let menu = PopupMenu::new()
            .item(PopupItem::new("open", "Open"))
            .item(PopupItem::new("rename", "Rename…"))
            .item(PopupItem::new("duplicate", "Duplicate…"))
            .item(PopupItem::new(
                "delete",
                if external {
                    "Remove from Library…"
                } else {
                    "Delete…"
                },
            ));
        tx.popup_menu(menu, key, move |s: &mut Studio, choice, tx| {
            let action = match choice {
                Some("open") => return s.open_project(&card.source, tx),
                Some("rename") => Action::Rename,
                Some("duplicate") => Action::Duplicate,
                Some("delete") => Action::Delete,
                _ => return,
            };
            let name = if action == Action::Duplicate {
                format!("{} copy", card.name)
            } else {
                card.name.clone()
            };
            s.library.name = TextEdit::new(name);
            s.library.sheet = Some(Sheet::Edit(card.clone(), action));
            if action != Action::Delete {
                tx.focus_when_shown("project-name", true);
            }
        });
    }
    fn submit_library(&mut self, tx: &mut Tx) {
        if self.cloud.busy() || self.library.picking {
            return;
        }
        let name = self.library.name.text.trim().to_string();
        if !matches!(self.library.sheet, Some(Sheet::Edit(_, Action::Delete)))
            && (name.is_empty()
                || name.len() > 256
                || name.chars().count() > 128
                || name.chars().any(char::is_control))
        {
            self.error = Some("Give the project a name of up to 128 characters.".into());
            return;
        }
        match &self.library.sheet {
            Some(Sheet::Edit(card, action)) => match &card.source {
                Source::Cloud { id, revision } => self.manage_cloud(*id, *revision, *action, name),
                Source::Local { path, stamp, .. } => {
                    let Some(store) = &self.library.store else {
                        return;
                    };
                    self.error = store.edit(path, *stamp, *action, &name).err();
                    self.library.dismiss();
                    self.refresh_local_cards();
                    tx.blur();
                }
                _ => {}
            },
            Some(Sheet::Blank | Sheet::Brand) => {
                if let Err(e) = self.create_project(name, tx) {
                    self.error = Some(e);
                }
            }
            _ => {}
        }
    }
    fn create_project(&mut self, name: String, tx: &mut Tx) -> Result<(), String> {
        let home = &self.library;
        let import = home.accepts_images();
        let mut doc = if import {
            let layers = home
                .assets
                .iter()
                .map(|item| (item.artwork.clone(), item.logo))
                .collect();
            canvas_core::brand::from_layers(&name, layers, &home.brief.text)?
        } else {
            let mut doc = Document::new(name);
            doc.add_agent("Pip".into(), false, 8);
            doc
        };
        let agent = doc.agents[0].id;
        let cloud = home.online;
        if cloud && !self.cloud.authenticated() {
            return Err("Sign in to create a cloud project.".into());
        }
        if !cloud
            && import
            && let Some(model) = self.local_model()
        {
            doc.agents[0].model = AgentModel::ChatGpt {
                model: model.to_owned(),
            };
        }
        let file = if cloud {
            None
        } else {
            Some(
                home.store
                    .as_ref()
                    .ok_or("Local project storage is unavailable.")?
                    .create(&doc)?,
            )
        };
        self.replace_document(doc, file, tx)?;
        if cloud {
            self.save_to_cloud();
        }
        if import {
            self.set_tab(Some(agent), tx);
            self.send_note(agent, 0);
        }
        Ok(())
    }
    fn local_model(&self) -> Option<&str> {
        if !self.cloud.chat.connected() {
            return None;
        }
        self.cloud.chat.models.first().map(|m| m.slug.as_str())
    }
}

pub fn empty(s: &mut Studio) {
    s.library.visible = true;
    s.library.sample = thumbnail(&canvas_core::example::festival());
}

pub fn demo(s: &mut Studio, step: Option<bool>) {
    let festival = canvas_core::example::festival();
    s.library.visible = true;
    s.library.sample = thumbnail(&festival);
    let now = local::millis(SystemTime::now());
    for (index, page) in festival.pages.iter().enumerate() {
        let mut doc = festival.clone();
        doc.pages.swap(0, index);
        s.library.local.push(Card {
            source: Source::Local {
                path: PathBuf::new(),
                managed: true,
                stamp: SystemTime::now(),
            },
            name: if index == 0 {
                "Forma Festival".into()
            } else {
                format!("Forma {}", page.name.to_lowercase())
            },
            opened: if index < 2 {
                now - (index as i64 + 1) * 3_600_000
            } else {
                0
            },
            updated: now - 86400000,
            pixels: thumbnail(&doc),
        });
    }
    if let Some(brand) = step {
        s.new_project();
        if brand {
            s.begin_brand();
            s.library.name = TextEdit::new("Forma Festival");
            s.library.assets.push(Reference {
                artwork: festival.pages[0].children[0].clone(),
                logo: false,
                pixels: s.library.sample.clone(),
            });
        }
    }
}

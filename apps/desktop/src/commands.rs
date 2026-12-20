use crate::{
    fields::Field,
    files::Request,
    state::{Studio, Tool},
};
use canvas_core::{Id, Kind, Layer, Order, Point, Rect, Scene, Typography};
use rune::{App, Key, KeyEvent, MenuItem, PointerPress, PopupItem, PopupMenu, TextEdit, Tx};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Settings,
    Cloud,
    Library,
    New,
    Open,
    Example,
    Save,
    SaveAs,
    Place,
    Export,
    RenameDocument,
    NewAgent,
    CloseTab,
    Shortcuts,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    Rename,
    Find,
    All,
    Group,
    Ungroup,
    Frame,
    AutoLayout,
    Component,
    Instance,
    Detach,
    Source,
    Hide,
    Lock,
    Front,
    Forward,
    Backward,
    Back,
    DistributeX,
    DistributeY,
    Fit,
    Focus,
    Actual,
    ZoomIn,
    ZoomOut,
    Grid,
    Snap,
    Sidebar,
    Inspector,
    HideUi,
    Checks,
    Guide,
    NewPage,
    CopyPage,
    DeletePage,
    RenamePage,
    Outline,
}
use Command::*;

impl Command {
    fn title(self) -> &'static str {
        match self {
            Settings => "Settings…",
            Cloud => "Cloud Projects…",
            Library => "Projects",
            New => "New Project…",
            Open => "Open…",
            Example => "Open Example",
            Save => "Save",
            SaveAs => "Save As…",
            Place => "Place Image…",
            Export => "Export…",
            RenameDocument => "Rename Canvas",
            NewAgent => "New Agent Tab",
            CloseTab => "Close Tab",
            Shortcuts => "Keyboard Shortcuts",
            Undo => "Undo",
            Redo => "Redo",
            Cut => "Cut",
            Copy => "Copy",
            Paste => "Paste",
            Duplicate => "Duplicate",
            Delete => "Delete",
            Rename => "Rename",
            Find => "Find Layer",
            All => "Select All",
            Group => "Group",
            Ungroup => "Ungroup",
            Frame => "Frame Selection",
            AutoLayout => "Toggle Auto Layout",
            Component => "Create Component",
            Instance => "Create Instance",
            Detach => "Detach Instance",
            Source => "Go to Main Component",
            Hide => "Hide / Show",
            Lock => "Lock / Unlock",
            Front => "Bring to Front",
            Forward => "Bring Forward",
            Backward => "Send Backward",
            Back => "Send to Back",
            DistributeX => "Distribute Horizontally",
            DistributeY => "Distribute Vertically",
            Fit => "Zoom to Fit",
            Focus => "Zoom to Selection",
            Actual => "Actual Size",
            ZoomIn => "Zoom In",
            ZoomOut => "Zoom Out",
            Grid => "Dot Grid",
            Snap => "Snap to Objects",
            Sidebar => "Layers Panel",
            Inspector => "Inspector",
            HideUi => "Toggle Panels",
            Checks => "Design Checks",
            Guide => "Design Guide",
            NewPage => "New Page",
            CopyPage => "Duplicate Page",
            DeletePage => "Delete Page",
            RenamePage => "Rename Page",
            Outline => "Convert to Vector",
        }
    }
    fn shortcut(self) -> Option<rune::Shortcut> {
        match self {
            Settings => "mod+,",
            Library => "mod+shift+o",
            New => "mod+n",
            Open => "mod+o",
            Save => "mod+s",
            SaveAs => "mod+shift+s",
            Place => "mod+shift+k",
            Export => "mod+shift+e",
            NewAgent => "mod+t",
            CloseTab => "mod+w",
            Undo => "mod+z",
            Redo => "mod+shift+z",
            Cut => "mod+x",
            Copy => "mod+c",
            Paste => "mod+v",
            Duplicate => "mod+d",
            Rename => "mod+r",
            Find => "mod+f",
            All => "mod+a",
            Group => "mod+g",
            Ungroup => "mod+shift+g",
            Frame => "mod+alt+g",
            AutoLayout => "shift+a",
            Component => "mod+alt+k",
            Hide => "mod+shift+h",
            Lock => "mod+shift+l",
            Front => "mod+shift+]",
            Forward => "mod+]",
            Back => "mod+shift+[",
            Backward => "mod+[",
            Fit => "shift+1",
            Focus => "shift+2",
            Actual => "mod+0",
            ZoomIn => "mod+=",
            ZoomOut => "mod+-",
            Grid => "mod+'",
            HideUi => "mod+\\",
            _ => return None,
        }
        .parse()
        .ok()
    }
    fn available(self, s: &Studio) -> bool {
        if s.library.visible {
            return matches!(self, New | Cloud | Open | Example | Settings)
                && !s.library.has_dialog();
        }
        let scene = s.scene();
        let has = scene.primary().is_some();
        let editable = scene.editable();
        let single = scene.selection.len() == 1;
        let first = scene.primary().map(|n| &n.kind);
        match self {
            Undo => s.editor.undo_label().is_some(),
            Redo => s.editor.redo_label().is_some(),
            DeletePage => s.doc().pages.len() > 1,
            Export => !s.exporting && !s.page().children.is_empty(),
            Hide | Lock | Focus | Copy => has,
            Group | Frame | AutoLayout | Component => editable && scene.common_parent().is_some(),
            Ungroup => single && editable && first.is_some_and(Kind::container),
            Cut | Delete | Duplicate | Front | Forward | Backward | Back => editable,
            Rename => single,
            Instance => single && matches!(first, Some(Kind::Component)),
            Detach => single && editable && matches!(first, Some(Kind::Instance { .. })),
            Source => single && matches!(first, Some(Kind::Instance { .. })),
            DistributeX | DistributeY => editable && scene.selection.len() >= 3,
            Outline => {
                single
                    && editable
                    && matches!(
                        first,
                        Some(
                            Kind::Rectangle
                                | Kind::Ellipse
                                | Kind::Polygon { .. }
                                | Kind::Line { .. }
                        )
                    )
            }
            _ => true,
        }
    }
    fn popup(self, s: &Studio) -> PopupItem {
        let label = match self {
            Undo => format!("Undo {}", s.editor.undo_label().unwrap_or("")),
            Redo => format!("Redo {}", s.editor.redo_label().unwrap_or("")),
            Hide => if s.scene().primary().is_some_and(|n| n.hidden) {
                "Show"
            } else {
                "Hide"
            }
            .into(),
            Lock => if s.scene().primary().is_some_and(|n| n.locked) {
                "Unlock"
            } else {
                "Lock"
            }
            .into(),
            _ => self.title().into(),
        };
        let checked = match self {
            Grid => s.grid,
            Snap => s.snap,
            Sidebar => s.layers,
            Inspector => s.inspector,
            Checks => s.checks && s.inspector,
            _ => false,
        };
        let mut item = PopupItem::new(self.title(), label)
            .enabled(self.available(s))
            .checked(checked);
        if let Some(key) = self.shortcut() {
            item = item.key_equivalent(key);
        }
        item
    }
}

const FILE: &[Command] = &[
    Library, New, Open, Cloud, Example, Save, SaveAs, Place, Export, NewAgent, CloseTab,
];
const LAYER: &[Command] = &[
    Rename, Duplicate, Group, Ungroup, Frame, AutoLayout, Outline, Component, Instance, Detach,
    Source, Hide, Lock,
];
const VIEW: &[Command] = &[
    ZoomIn, ZoomOut, Actual, Fit, Focus, Grid, Snap, Sidebar, Inspector, HideUi, Checks, Guide,
    Shortcuts,
];
const ARRANGE: &[Command] = &[Front, Forward, Backward, Back, DistributeX, DistributeY];

pub fn install(mut app: App<Studio>) -> App<Studio> {
    let item = MenuItem::with_action(Settings.title(), |s: &mut Studio, tx| s.settings(tx))
        .id("canvas.Settings");
    app = app.menu_item(if let Some(key) = Settings.shortcut() {
        item.key_equivalent(key)
    } else {
        item
    });
    for (name, commands) in [
        ("File", FILE),
        ("Layer", LAYER),
        ("Arrange", ARRANGE),
        ("View", VIEW),
    ] {
        for &cmd in commands {
            let mut item =
                MenuItem::with_action(cmd.title(), move |s: &mut Studio, tx| s.run(cmd, tx))
                    .menu(name)
                    .id(format!("canvas.{cmd:?}"));
            if let Some(key) = cmd.shortcut() {
                item = item.key_equivalent(key);
            }
            app = app.menu_item(item);
        }
    }
    app
}

impl Studio {
    fn menu(&self, groups: &[&[Command]], anchor: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
        let mut menu = PopupMenu::new();
        let mut commands = vec![];
        for &group in groups {
            if !commands.is_empty() {
                menu = menu.separator();
            }
            for &cmd in group {
                commands.push(cmd);
                menu = menu.item(cmd.popup(self));
            }
        }
        tx.popup_menu(menu, anchor, move |s: &mut Studio, pick, tx| {
            if let Some(cmd) = commands.into_iter().find(|cmd| Some(cmd.title()) == pick) {
                s.run(cmd, tx);
            }
        });
    }
    pub fn file_menu(&self, tx: &mut Tx) {
        self.menu(
            &[
                &[Library, New, Open, Cloud, Example],
                &[Save, SaveAs, RenameDocument],
                &[Place, Export],
                &[Guide, Checks, Shortcuts],
            ],
            "file-menu",
            tx,
        );
    }
    pub fn page_menu(&self, p: PointerPress, tx: &mut Tx) {
        self.menu(&[&[RenamePage, CopyPage, NewPage], &[DeletePage]], p, tx);
    }
    pub fn context_menu(&self, p: PointerPress, tx: &mut Tx) {
        if self.scene().selection.is_empty() {
            self.menu(
                &[
                    &[Paste, Place, All],
                    &[Undo, Redo],
                    &[Fit, Actual, Grid, Snap],
                    &[NewPage, Guide, Checks],
                ],
                p,
                tx,
            );
        } else {
            let component: &[Command] = match self.scene().primary().map(|n| &n.kind) {
                Some(Kind::Instance { .. }) => &[Source, Detach],
                Some(Kind::Component) => &[Instance],
                _ => &[Component],
            };
            self.menu(
                &[
                    &[Cut, Copy, Paste, Duplicate],
                    &[Group, Ungroup, Frame, AutoLayout, Outline],
                    component,
                    ARRANGE,
                    &[Hide, Lock, Rename],
                    &[Focus, Export, Delete],
                ],
                p,
                tx,
            );
        }
    }
    pub fn toggle_layer(&mut self, id: Id, hide: bool) {
        self.edit(if hide { "Visibility" } else { "Lock" }, |s| {
            let n = s.doc.get_mut(id).ok_or("Unknown layer.")?;
            if hide {
                n.hidden = !n.hidden;
            } else {
                n.locked = !n.locked;
            }
            Ok(())
        });
    }
    fn copy_selection(&mut self, cut: bool, tx: &mut Tx) {
        if let Ok(art) = self.scene().artwork() {
            let svg = art.svg(self.doc(), 1.);
            tx.copy(svg.clone());
            self.clipboard_text = svg;
            self.clipboard = self.scene().copy();
            if cut {
                self.edit("Cut", Scene::delete);
            }
        }
    }
    fn paste_content(&mut self, content: &rune::ClipboardContent, tx: &mut Tx) {
        let text = content.text();
        if text == self.clipboard_text
            && let Some(clip) = self.clipboard.clone()
        {
            self.edit("Paste", |s| s.paste(&clip, Point::new(16., 16.)));
            self.reveal();
        } else if let Some(img) = content.image() {
            let (w, h) = img.size();
            if w > 8192 || h > 8192 || w * h > 32_000_000 {
                self.error =
                    Some("Paste an image up to 32 megapixels and 8192 px per side.".into());
                return;
            }
            self.place_layers(vec![crate::import::bitmap(img.png(), "png", w, h)], None);
        } else if !content.files().is_empty() {
            self.drop_files(content.files(), tx);
        } else if text.trim_start().starts_with("<svg")
            || (text.trim_start().starts_with("<?xml") && text.contains("<svg"))
        {
            match crate::import::svg(text.as_bytes()) {
                Ok(n) => self.place_layers(vec![n], None),
                Err(e) => self.error = Some(e),
            }
        } else if !text.is_empty() {
            let n = Layer::new(
                Kind::Text(Typography::new(text, 32.)),
                Rect::new(
                    0.,
                    0.,
                    480.,
                    (text.lines().count().max(1) as f32 * 42.).max(72.),
                ),
            );
            self.place_layers(vec![n], None);
        }
    }
    pub fn run(&mut self, cmd: Command, tx: &mut Tx) {
        if self.confirm.is_some()
            || self.error.is_some()
            || self.editor.editing()
            || self.cloud.visible
            || self.logo.is_some()
            || self.exception.is_some()
        {
            return;
        }
        self.finish_field(true);
        if !cmd.available(self) {
            return;
        }
        let id = self.scene().primary().map_or(0, |n| n.id);
        match cmd {
            Settings => self.settings(tx),
            Cloud => self.open_cloud(tx),
            Library => self.request(Request::Library, tx),
            New => self.request(Request::New, tx),
            Open => self.request(Request::Open, tx),
            Example => self.request(Request::Example, tx),
            Save | SaveAs => self.save(cmd == SaveAs, tx),
            Place => {
                self.set_tab(None, tx);
                self.place_images(tx);
            }
            Export => self.export(tx),
            RenameDocument => self.start_field(Field::Document, tx),
            NewAgent => self.new_bot(tx),
            CloseTab => {
                if let Some(id) = self.active {
                    self.close_bot(id, tx);
                } else {
                    self.request(Request::Close, tx);
                }
            }
            Shortcuts => self.show_shortcuts = true,
            Undo | Redo => self.undo(cmd == Redo),
            Copy | Cut => self.copy_selection(cmd == Cut, tx),
            Paste => tx.read_clipboard(Studio::paste_content),
            Duplicate => self.edit("Duplicate", |s| s.duplicate(Point::new(20., 20.))),
            Delete => self.edit("Delete", Scene::delete),
            Rename | RenamePage => {
                let target = if cmd == RenamePage {
                    self.scene().page
                } else {
                    id
                };
                self.layers = true;
                self.assets = false;
                self.reveal();
                self.start_field(Field::Name(target), tx);
            }
            NewPage | CopyPage => {
                self.cancel_tool();
                self.edit(cmd.title(), |s| {
                    s.add_page(cmd == CopyPage);
                    Ok(())
                });
                self.fit(false);
                if cmd == NewPage {
                    self.run(RenamePage, tx);
                }
            }
            DeletePage => {
                self.edit("Delete page", Scene::remove_page);
                self.fit(false);
            }
            Find => {
                self.set_tab(None, tx);
                self.layers = true;
                self.assets = false;
                self.find = Some(TextEdit::new(""));
                tx.focus_when_shown("search", false);
            }
            All => self.editor.scene.select_all(),
            Group | Frame | Component => self.edit(cmd.title(), |s| {
                let k = match cmd {
                    Group => Kind::Group,
                    Frame => Kind::Frame,
                    _ => Kind::Component,
                };
                let id = s.group(k)?;
                if cmd == Component {
                    s.doc.get_mut(id).unwrap().name = "Component".into();
                }
                Ok(())
            }),
            AutoLayout => self.edit("Auto layout", Scene::auto_layout),
            Ungroup => self.edit("Ungroup", Scene::ungroup),
            Instance => self.edit("Create instance", |s| {
                let b = s.page().world(id).ok_or("Missing component.")?;
                s.instance(id, s.page, b.center() + Point::new(b.w + 48., 0.))
                    .map(|_| ())
            }),
            Source => {
                if let Kind::Instance { source, .. } = self.scene().primary().unwrap().kind {
                    self.go_to_layer(source);
                }
            }
            Detach => self.edit("Detach", |s| s.doc.detach(id)),
            Outline => {
                self.change("Convert to vector", |n| {
                    n.kind = Kind::Vector {
                        paths: n.contours().into(),
                    };
                    n.radius = 0.;
                });
                self.nodes = Some(id);
            }
            Hide | Lock => self.edit(cmd.title(), |s| {
                let first = s.primary().unwrap();
                let value = if cmd == Hide {
                    !first.hidden
                } else {
                    !first.locked
                };
                for id in &s.selection {
                    if let Some(n) = s.doc.get_mut(*id) {
                        if cmd == Hide {
                            n.hidden = value;
                        } else {
                            n.locked = value;
                        }
                    }
                }
                Ok(())
            }),
            Front | Forward | Backward | Back => self.edit(cmd.title(), |s| {
                s.reorder(match cmd {
                    Front => Order::Front,
                    Forward => Order::Forward,
                    Back => Order::Back,
                    _ => Order::Backward,
                });
                Ok(())
            }),
            DistributeX | DistributeY => self.edit(cmd.title(), |s| {
                s.distribute(cmd == DistributeX);
                Ok(())
            }),
            Fit | Focus => self.fit(cmd == Focus),
            Actual => self.zoom(1. / self.camera(self.stage.size()).zoom, None),
            ZoomIn | ZoomOut => self.zoom(if cmd == ZoomIn { 1.25 } else { 0.8 }, None),
            Grid => self.grid = !self.grid,
            Snap => self.snap = !self.snap,
            Sidebar => self.layers = !self.layers,
            Inspector => self.inspector = !self.inspector,
            HideUi => {
                let show = !(self.layers || self.inspector);
                self.layers = show;
                self.inspector = show;
            }
            Checks => {
                self.set_tab(None, tx);
                self.inspector = true;
                self.checks = true;
            }
            Guide => {
                self.show_guide = true;
                self.start_field(Field::DesignGuide, tx);
            }
        }
        tx.instant();
    }
    pub fn dismiss(&mut self) {
        if self.error.take().is_some() {
            return;
        }
        if self.confirm.take().is_some() {
            self.opening = None;
            return;
        }
        if self.cloud.visible {
            self.cloud.dismiss();
            return;
        }
        if self.library.visible {
            self.library.dismiss();
            return;
        }
        if self.logo.take().is_some() || self.exception.take().is_some() {
            return;
        }
        if self.rule.take().is_some() {
            return;
        }
        if self.show_guide {
            self.finish_field(false);
            self.show_guide = false;
            return;
        }
        if self.show_shortcuts {
            self.show_shortcuts = false;
            return;
        }
        if self.picker.take().is_some() {
            self.finish_field(false);
        }
    }
    pub fn capture(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        if self.presenting.is_some() {
            match e.key {
                Key::Escape => self.presenting = None,
                Key::Left | Key::Up => self.step_slide(-1),
                Key::Right | Key::Down | Key::Enter => self.step_slide(1),
                Key::Text(ref key) if key == " " => self.step_slide(1),
                _ => {}
            }
            return true;
        }
        if e.key == Key::Escape {
            if self.comment.take().is_some() {
                tx.blur();
                return true;
            }
            if self.library.visible
                || self.cloud.visible
                || self.logo.is_some()
                || self.exception.is_some()
                || self.error.is_some()
                || self.confirm.is_some()
                || self.show_guide
                || self.show_shortcuts
                || self.picker.is_some()
                || self.rule.is_some()
            {
                self.dismiss();
                tx.blur();
                return true;
            }
            if self.field.is_some() {
                self.finish_field(false);
                tx.blur();
                return true;
            }
            if self.find.take().is_some() {
                tx.blur();
                return true;
            }
        }
        if self.cloud.visible
            || self.logo.is_some()
            || self.exception.is_some()
            || self.comment.is_some()
            || self.rule.is_some()
        {
            return false;
        }
        if self.confirm.is_some() || self.error.is_some() || self.show_shortcuts {
            return false;
        }
        if let Key::Command(ch) = e.key {
            match ch {
                ',' => self.run(Settings, tx),
                's' => self.run(if e.mods.shift { SaveAs } else { Save }, tx),
                'n' => self.run(New, tx),
                'o' => self.run(if e.mods.shift { Library } else { Open }, tx),
                'f' if self.library.visible => tx.focus_when_shown("project-search", false),
                't' => self.run(NewAgent, tx),
                'w' => self.run(CloseTab, tx),
                '1'..='9' => {
                    let i = (ch as u8 - b'1') as usize;
                    if i <= self.bots.len() {
                        self.set_tab(
                            if i == 0 {
                                None
                            } else {
                                Some(self.bots[i - 1].id)
                            },
                            tx,
                        );
                    }
                }
                _ => return false,
            }
            return true;
        }
        false
    }
    pub fn key(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        if self.library.visible
            || self.cloud.visible
            || self.logo.is_some()
            || self.exception.is_some()
            || tx.text_focused()
            || self.active.is_some()
            || self.show_guide
            || self.rule.is_some()
            || self.confirm.is_some()
            || self.show_shortcuts
            || self.error.is_some()
        {
            return false;
        }
        let shift = e.mods.shift;
        let alt = e.mods.alt;
        match &e.key {
            Key::Command(ch) => {
                let cmd = match *ch {
                    'z' if shift => Redo,
                    'z' => Undo,
                    'y' => Redo,
                    'd' => Duplicate,
                    'c' => Copy,
                    'v' => Paste,
                    'x' => Cut,
                    'a' => All,
                    'r' => Rename,
                    'f' => Find,
                    'g' if shift => Ungroup,
                    'g' if alt => Frame,
                    'g' => Group,
                    'k' if alt => Component,
                    'k' if shift => Place,
                    '[' if shift => Back,
                    '[' => Backward,
                    ']' if shift => Front,
                    ']' => Forward,
                    'e' if shift => Export,
                    'l' if shift => Lock,
                    'h' if shift => Hide,
                    '0' => Actual,
                    '=' | '+' => ZoomIn,
                    '-' => ZoomOut,
                    '\'' => Grid,
                    '\\' => HideUi,
                    _ => return false,
                };
                self.run(cmd, tx);
            }
            Key::Backspace | Key::Delete => {
                if self.nodes.is_some() {
                    self.delete_point();
                } else {
                    self.run(Delete, tx);
                }
            }
            Key::Escape => {
                let clear = self.tool == Tool::Select
                    && self.nodes.is_none()
                    && self.drag.is_none()
                    && self.eyedrop.is_none();
                self.cancel_tool();
                if clear {
                    self.editor.scene.selection.clear();
                }
            }
            Key::Enter if !self.path.is_empty() => self.finish_path(false),
            Key::Enter => {
                if self.nodes.take().is_none()
                    && let Some(n) = self.scene().primary()
                {
                    let id = n.id;
                    match n.kind {
                        Kind::Text(_) if self.scene().editable() => {
                            self.start_field(Field::Text(id), tx)
                        }
                        Kind::Vector { .. } if self.scene().editable() => self.nodes = Some(id),
                        _ if !n.children.is_empty() => {
                            self.select(n.children.last().unwrap().id, false)
                        }
                        _ => return false,
                    }
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let by = match e.key {
                    Key::Left => Point::new(-1., 0.),
                    Key::Right => Point::new(1., 0.),
                    Key::Up => Point::new(0., -1.),
                    _ => Point::new(0., 1.),
                };
                if self.scene().editable() {
                    self.edit("Nudge", |s| {
                        s.translate(by * if shift { 10. } else { 1. });
                        Ok(())
                    });
                } else {
                    return false;
                }
            }
            Key::Text(k) => match k.to_lowercase().as_str() {
                "c" => {
                    self.hide_comments = false;
                    self.choose(Tool::Comment);
                }
                "v" => self.choose(Tool::Select),
                "f" => self.choose(Tool::Frame),
                "r" => self.choose(Tool::Rectangle),
                "o" => self.choose(Tool::Ellipse),
                "l" => self.choose(if shift { Tool::Arrow } else { Tool::Line }),
                "p" => self.choose(if shift { Tool::Pencil } else { Tool::Pen }),
                "s" if shift => self.choose(Tool::Section),
                "t" => self.choose(Tool::Text),
                "h" => self.choose(Tool::Hand),
                " " => self.space = true,
                "i" => self.eyedrop = Some(crate::fields::ColorTarget::Fill),
                "a" if shift => self.run(AutoLayout, tx),
                "1" | "!" if shift => self.fit(false),
                "2" | "@" if shift => self.fit(true),
                "0" => self.run(Actual, tx),
                "+" | "=" => self.run(ZoomIn, tx),
                "-" => self.run(ZoomOut, tx),
                "?" => self.show_shortcuts = true,
                _ => return false,
            },
            _ => return false,
        }
        tx.instant();
        true
    }
}

use crate::{paint::Images, state::Studio};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use canvas_core::{Document, Kind};
use image::{ImageReader, Limits};
use rune::Pixels;
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    New,
    Library,
    Example,
    Open,
    Close,
    Quit,
    Cloud(uuid::Uuid),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
    Svg,
    Pdf,
}

pub(crate) fn decode(data: &[u8]) -> Result<Pixels, String> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(144 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
    Ok(Pixels::from_rgba(
        image.width(),
        image.height(),
        image.into_raw(),
    ))
}

pub(crate) fn images(doc: &Document, cache: &Images) -> Result<Images, String> {
    let mut result = Images::new();
    let mut error = None;
    for page in &doc.pages {
        page.visit(&mut |n| {
            if let Kind::Image { data_uri, .. } = &n.kind
                && error.is_none()
            {
                if let Some(pixels) = cache.get(&n.id) {
                    result.insert(n.id, pixels.clone());
                    return;
                }
                let bytes = data_uri.split_once(',').map_or("", |(_, s)| s);
                match STANDARD
                    .decode(bytes)
                    .map_err(|e| e.to_string())
                    .and_then(|p| decode(&p))
                {
                    Ok(p) => {
                        result.insert(n.id, p);
                    }
                    Err(e) => error = Some(e),
                }
            }
        });
    }
    error.map_or(Ok(result), Err)
}

impl Studio {
    pub fn refresh_images(&mut self) {
        match images(self.doc(), &self.images) {
            Ok(cache) => self.images = cache,
            Err(e) => self.error = Some(e),
        }
    }
}
use crate::output::Output;
use canvas_core::{Layer, MAX_DOCUMENT_BYTES, Point, Rect};
use rune::{CloseResponse, FileDialogOptions, QuitResponse, Tx};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

impl Format {
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Webp, Self::Svg, Self::Pdf];
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Pdf => "PDF",
            Self::Svg => "SVG",
        }
    }
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Pdf => "pdf",
            Self::Svg => "svg",
        }
    }
}

pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let mut data = vec![];
    let file = File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Select a file.".into());
    }
    file.take(MAX_DOCUMENT_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > MAX_DOCUMENT_BYTES {
        return Err("Choose a file under 128 MB.".into());
    }
    Ok(data)
}

/// Keep the last good file intact if encoding, writing or syncing fails.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .ok_or("Choose a filename.")?
        .to_string_lossy();
    for attempt in 0..32 {
        let temp = path.with_file_name(format!(".{name}.{}.{attempt}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = match options.open(&temp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let result = f
            .write_all(bytes)
            .and_then(|_| f.sync_all())
            .and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        return result.map_err(|e| e.to_string());
    }
    Err("Unable to create a temporary file in this folder.".into())
}

fn filename(name: &str, extension: &str) -> String {
    let safe: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '?' | '*' | '<' | '>' | '"' | '|')
        })
        .take(72)
        .collect();
    let base = safe.trim_matches([' ', '.']);
    format!(
        "{}.{}",
        if base.is_empty() { "Untitled" } else { base },
        extension
    )
}

impl Studio {
    pub(crate) fn replace_document(
        &mut self,
        doc: Document,
        file: Option<PathBuf>,
        tx: &mut Tx,
    ) -> Result<(), String> {
        let pixels = images(&doc, &Images::new())?;
        self.install_document(doc, file, pixels, tx);
        Ok(())
    }
    pub(crate) fn install_document(
        &mut self,
        doc: Document,
        file: Option<PathBuf>,
        pixels: Images,
        tx: &mut Tx,
    ) {
        let mut next = Studio::new(doc);
        next.images = pixels;
        next.bots = next
            .doc()
            .agents
            .iter()
            .take(4)
            .map(|profile| crate::state::Bot {
                id: profile.id,
                brief: rune::TextEdit::new(""),
            })
            .collect();
        next.cloud = std::mem::take(&mut self.cloud);
        next.cloud.detach();
        next.handle = self.handle.take();
        next.layers = self.layers;
        next.inspector = self.inspector;
        next.grid = self.grid;
        next.snap = self.snap;
        next.stage = self.stage;
        next.file = file;
        next.library.store = self.library.store.clone();
        next.exporting = self.exporting;
        *self = next;
        self.remember_file();
        tx.set_title(&self.doc().name);
        tx.blur();
        tx.instant();
    }
    fn open_path(&mut self, path: PathBuf, tx: &mut Tx) {
        let result = read_file(&path)
            .and_then(|bytes| Document::from_bytes(&bytes))
            .and_then(|doc| self.replace_document(doc, Some(path), tx));
        if let Err(e) = result {
            self.error = Some(format!("Couldn't open this canvas. {e}"));
        } else {
            self.resume_local();
        }
    }
    pub(crate) fn save_path(&mut self, path: PathBuf) -> Result<(), String> {
        let data = self.doc().to_bytes()?;
        write_file(&path, &data)?;
        let changed = self.file.as_ref() != Some(&path);
        self.file = Some(path);
        if changed {
            self.remember_file();
        }
        self.editor.mark_saved();
        Ok(())
    }
    fn continue_save(&mut self, path: PathBuf, pending: Option<Request>, tx: &mut Tx) {
        match self.save_path(path) {
            Ok(()) => {
                if let Some(action) = pending {
                    self.fulfill(action, tx);
                }
            }
            Err(e) => self.error = Some(format!("Couldn't save this canvas. {e}")),
        }
    }
    pub fn save(&mut self, copy: bool, tx: &mut Tx) {
        self.finish_field(true);
        if self.editor.editing() || self.error.is_some() {
            return;
        }
        if !copy && self.cloud.linked() && self.confirm.is_none() {
            self.flush_cloud();
            return;
        }
        let pending = self.confirm.take();
        if !copy && let Some(path) = self.file.clone() {
            self.continue_save(path, pending, tx);
            return;
        }
        let options = FileDialogOptions {
            title: "Save canvas".into(),
            file_name: Some(filename(&self.doc().name, "canvas")),
            ..Default::default()
        }
        .filter("Agent Canvas", &["canvas"]);
        tx.save_file(
            options,
            move |s: &mut Studio, result, tx: &mut Tx| match result {
                Ok(Some(path)) => s.continue_save(path, pending, tx),
                Err(e) => s.error = Some(e.to_string()),
                _ => s.opening = None,
            },
        );
    }
    fn defer_if_dirty(&mut self, request: Request, tx: &mut Tx) -> bool {
        self.finish_field(true);
        if self.editor.dirty()
            || self.editor.editing()
            || self.error.is_some()
            || self.cloud.unsynced(self.editor.revision())
        {
            self.confirm = Some(request);
            self.picker = None;
            tx.blur();
            tx.instant();
            return true;
        }
        false
    }
    pub fn on_close(&mut self, tx: &mut Tx) -> CloseResponse {
        if self.defer_if_dirty(Request::Close, tx) {
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    }
    pub fn on_quit(&mut self, tx: &mut Tx) -> QuitResponse {
        if self.defer_if_dirty(Request::Quit, tx) {
            QuitResponse::Defer
        } else {
            QuitResponse::Quit
        }
    }
    pub fn request(&mut self, request: Request, tx: &mut Tx) {
        if request == Request::Open {
            let options = FileDialogOptions {
                title: "Open canvas".into(),
                ..Default::default()
            }
            .filter("Agent Canvas", &["canvas"]);
            tx.open_file(
                options,
                |s: &mut Studio, result, tx: &mut Tx| match result {
                    Ok(Some(path)) => s.open_or_confirm(path, tx),
                    Err(e) => s.error = Some(e.to_string()),
                    _ => {}
                },
            );
        } else if !self.defer_if_dirty(request, tx) {
            self.fulfill(request, tx);
        }
    }
    pub fn open_or_confirm(&mut self, path: PathBuf, tx: &mut Tx) {
        self.opening = Some(path);
        if !self.defer_if_dirty(Request::Open, tx) {
            self.fulfill(Request::Open, tx);
        }
    }
    pub fn fulfill(&mut self, request: Request, tx: &mut Tx) {
        self.confirm = None;
        match request {
            Request::New | Request::Library => self.enter_library(request == Request::New, tx),
            Request::Example => {
                if let Err(e) = self.replace_document(canvas_core::example::festival(), None, tx) {
                    self.error = Some(e);
                }
            }
            Request::Open => {
                if let Some(path) = self.opening.take() {
                    self.open_path(path, tx);
                }
            }
            Request::Cloud(id) => self.load_cloud(id, tx),
            Request::Close => tx.close_window(),
            Request::Quit => tx.quit(),
        }
    }
    pub fn output(&self) -> Result<Output, String> {
        Ok(Output {
            doc: self.doc().clone(),
            artwork: self.scene().artwork()?,
            images: self.images.clone(),
            scale: self.export_scale,
            flat: self.flat,
            folds: self.folds,
        })
    }
    pub fn export(&mut self, tx: &mut Tx) {
        if self.exporting {
            return;
        }
        self.finish_field(true);
        let output = match self.output() {
            Ok(o) => o,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let format = self.export_format;
        let ext = format.extension();
        let options = FileDialogOptions {
            title: format!("Export {}", format.name()),
            file_name: Some(filename(&output.artwork.name, ext)),
            ..Default::default()
        }
        .filter(format.name(), &[ext]);
        tx.save_file(options, move |s: &mut Studio, result, _| match result {
            Ok(Some(path)) => {
                if s.file.as_ref() == Some(&path)
                    || path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("canvas"))
                {
                    s.error = Some("Export to a different file than your canvas.".into());
                    return;
                }
                let Some(handle) = s.handle.clone() else {
                    return;
                };
                s.exporting = true;
                if let Err(e) = rune::task::spawn("Export design", move || {
                    let result = output
                        .encode(format)
                        .and_then(|bytes| write_file(&path, &bytes));
                    handle.update(move |s: &mut Studio, _: &mut Tx| {
                        s.exporting = false;
                        if let Err(e) = result {
                            s.error = Some(format!("Couldn't export. {e}"));
                        }
                    });
                }) {
                    s.exporting = false;
                    s.error = Some(e.to_string());
                }
            }
            Err(e) => s.error = Some(e.to_string()),
            _ => {}
        });
    }
}
impl Studio {
    pub fn place_images(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Place images".into(),
            ..Default::default()
        }
        .filter(
            "Images, vectors and PDFs",
            &["png", "jpg", "jpeg", "webp", "svg", "pdf"],
        );
        tx.open_files(options, |s: &mut Studio, result, _| match result {
            Ok(Some(paths)) => s.import_files(&paths, None),
            Err(e) => s.error = Some(e.to_string()),
            _ => {}
        });
    }
    pub fn drop_files(&mut self, files: &[PathBuf], tx: &mut Tx) {
        if self.library.visible && self.library.accepts_images() {
            self.pick_brand_files(files);
            return;
        }
        if files.len() == 1
            && files[0]
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("canvas"))
        {
            self.open_or_confirm(files[0].clone(), tx);
        } else {
            if self.library.visible {
                self.begin_brand();
                self.pick_brand_files(files);
            } else {
                self.import_files(files, self.pointer);
            }
        }
    }
    pub(crate) fn import_files(&mut self, files: &[PathBuf], at: Option<Point>) {
        self.finish_field(true);
        let mut layers = vec![];
        let mut total = 0;
        for path in files {
            let result = read_file(path).and_then(|bytes| {
                total += bytes.len();
                if total > MAX_DOCUMENT_BYTES * 3 / 4 {
                    return Err("Place fewer or smaller files at once.".into());
                }
                source(path, &bytes)
            });
            match result {
                Ok(n) => layers
                    .push(n.named(path.file_stem().and_then(|v| v.to_str()).unwrap_or("Image"))),
                Err(e) => {
                    self.error = Some(format!("Couldn't place {}. {e}", path.display()));
                    return;
                }
            }
        }
        self.place_layers(layers, at);
    }
    pub fn place_layers(&mut self, layers: Vec<Layer>, at: Option<Point>) {
        let size = self.stage.size();
        let cam = self.camera(size);
        let center = at.map_or(cam.center, |p| cam.world(p, size));
        let page = self.page();
        let parent = if at.is_some() {
            page.container_at(center, &[])
        } else {
            self.scene()
                .primary()
                .filter(|n| n.kind.frame() && page.editable(n.id))
                .map_or(page.id, |n| n.id)
        };
        let frame = page.world(parent).unwrap();
        let anchor = if at.is_none() && parent != page.id {
            frame.size() * 0.5
        } else {
            center - frame.origin()
        };
        let max = if parent != page.id {
            frame.size() * 0.8
        } else {
            size * (0.75 / cam.zoom)
        };
        let pages = layers.iter().any(|n| n.collection.is_some());
        self.edit("Place image", |scene| {
            let mut selection = vec![];
            for (i, mut layer) in layers.into_iter().enumerate() {
                let b = layer.bounds;
                if layer.collection.is_some() {
                    layer.bounds.x = center.x - b.w / 2.;
                    layer.bounds.y = center.y - b.h / 2.;
                    selection.push(scene.add(scene.page, layer)?);
                    continue;
                }
                let scale = (max.x / b.w).min(max.y / b.h).min(1.);
                let offset = Point::new(24., 24.) * (i as f32);
                layer.resize(
                    Rect::centered(anchor.round() + offset, b.size() * scale),
                    true,
                );
                selection.push(scene.add(parent, layer)?);
            }
            scene.selection = selection;
            Ok(())
        });
        self.reveal();
        if pages {
            self.fit(true)
        }
    }
}
pub(crate) fn source(path: &Path, bytes: &[u8]) -> Result<Layer, String> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        return crate::library::brand::pdf(bytes);
    }
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        return crate::import::svg(bytes);
    }
    let (w, h) = decode(bytes)?.size();
    let mime = match image::guess_format(bytes).map_err(|e| e.to_string())? {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpeg",
        image::ImageFormat::WebP => "webp",
        _ => return Err("Use PNG, JPEG, WebP or SVG.".into()),
    };
    Ok(crate::import::bitmap(bytes, mime, w, h))
}

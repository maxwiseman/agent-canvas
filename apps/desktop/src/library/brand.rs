use super::{Reference, Studio, thumbnail};
use crate::files;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use canvas_core::{Document, Kind, Layer, MAX_DOCUMENT_BYTES, MAX_PDF_BYTES};
use rune::{FileDialogOptions, Tx};
use std::path::{Path, PathBuf};

// ImageIO renders the cover only. The original PDF is stored alongside it
// and sent to the agent in full when this reference is requested.
#[cfg(target_os = "macos")]
fn pdf(bytes: &[u8]) -> Result<Layer, String> {
    use std::{fs, os::unix::fs::DirBuilderExt, process::Command};
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        let input = dir.join("source.pdf");
        let cover = dir.join("cover.png");
        fs::write(&input, bytes).map_err(|e| e.to_string())?;
        let rendered = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png", "-Z", "1280"])
            .arg(&input)
            .arg("--out")
            .arg(&cover)
            .output()
            .map_err(|e| e.to_string())?;
        if !rendered.status.success() || !cover.is_file() {
            return Err("Choose a readable, unlocked PDF.".into());
        }
        let mut layer = files::source(&cover, &files::read_file(&cover)?)?;
        if let Kind::Image { pdf, .. } = &mut layer.kind {
            *pdf = Some(format!("data:application/pdf;base64,{}", STANDARD.encode(bytes)).into());
        }
        Ok(layer)
    })();
    let _ = fs::remove_dir_all(&dir);
    result
}
#[cfg(not(target_os = "macos"))]
fn pdf(_: &[u8]) -> Result<Layer, String> {
    Err("PDF import is available on Mac, web and iOS.".into())
}

fn read_reference(path: &Path) -> Result<Reference, String> {
    let bytes = files::read_file(path)?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Reference");
    let is_pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let mut art = if is_pdf {
        if bytes.len() > MAX_PDF_BYTES || !bytes.starts_with(b"%PDF-") {
            return Err("Choose a PDF up to 20 MB.".into());
        }
        pdf(&bytes)?
    } else {
        files::source(path, &bytes)?
    };
    art.name = if is_pdf {
        format!("{name}.pdf")
    } else {
        name.to_string()
    };
    let mut doc = Document::new("Reference");
    doc.insert(1, art.clone())?;
    let lower = name.to_lowercase();
    Ok(Reference {
        artwork: art,
        logo: !is_pdf
            && ["logo", "wordmark", "logotype"]
                .iter()
                .any(|s| lower.contains(s)),
        pixels: thumbnail(&doc),
    })
}

impl Studio {
    pub fn browse_brand(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Add brand assets".into(),
            ..Default::default()
        }
        .filter(
            "Brand references",
            &["pdf", "png", "jpg", "jpeg", "webp", "svg"],
        );
        tx.open_files(options, |s: &mut Studio, result, _| match result {
            Ok(Some(paths)) => s.pick_brand_files(&paths),
            Err(e) => s.error = Some(e.to_string()),
            _ => {}
        });
    }
    pub fn pick_brand_files(&mut self, files: &[PathBuf]) {
        if self.library.picking || !self.library.accepts_images() {
            return;
        }
        if self.library.assets.len() + files.len() > 8 {
            self.error = Some("Choose up to eight files per brand.".into());
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let files = files.to_vec();
        let token = self.library.import_id;
        self.library.picking = true;
        let mut size = 0;
        let mut pdf_bytes = 0;
        for item in &self.library.assets {
            size += serde_json::to_vec(&item.artwork).map_or(0, |b| b.len());
            if let Kind::Image { pdf: Some(pdf), .. } = &item.artwork.kind {
                pdf_bytes += pdf.len();
            }
        }
        if let Err(e) = rune::task::spawn("Read brand assets", move || {
            let mut entries = vec![];
            let mut issue = None;
            for path in files {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                match read_reference(&path) {
                    Ok(item) => {
                        size += serde_json::to_vec(&item.artwork).map_or(0, |b| b.len());
                        if let Kind::Image { pdf: Some(pdf), .. } = &item.artwork.kind {
                            pdf_bytes += pdf.len();
                        }
                        if size > MAX_DOCUMENT_BYTES - 512_000
                            || pdf_bytes > MAX_PDF_BYTES.div_ceil(3) * 4 + 512
                        {
                            issue = Some(
                                "Use smaller files. PDFs may total up to 20 MB per import.".into(),
                            );
                            break;
                        }
                        entries.push(item);
                    }
                    Err(e) => {
                        issue = Some(format!("Couldn’t add {name}. {e}"));
                        break;
                    }
                }
            }
            handle.update(move |s: &mut Studio, _: &mut Tx| {
                if !s.library.accepts_images() || s.library.import_id != token {
                    return;
                }
                s.library.picking = false;
                s.library.assets.extend(entries);
                s.error = issue;
            });
        }) {
            self.error = Some(e.to_string());
            self.library.picking = false;
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn pdf_cover_and_full_source_are_portable() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/tests/fixtures/brand.pdf");
        let item = read_reference(&p).unwrap();
        assert!(item.pixels.is_some());
        let doc = canvas_core::brand::from_layers("Onda", vec![(item.artwork, false)], "").unwrap();
        let copy = Document::from_bytes(&doc.to_bytes().unwrap()).unwrap();
        let Kind::Image {
            pdf: Some(file), ..
        } = &copy.pages[0].children[0].kind
        else {
            panic!("missing source")
        };
        assert_eq!(
            STANDARD.decode(file.split_once(',').unwrap().1).unwrap(),
            files::read_file(&p).unwrap()
        );
    }
}

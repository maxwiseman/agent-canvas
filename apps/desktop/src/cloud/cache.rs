//! Disposable, session-scoped project media. The manifest always comes from
//! the authenticated API. A missing, evicted or damaged cache is a normal miss.
use super::network::{CHUNK, Result, digest};
use std::{
    fs::{self, File},
    io::Read,
    path::PathBuf,
    time::SystemTime,
};
use uuid::Uuid;

const MAX_BYTES: u64 = 256 * 1024 * 1024;
const MAX_FILES: usize = 2048;

pub(super) struct Cache(Option<PathBuf>);

impl Cache {
    #[cfg(test)]
    pub fn temporary() -> Self {
        Self(Some(std::env::temp_dir().join(Uuid::new_v4().to_string())))
    }
    pub fn for_session(token: &str) -> Self {
        let root = std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library/Caches/dev.agentcanvas.desktop/media-v1")
                .join(digest(token))
        });
        Self(root)
    }

    fn read(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.0.as_ref()?.join(key);
        let file = File::open(&path).ok()?;
        let mut bytes = Vec::new();
        (&file)
            .take(CHUNK as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > CHUNK {
            return None;
        }
        let _ = file.set_modified(SystemTime::now());
        Some(bytes)
    }
    fn put(&self, key: &str, data: &[u8]) {
        let Some(path) = &self.0 else { return };
        if data.len() > CHUNK {
            return;
        }
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if builder.create(path).is_ok() {
            let _ = crate::files::write_file(&path.join(key), data);
        }
    }

    pub fn chunk(&self, key: &str, fetch: impl FnOnce() -> Result<String>) -> Result<String> {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Bad image reference.".to_string().into());
        }
        if let Some(bytes) = self.read(key)
            && let Ok(part) = String::from_utf8(bytes)
            && digest(&part) == key
        {
            return Ok(part);
        }
        let part = fetch()?;
        if part.len() > CHUNK || digest(&part) != key {
            return Err("Image integrity check failed.".to_string().into());
        }
        self.uploaded(key, &part);
        Ok(part)
    }
    pub fn uploaded(&self, hash: &str, part: &str) {
        // Uploads have just been hashed by extract() and accepted by the API.
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            self.put(hash, part.as_bytes());
        }
    }

    pub fn preview(
        &self,
        project: Uuid,
        revision: u64,
        fetch: impl FnOnce() -> Result<Vec<u8>>,
    ) -> Result<Option<rune::Pixels>> {
        let key = format!("{project}-{revision}.jpg");
        if let Some(bytes) = self.read(&key) {
            if bytes.is_empty() {
                return Ok(None);
            }
            if let Ok(pixels) = crate::files::decode(&bytes) {
                return Ok(Some(pixels));
            }
        }
        let bytes = fetch()?;
        let pixels = if bytes.is_empty() {
            None
        } else {
            Some(crate::files::decode(&bytes)?)
        };
        self.put(&key, &bytes);
        Ok(pixels)
    }

    pub fn trim(&self) {
        self.trim_to(MAX_BYTES, MAX_FILES);
    }

    fn trim_to(&self, cap: u64, count: usize) {
        let Some(path) = &self.0 else { return };
        let Ok(files) = fs::read_dir(path) else {
            return;
        };
        let mut used = 0;
        let mut entries: Vec<_> = files
            .flatten()
            .filter_map(|file| {
                if file.file_name().to_string_lossy().starts_with('.') {
                    return None;
                }
                let meta = file.metadata().ok()?;
                if !meta.is_file() {
                    return None;
                }
                let modified = meta.modified().ok()?;
                used += meta.len();
                Some((modified, file.path(), meta.len()))
            })
            .collect();
        let mut left = entries.len();
        if used <= cap && left <= count {
            return;
        }
        entries.sort_unstable_by_key(|v| v.0);
        for (_, file, bytes) in entries {
            if used <= cap && left <= count {
                break;
            }
            if fs::remove_file(file).is_ok() {
                used -= bytes;
                left -= 1;
            }
        }
    }

    pub fn clear(&self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_dir_all(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_previews_and_chunks_survive_restart_but_not_corruption_or_eviction() {
        let path = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let cache = Cache(Some(path.clone()));
        let hash = digest("data");
        assert_eq!(cache.chunk(&hash, || Ok("data".into())).unwrap(), "data");
        assert!(cache.chunk("../bad", || panic!()).is_err());
        let cache = Cache(Some(path.clone()));
        assert_eq!(
            cache.chunk(&hash, || panic!("duplicate GET")).unwrap(),
            "data"
        );
        fs::write(path.join(&hash), "bad").unwrap();
        assert!(cache.chunk(&hash, || Ok("also wrong".into())).is_err());
        assert_eq!(cache.chunk(&hash, || Ok("data".into())).unwrap(), "data");
        let project = Uuid::new_v4();
        assert!(cache.preview(project, 1, || Ok(vec![])).unwrap().is_none());
        assert!(
            cache
                .preview(project, 1, || panic!("duplicate thumbnail"))
                .unwrap()
                .is_none()
        );
        assert!(cache.preview(project, 2, || Ok(vec![1])).is_err());
        cache.trim_to(0, 0);
        assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
        cache.clear();
        assert!(!path.exists());
        assert_ne!(Cache::for_session("alice").0, Cache::for_session("bob").0);
    }
}

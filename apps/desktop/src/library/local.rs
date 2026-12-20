use super::{Card, Source};
use crate::files::{read_file, write_file};
use canvas_core::Document;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct Store(PathBuf);

#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    opened: i64,
}

pub fn millis(time: SystemTime) -> i64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
impl Store {
    pub fn system() -> Result<Self, String> {
        let home = std::env::var_os("HOME").ok_or("Cannot find your home folder.")?;
        let path = PathBuf::from(home).join("Library/Application Support/Agent Canvas/Projects");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&path)
            .map_err(|_| "Cannot open the local project library.")?;
        Ok(Self(path))
    }
    fn index(&self) -> PathBuf {
        self.0.join("Opened.json")
    }
    fn entries(&self) -> Result<Vec<Entry>, String> {
        if !self.index().exists() {
            return Ok(Vec::new());
        }
        let bytes = read_file(&self.index())?;
        serde_json::from_slice(&bytes)
            .map_err(|_| "Couldn’t read the list of recently opened files.".into())
    }
    fn update(&self, path: &Path, opened: Option<i64>) -> Result<(), String> {
        let mut entries = self.entries()?;
        entries.retain(|e| e.path != path);
        if let Some(opened) = opened {
            entries.push(Entry {
                path: path.to_owned(),
                opened,
            });
        }
        write_file(
            &self.index(),
            &serde_json::to_vec(&entries).map_err(|e| e.to_string())?,
        )
    }
    pub fn remember(&self, path: &Path) -> Result<(), String> {
        self.update(path, Some(millis(SystemTime::now())))
    }
    pub fn create(&self, doc: &Document) -> Result<PathBuf, String> {
        let path = self.0.join(format!("{}.canvas", Uuid::new_v4()));
        write_file(&path, &doc.to_bytes()?)?;
        Ok(path)
    }
    fn managed(&self, path: &Path) -> bool {
        path.parent() == Some(self.0.as_path())
            && path.extension().is_some_and(|ext| ext == "canvas")
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|id| Uuid::parse_str(id).is_ok())
    }
    fn paths(&self) -> Result<Vec<Entry>, String> {
        let mut list = self.entries()?;
        for file in fs::read_dir(&self.0).map_err(|e| e.to_string())?.flatten() {
            let path = file.path();
            if self.managed(&path) && !list.iter().any(|e| e.path == path) {
                list.push(Entry { path, opened: 0 });
            }
        }
        list.sort_by_key(|e| std::cmp::Reverse(e.opened));
        Ok(list)
    }
    pub(super) fn load(&self, mut send: impl FnMut(Card) -> bool) -> Result<(), String> {
        for Entry { path, opened } in self.paths()? {
            let Ok(stamp) = stamp(&path) else {
                continue;
            };
            let doc = read_file(&path).and_then(|b| Document::from_bytes(&b)).ok();
            let name = doc.as_ref().map_or_else(
                || {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                },
                |d| d.name.clone(),
            );
            let card = Card {
                source: Source::Local {
                    managed: self.managed(&path),
                    path,
                    stamp,
                },
                name,
                opened,
                updated: millis(stamp),
                pixels: doc.as_ref().and_then(super::thumbnail),
            };
            if !send(card) {
                break;
            }
        }
        Ok(())
    }
    pub fn edit(
        &self,
        path: &Path,
        seen: SystemTime,
        action: super::Action,
        name: &str,
    ) -> Result<(), String> {
        if stamp(path)? != seen {
            return Err("The file has changed. Refresh before trying again.".into());
        }
        match action {
            super::Action::Delete => {
                if self.managed(path) {
                    fs::remove_file(path).map_err(|e| e.to_string())?;
                }
                self.update(path, None)?;
            }
            super::Action::Rename | super::Action::Duplicate => {
                let mut doc = Document::from_bytes(&read_file(path)?)?;
                doc.name = name.to_owned();
                if action == super::Action::Duplicate {
                    self.create(&doc)?;
                } else {
                    let bytes = doc.to_bytes()?;
                    if stamp(path)? != seen {
                        return Err("The file has changed. Refresh before trying again.".into());
                    }
                    write_file(path, &bytes)?;
                }
            }
        }
        Ok(())
    }
}

fn stamp(path: &Path) -> Result<SystemTime, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Choose a regular canvas file.".into());
    }
    meta.modified().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Action;
    #[test]
    fn recents_survive_relaunch_and_removing_a_file_outside_the_library_is_safe() {
        let temp = std::env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&temp).unwrap();
        let store = Store(temp.clone());
        let doc = Document::new("Early");
        let path = store.create(&doc).unwrap();
        let outside = temp.join("user-owned.canvas");
        write_file(&outside, &doc.to_bytes().unwrap()).unwrap();
        store.remember(&outside).unwrap();
        store.remember(&path).unwrap();
        store.remember(&path).unwrap();
        assert_eq!(Store(temp.clone()).paths().unwrap().len(), 2);
        let old = stamp(&path).unwrap();
        assert!(
            store
                .edit(&path, SystemTime::UNIX_EPOCH, Action::Delete, "")
                .is_err()
        );
        store.edit(&path, old, Action::Rename, "Latest").unwrap();
        assert_eq!(
            Document::from_bytes(&read_file(&path).unwrap())
                .unwrap()
                .name,
            "Latest"
        );
        store
            .edit(&outside, stamp(&outside).unwrap(), Action::Delete, "")
            .unwrap();
        assert!(outside.exists());
        store
            .edit(&path, stamp(&path).unwrap(), Action::Duplicate, "Copy")
            .unwrap();
        store
            .edit(&path, stamp(&path).unwrap(), Action::Delete, "")
            .unwrap();
        assert_eq!(store.paths().unwrap().len(), 1);
        fs::remove_dir_all(temp).unwrap();
    }
}

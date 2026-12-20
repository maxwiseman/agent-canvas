use super::{Cloud, Job, Studio};
use crate::{
    files::decode,
    library::{Action, Card, Source},
};
use std::sync::Arc;
use uuid::Uuid;

impl Cloud {
    pub fn email(&self) -> Option<&str> {
        self.session.as_ref().map(|s| s.email.as_str())
    }
    pub fn busy(&self) -> bool {
        self.busy.is_some()
    }
    pub fn home_error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

fn time(value: Option<String>) -> i64 {
    value
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
        .map_or(0, |t| t.timestamp_millis())
}

impl Studio {
    pub(super) fn record_cloud_open(&self, id: String) {
        if let Some(login) = self.cloud.session.clone() {
            let _ = rune::task::spawn("Record opened project", move || {
                let _ = login.opened(&id);
            });
        }
    }
    pub fn refresh_cloud_cards(&mut self) {
        let (Some(session), Some(handle)) = (self.cloud.session.clone(), self.handle.clone())
        else {
            return;
        };
        self.library.cloud_ticket = Arc::new(());
        let ticket = Arc::downgrade(&self.library.cloud_ticket);
        self.library.fetching = true;
        self.cloud.error = None;
        if let Err(e) = rune::task::spawn("Cloud project previews", move || {
            let heads = session.list();
            let mut previews = vec![];
            let cards = heads.map(|heads| {
                heads
                    .into_iter()
                    .filter_map(|p| {
                        let id = Uuid::parse_str(&p.id).ok()?;
                        previews.push(id);
                        Some(Card {
                            source: Source::Cloud {
                                id,
                                revision: p.revision,
                            },
                            name: p.name,
                            opened: time(p.opened_at),
                            updated: time(p.updated_at),
                            pixels: None,
                        })
                    })
                    .collect::<Vec<_>>()
            });
            let marker = ticket.clone();
            handle.update(move |s: &mut Studio, _: &mut rune::Tx| {
                if marker.upgrade().is_none() {
                    return;
                }
                s.library.fetching = false;
                match cards {
                    Ok(mut cards) => {
                        for card in &mut cards {
                            card.pixels = s
                                .library
                                .cloud
                                .iter()
                                .find(|old| old.source == card.source)
                                .and_then(|o| o.pixels.clone());
                        }
                        s.library.cloud = cards;
                    }
                    Err(f) => {
                        if f.status == 401 {
                            s.cloud.session = None;
                            s.library.clear_cloud();
                        }
                        s.cloud.error = Some(f.message);
                    }
                }
            });
            for id in previews {
                if ticket.upgrade().is_none() {
                    break;
                }
                let Some(pixels) = session
                    .thumbnail(id)
                    .ok()
                    .and_then(|bytes| decode(&bytes).ok())
                else {
                    continue;
                };
                let marker = ticket.clone();
                handle.update(move |s: &mut Studio, _: &mut rune::Tx| {
                    if marker.upgrade().is_some()
                        && let Some(card) =
                            s.library.cloud.iter_mut().find(
                                |c| matches!(c.source,Source::Cloud{id:other,..} if other==id),
                            )
                    {
                        card.pixels = Some(pixels);
                    }
                });
            }
        }) {
            self.library.fetching = false;
            self.cloud.error = Some(e.to_string());
        }
    }

    pub fn manage_cloud(&mut self, id: Uuid, revision: u64, action: Action, name: String) {
        let Some(login) = self.cloud.session.clone() else {
            return;
        };
        self.job(
            Job::List,
            move || login.manage(id, revision, action, name),
            |s, res, tx| {
                s.refresh_cloud_cards();
                if let Err(f) = res {
                    s.error = Some(f.message);
                }
                s.library.dismiss();
                tx.blur();
            },
        );
    }
}

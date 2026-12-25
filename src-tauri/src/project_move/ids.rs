//! The ids of the streams and the runs of a copy (PMV-FR-VTYE).
//!
//! The store of one computer holds the streams and the runs of all its projects by
//! their id. A second copy of one project on a computer therefore gets ids of its
//! own. A record on its way has the first ids, so both sides still know what is
//! the same.

use std::collections::BTreeMap;

use super::records::{Contents, Shelves};
use super::{Ground, MoveError};
use crate::graduation::StoreBase;
use crate::streams::StreamStore;

pub(super) const FILE: &str = "ids.json";

/// The first id of a stream or a run, and its id on this computer.
#[derive(Clone, Default)]
pub struct Ids(BTreeMap<String, String>);

impl Ids {
    pub fn of(ground: &Ground) -> Self {
        let bytes = ground.fs.read_bytes(Shelves::folder_of(ground).join(FILE));
        Self(bytes.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn swap(&self, text: &str, back: bool) -> String {
        // An id is long and random, so its text means nothing else.
        self.0.iter().fold(text.to_string(), |text, (first, own)| match back {
            true => text.replace(own.as_str(), first),
            false => text.replace(first.as_str(), own),
        })
    }

    pub fn here(&self, text: &str) -> String {
        self.swap(text, false)
    }

    pub fn first(&self, text: &str) -> String {
        self.swap(text, true)
    }

    fn bytes(&self, bytes: Vec<u8>, back: bool) -> Vec<u8> {
        if self.is_empty() {
            return bytes;
        }
        match String::from_utf8(bytes) {
            Ok(text) => self.swap(&text, back).into_bytes(),
            Err(error) => error.into_bytes(),
        }
    }

    pub fn here_in(&self, bytes: Vec<u8>) -> Vec<u8> {
        self.bytes(bytes, false)
    }

    pub fn first_in(&self, bytes: Vec<u8>) -> Vec<u8> {
        self.bytes(bytes, true)
    }

    /// Give an id of its own to each stream and run whose id another project of
    /// this computer has.
    pub fn settle(ground: &Ground, contents: &Contents) -> Result<Self, MoveError> {
        let mut ids = Self::of(ground);
        let (key, before) = (ground.key(), ids.0.len());
        let owner = |path: std::path::PathBuf| -> Option<String> {
            let record: toml::Table = ground.fs.read_toml(path).ok()?;
            Some(record.get("projectKey")?.as_str()?.to_string())
        };
        let is_other = |path| owner(path).is_some_and(|owner| owner != key);
        let (streams, runs) =
            (StreamStore::new(ground.short.clone()), StoreBase::new(ground.short.clone()));
        for stream in &contents.streams {
            if !ids.0.contains_key(&stream.id) && is_other(streams.record(&stream.id)) {
                ids.0.insert(stream.id.clone(), crate::streams::fresh_id());
            }
        }
        for run in &contents.queue.runs {
            if !ids.0.contains_key(&run.run_id) && is_other(runs.record(&run.run_id)) {
                ids.0.insert(run.run_id.clone(), crate::graduation::new_run_id());
            }
        }
        if ids.0.len() > before {
            let text = serde_json::to_vec(&ids.0).map_err(|_| MoveError::damaged())?;
            ground.fs.write_bytes_atomic(Shelves::folder_of(ground).join(FILE), &text)?;
        }
        Ok(ids)
    }
}

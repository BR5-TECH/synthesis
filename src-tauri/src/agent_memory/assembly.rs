//! The one place that selects the adapters of the memory (MEM-FR-BHBA). A new
//! store is one more arm of [`MemoryHost::open`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tauri::{AppHandle, Manager, Runtime};

use super::core::{Adapters, AgentMemory};
use super::in_memory::InMemoryStore;
use super::ports::{MemoryReviewer, MemoryStore};
use super::sources::{NoSources, ProjectSources};
use super::sqlite::{Embedder, SqliteStore, FILE};
use super::StoreChoice;
use crate::agent_conversations::OwnedRoots;
use crate::embeddings::EmbeddingsService;
use crate::global_settings::{GlobalSettingsStore, MemorySettings};
use crate::logging::LogSink;
use crate::project_scope::ProjectStores;

/// What selects the stores of this process. Managed by the application. Where it is absent, there is no memory.
#[derive(Default)]
pub struct MemoryHost {
    /// Test support: a store other than the one of the process.
    choice: Option<StoreChoice>,
    /// Test support: the folder of the author file.
    author_dir: Option<PathBuf>,
    /// One change at a time (`Adapters::writes`).
    writes: Arc<Mutex<()>>,
    /// The `in_memory` stores, which live as long as the process.
    in_memory: Mutex<HashMap<PathBuf, Arc<InMemoryStore>>>,
}

impl MemoryHost {
    #[cfg(test)]
    pub fn for_test(choice: StoreChoice, author_dir: &Path) -> MemoryHost {
        MemoryHost {
            choice: Some(choice),
            author_dir: Some(author_dir.into()),
            writes: Arc::default(),
            in_memory: Mutex::default(),
        }
    }

    fn choice(&self) -> StoreChoice {
        self.choice.unwrap_or_else(super::chosen_store)
    }

    /// The store of the folder `dir`. A file is opened for each use, because a
    /// project move can put another file in its place.
    fn store(
        &self,
        dir: &Path,
        embedder: Option<Arc<dyn Embedder>>,
    ) -> Result<Arc<dyn MemoryStore>, String> {
        match self.choice() {
            StoreChoice::Sqlite => Ok(Arc::new(SqliteStore::open(&dir.join(FILE), embedder)?)),
            StoreChoice::InMemory => {
                let mut kept = self.in_memory.lock().unwrap_or_else(PoisonError::into_inner);
                Ok(Arc::clone(kept.entry(dir.to_path_buf()).or_default()) as Arc<dyn MemoryStore>)
            }
            StoreChoice::Off => Err("memory is off".into()),
        }
    }
}

/// MEM-FR-YZAK: the embeddings of the open project, as the vectors of a store.
struct ProjectEmbedder<R: Runtime>(AppHandle<R>);

impl<R: Runtime> Embedder for ProjectEmbedder<R> {
    fn model(&self) -> Option<String> {
        self.0.try_project_store::<EmbeddingsService>()?.working_model()
    }

    fn query(&self, text: &str) -> Option<Vec<f32>> {
        self.0.try_project_store::<EmbeddingsService>()?.embed_query(text).ok()
    }

    fn passages(&self, texts: &[String]) -> Option<Vec<Vec<f32>>> {
        self.0.try_project_store::<EmbeddingsService>()?.embed_batch(texts).ok()
    }
}

fn settings_of<R: Runtime>(app: &AppHandle<R>) -> MemorySettings {
    let store = app.try_state::<GlobalSettingsStore>();
    store.and_then(|store| store.load_memory_settings().ok()).unwrap_or_default()
}

/// MEM-FR-YAMG: whether memory is on. It opens no store.
pub fn is_on<R: Runtime>(app: &AppHandle<R>) -> bool {
    let host = app.try_state::<MemoryHost>();
    host.is_some_and(|host| host.choice() != StoreChoice::Off) && settings_of(app).enabled
}

/// The memory as the running code uses it: of the project with these roots, or
/// of the author alone where no project is open.
pub fn memory_of<R: Runtime>(app: &AppHandle<R>, roots: Option<&OwnedRoots>) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    match is_on(app) {
        true => authors_memory(app, roots),
        false => AgentMemory::off(),
    }
}

/// [`memory_of`] for what the author does with the entries. The author can read
/// and erase them also while Gerald does not use them (MEM-FR-YAMG).
pub fn authors_memory<R: Runtime>(app: &AppHandle<R>, roots: Option<&OwnedRoots>) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    assembled(app, roots, None)
}

/// [`memory_of`] for the review of one discussion. `factory_discussion` is its
/// id where the review counts in the spend of the project (MEM-FR-KWVT).
pub fn memory_for_review<R: Runtime>(
    app: &AppHandle<R>,
    roots: &OwnedRoots,
    factory_discussion: Option<String>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    if !is_on(app) {
        return AgentMemory::off();
    }
    let reviewer = || crate::agent_conversations::memory_reviewer(app.clone(), factory_discussion);
    assembled(app, Some(roots), settings_of(app).review.then(reviewer))
}

fn assembled<R: Runtime>(
    app: &AppHandle<R>,
    roots: Option<&OwnedRoots>,
    reviewer: Option<Arc<dyn MemoryReviewer>>,
) -> AgentMemory
where
    AppHandle<R>: LogSink + Clone + Send + Sync + 'static,
{
    let Some(host) = app.try_state::<MemoryHost>() else { return AgentMemory::off() };
    if host.choice() == StoreChoice::Off {
        return AgentMemory::off();
    }
    let embedder = || Some(Arc::new(ProjectEmbedder(app.clone())) as Arc<dyn Embedder>);
    let author = match &host.author_dir {
        Some(dir) => Ok(dir.clone()),
        None => crate::fs::app_data_dir().map_err(|e| e.to_string()),
    };
    let author = author.and_then(|dir| host.store(&dir, embedder()));
    let project = match roots {
        Some(roots) => host.store(roots.store.path(), embedder()),
        None => Err("no project is open".into()),
    };
    AgentMemory::new(Adapters {
        author,
        project,
        sources: match roots {
            Some(roots) => Arc::new(ProjectSources { app: app.clone(), roots: roots.clone() }),
            None => Arc::new(NoSources),
        },
        reviewer,
        clock: Arc::new(now_seconds),
        writes: Arc::clone(&host.writes),
    })
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

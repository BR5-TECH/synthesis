//! The discussion of each thread (AGS-FR-AUJY to AGS-FR-RSBW).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::super::{Desk, Place};
use super::input::{RunInput, PERMANENT};
use crate::comments::Discussion;

/// The project, the thread, and the surface.
type Key = (String, String, Place);

/// AGS-FR-FEZP: the discussions of the threads that a client named.
#[derive(Default)]
pub struct Threads(Mutex<HashMap<Key, String>>);

/// Where a run works.
#[derive(Clone, Debug)]
pub struct Ground {
    pub project: String,
    pub place: Place,
    /// `None` where the first message opens it.
    pub discussion: Option<Discussion>,
}

impl Threads {
    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<Key, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn keep(&self, thread: &str, ground: &Ground, discussion_id: &str) {
        let key = (ground.project.clone(), thread.to_string(), ground.place.clone());
        self.held().insert(key, discussion_id.to_string());
    }

    /// Where the run of `input` works. It reads files. The error is a sentence for
    /// the client.
    pub fn ground(&self, desk: &dyn Desk, input: &RunInput) -> Result<Ground, String> {
        let project = match &input.project {
            Some(path) if std::path::Path::new(path).is_absolute() => desk.open_project(path)?,
            Some(_) => return Err("`state.project` must be an absolute path.".into()),
            None => desk.only_project()?,
        };
        let thread = &input.thread_id;
        if thread == PERMANENT {
            let discussion = Some(desk.dashboard(&project)?);
            return Ok(Ground { project, place: Place::Floor, discussion });
        }
        if let Some(found) = desk.discussion(&project, thread) {
            return Ok(Ground { project, place: Place::Project, discussion: Some(found) });
        }
        let place = match input.surface.as_deref() {
            None => Place::Project,
            Some(wanted) => {
                let mut places = desk.places(&project).into_iter().map(|(place, _)| place);
                places
                    .find(|place| place.value() == wanted)
                    .ok_or("`state.surface` names no surface of the project.")?
            }
        };
        let kept = self.held().get(&(project.clone(), thread.clone(), place.clone())).cloned();
        let discussion = kept.and_then(|id| desk.discussion(&project, &id));
        Ok(Ground { project, place, discussion })
    }
}

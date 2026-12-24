//! The vendor sign-ins: the one that waits for its provider, and those of the
//! saved providers (AWP-FR-GDXT, AWP-FR-WXNB). An adapter is made again for
//! each call, so what a login holds in memory is here.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio_util::sync::CancellationToken;

use super::aws::login::Login;

#[derive(Default)]
pub struct SignIns {
    saved: Mutex<HashMap<String, Arc<Login>>>,
    pending: Mutex<Option<(String, Arc<Login>)>>,
    waiting: Mutex<CancellationToken>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SignIns {
    /// AWP-FR-GDXT: end the sign-in that waits, and give the end signal of a
    /// new one.
    pub fn begin(&self) -> CancellationToken {
        let next = CancellationToken::new();
        std::mem::replace(&mut *lock(&self.waiting), next.clone()).cancel();
        next
    }

    pub fn cancel(&self) {
        lock(&self.waiting).cancel();
    }

    /// Hold a completed sign-in until the save of its provider. Gives its id.
    pub fn hold(&self, login: Arc<Login>) -> String {
        let id = crate::notes::new_note_id();
        *lock(&self.pending) = Some((id.clone(), login));
        id
    }

    pub fn held(&self, id: &str) -> Option<Arc<Login>> {
        lock(&self.pending).as_ref().filter(|(held, _)| held == id).map(|(_, login)| login.clone())
    }

    /// The login of a saved provider, which `open` reads where it is not here.
    /// The read can wait for the keychain, so it holds no lock.
    pub fn of<E>(
        &self,
        provider: &str,
        open: impl FnOnce() -> Result<Login, E>,
    ) -> Result<Arc<Login>, E> {
        if let Some(login) = self.saved(provider) {
            return Ok(login);
        }
        let login = Arc::new(open()?);
        Ok(lock(&self.saved).entry(provider.to_string()).or_insert(login).clone())
    }

    pub fn saved(&self, provider: &str) -> Option<Arc<Login>> {
        lock(&self.saved).get(provider).cloned()
    }

    /// The provider uses this login from now. Gives the one before it.
    pub fn put(&self, provider: &str, login: Arc<Login>) -> Option<Arc<Login>> {
        let mut pending = lock(&self.pending);
        if pending.as_ref().is_some_and(|(_, held)| Arc::ptr_eq(held, &login)) {
            *pending = None;
        }
        lock(&self.saved).insert(provider.to_string(), login)
    }

    pub fn drop_provider(&self, provider: &str) -> Option<Arc<Login>> {
        lock(&self.saved).remove(provider)
    }

    /// AWP-FR-QVEK: whether the vendor refused the login of this provider.
    pub fn is_refused(&self, provider: &str) -> bool {
        lock(&self.saved).get(provider).is_some_and(|login| login.is_refused())
    }
}

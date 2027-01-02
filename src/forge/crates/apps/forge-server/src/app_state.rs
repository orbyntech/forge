//! [`AppState`]: the shared handle to [`Services`] that every handler gets.

use std::sync::{Arc, Weak};

use crate::state::Services;

/// [`Services`] behind a trait object, so the compiler sees at once that
/// the handle is `Send` and `Sync` (D-307). With a plain `Arc<Services>` it
/// walked every type in the server to prove that, again for each step of
/// each route: more than half the build time of this crate.
type Shared = dyn AsRef<Services> + Send + Sync;

/// The state of the HTTP API. Cheap to clone; dereferences to [`Services`].
#[derive(Clone)]
pub struct AppState(Arc<Shared>);

/// An [`AppState`] that does not keep the services alive.
#[derive(Clone)]
pub struct WeakAppState(Weak<Shared>);

impl AppState {
    #[must_use]
    pub fn new(services: Services) -> Self {
        Self(Arc::new(services))
    }

    #[must_use]
    pub fn downgrade(&self) -> WeakAppState {
        WeakAppState(Arc::downgrade(&self.0))
    }
}

impl WeakAppState {
    /// `None` once the server has stopped.
    #[must_use]
    pub fn upgrade(&self) -> Option<AppState> {
        self.0.upgrade().map(AppState)
    }
}

impl std::ops::Deref for AppState {
    type Target = Services;

    fn deref(&self) -> &Services {
        (*self.0).as_ref()
    }
}

impl AsRef<Services> for Services {
    fn as_ref(&self) -> &Services {
        self
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for WeakAppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WeakAppState").finish_non_exhaustive()
    }
}

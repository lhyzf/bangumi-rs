//! Shared handle to the application service.

use bangumi_app::BgmService;
use std::sync::Arc;

/// Cheap-to-clone handle used by the UI state and background jobs.
#[derive(Clone)]
pub struct ServiceHandle(pub Arc<BgmService>);

impl ServiceHandle {
    pub fn new(service: BgmService) -> Self {
        Self(Arc::new(service))
    }

    /// Read a derived value from the service (token, cache, settings).
    pub fn read<T>(&self, f: impl FnOnce(&BgmService) -> T) -> T {
        f(&self.0)
    }

    pub fn service(&self) -> Arc<BgmService> {
        self.0.clone()
    }
}

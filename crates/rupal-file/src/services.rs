//! Services of `core.services.yml`: `stream_wrapper_manager`, `file_system`.

use crate::file_system::FileSystem;
use crate::stream_wrapper::StreamWrapperManager;
use rupal_kernel::SettingsService;
use rupal_service::{Inject, declare_service, service};

declare_service! {
    /// `stream_wrapper_manager`
    pub struct StreamWrapperManagerService: "stream_wrapper_manager" => StreamWrapperManager;
}

declare_service! {
    /// `file_system`
    pub struct FileSystemService: "file_system" => FileSystem;
}

/// The Drupal root: the working directory of the process (PHP `chdir()`s to
/// the Drupal root in `index.php`).
fn app_root() -> std::path::PathBuf {
    std::env::current_dir().unwrap_or_default()
}

/// `stream_wrapper_manager` with the core wrappers of the settings.
#[service(StreamWrapperManagerService, module = "core")]
fn stream_wrapper_manager(settings: Inject<SettingsService>) -> StreamWrapperManager {
    StreamWrapperManager::from_settings(&settings, app_root())
}

/// `file_system`.
#[service(FileSystemService, module = "core")]
fn file_system(
    wrappers: Inject<StreamWrapperManagerService>,
    settings: Inject<SettingsService>,
) -> FileSystem {
    FileSystem::new(wrappers.0, &settings)
}

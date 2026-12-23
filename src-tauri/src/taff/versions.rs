use super::root;
use crate::platform::open_with_default_app;
use crate::*;
use claakecode_taff::documents;
use claakecode_taff::versions::{self, Version};

/// Before and after every answer. The answer goes on when it fails.
pub(crate) async fn keep(workspace: &Path) {
    let Ok(root) = root() else { return };
    let workspace = workspace.to_path_buf();
    if !super::is_space(&workspace) {
        return;
    }
    let kept = tokio::task::spawn_blocking(move || versions::keep(&root, &workspace)).await;
    if let Ok(Err(err)) = kept {
        tracing::warn!(error = format!("{err:#}"), "a version of a creation was not kept");
    }
}

#[tauri::command]
pub(crate) async fn taff_versions(space: String, path: String) -> std::result::Result<Vec<Version>, String> {
    versions::list(&root()?, Path::new(&space), &path).map_err(error_to_string)
}

#[tauri::command]
pub(crate) async fn taff_restore_version(space: String, path: String, at_ms: u64) -> std::result::Result<(), String> {
    versions::restore(&root()?, Path::new(&space), &path, at_ms).map_err(error_to_string)
}

/// Opens a copy: the version itself does not change.
#[tauri::command]
pub(crate) async fn taff_open_version(space: String, path: String, at_ms: u64) -> std::result::Result<(), String> {
    let folder = std::env::temp_dir().join("claake-versions");
    let copy = versions::copy_to(&root()?, Path::new(&space), &path, at_ms, &folder).map_err(error_to_string)?;
    if !documents::can_open(&copy) {
        return Err("this file cannot be opened from here".to_string());
    }
    open_with_default_app(&copy).map_err(error_to_string)
}

use super::root;
use crate::*;
use claakecode_taff::spaces::{self, Kind, Project};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TaffHome {
    free_path: PathBuf,
    research_path: PathBuf,
    companion_path: PathBuf,
    projects: Vec<Project>,
}

#[tauri::command]
pub(crate) async fn taff_home() -> std::result::Result<TaffHome, String> {
    // The first time takes up to a minute: over before the first command, in most cases.
    std::thread::spawn(claakecode_app::bundled_python::prepare);
    let root = root()?;
    Ok(TaffHome {
        free_path: spaces::free_space(&root).map_err(error_to_string)?,
        research_path: spaces::research_space(&root).map_err(error_to_string)?,
        companion_path: spaces::companion_space(&root).map_err(error_to_string)?,
        projects: spaces::list(&root).map_err(error_to_string)?,
    })
}

#[tauri::command]
pub(crate) async fn taff_create_project(
    kind: Kind,
    name: String,
    goal: String,
) -> std::result::Result<Project, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    spaces::create_kind(&root()?, kind, &name, &goal, now).map_err(error_to_string)
}

/// A first project with documents of this job (the id of its pack of methods).
#[tauri::command]
pub(crate) async fn taff_create_example(job: String, lang: String) -> std::result::Result<Project, String> {
    claakecode_taff::examples::create(&root()?, &job, &lang, super::now_ms()).map_err(error_to_string)
}

#[tauri::command]
pub(crate) async fn taff_rename_project(id: String, name: String) -> std::result::Result<Project, String> {
    spaces::rename(&root()?, &id, &name).map_err(error_to_string)
}

#[tauri::command]
pub(crate) async fn taff_archive_project(id: String) -> std::result::Result<(), String> {
    spaces::archive(&root()?, &id).map_err(error_to_string)
}

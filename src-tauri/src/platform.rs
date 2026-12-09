#[cfg(not(target_os = "windows"))]
use crate::i18n::tr;
use crate::*;

use tauri::{
    menu::{AboutMetadata, Menu, MenuItemBuilder, PredefinedMenuItem, Submenu, SubmenuBuilder},
    Runtime,
};

pub(super) fn error_to_string(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(not(target_os = "windows"))]
pub(super) fn install_desktop_menu(app: &AppHandle) -> Result<()> {
    let menu = build_desktop_menu(app)?;
    app.set_menu(menu)?;
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn build_desktop_menu<R: Runtime>(app: &AppHandle<R>) -> Result<Menu<R>> {
    let pkg_info = app.package_info();
    let config = app.config();
    let about_metadata = AboutMetadata {
        name: Some(pkg_info.name.clone()),
        version: Some(pkg_info.version.to_string()),
        copyright: config.bundle.copyright.clone(),
        authors: config
            .bundle
            .publisher
            .clone()
            .map(|publisher| vec![publisher]),
        ..Default::default()
    };

    let close_tab_item =
        MenuItemBuilder::with_id(CLOSE_ACTIVE_TAB_MENU_ID, tr("Fermer l’onglet", "Close Tab"))
            .accelerator("CmdOrCtrl+W")
            .build(app)?;
    let new_window_item =
        MenuItemBuilder::with_id(NEW_WINDOW_MENU_ID, tr("Nouvelle fenêtre", "New Window"))
            .accelerator("CmdOrCtrl+Shift+N")
            .build(app)?;

    let file_menu = SubmenuBuilder::new(app, tr("Fichier", "File"))
        .item(&close_tab_item)
        .item(&new_window_item)
        .build()?;
    let french = crate::i18n::french();
    let label_fr = |text: &'static str| french.then_some(text);
    let edit_menu = SubmenuBuilder::new(app, tr("Édition", "Edit"))
        .item(&PredefinedMenuItem::undo(app, label_fr("Annuler"))?)
        .item(&PredefinedMenuItem::redo(app, label_fr("Rétablir"))?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, label_fr("Couper"))?)
        .item(&PredefinedMenuItem::copy(app, label_fr("Copier"))?)
        .item(&PredefinedMenuItem::paste(app, label_fr("Coller"))?)
        .item(&PredefinedMenuItem::select_all(app, label_fr("Tout sélectionner"))?)
        .build()?;
    let terminal_menu = SubmenuBuilder::new(app, tr("Terminal", "Terminal"))
        .text(
            TERMINAL_OPEN_MENU_ID,
            tr("Ouvrir le terminal", "Open Terminal"),
        )
        .build()?;

    #[cfg(target_os = "macos")]
    {
        let about_label = french.then(|| format!("À propos de {}", pkg_info.name));
        let hide_label = french.then(|| format!("Masquer {}", pkg_info.name));
        let quit_label = french.then(|| format!("Quitter {}", pkg_info.name));
        let app_menu = Submenu::with_items(
            app,
            pkg_info.name.clone(),
            true,
            &[
                &PredefinedMenuItem::about(app, about_label.as_deref(), Some(about_metadata))?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::services(app, None)?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::hide(app, hide_label.as_deref())?,
                &PredefinedMenuItem::hide_others(app, label_fr("Masquer les autres"))?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::quit(app, quit_label.as_deref())?,
            ],
        )?;
        let view_menu = SubmenuBuilder::new(app, tr("Présentation", "View"))
            .item(&PredefinedMenuItem::fullscreen(app, label_fr("Basculer en plein écran"))?)
            .build()?;
        let window_menu = Submenu::with_id_and_items(
            app,
            tauri::menu::WINDOW_SUBMENU_ID,
            tr("Fenêtre", "Window"),
            true,
            &[
                &PredefinedMenuItem::minimize(app, label_fr("Réduire"))?,
                &PredefinedMenuItem::maximize(app, label_fr("Zoom"))?,
                &PredefinedMenuItem::separator(app)?,
            ],
        )?;
        let help_menu = Submenu::with_id_and_items(
            app,
            tauri::menu::HELP_SUBMENU_ID,
            tr("Aide", "Help"),
            true,
            &[],
        )?;
        return Menu::with_items(
            app,
            &[
                &app_menu,
                &file_menu,
                &edit_menu,
                &view_menu,
                &window_menu,
                &terminal_menu,
                &help_menu,
            ],
        )
        .map_err(Into::into);
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = about_metadata;
        return Menu::with_items(app, &[&file_menu, &edit_menu, &terminal_menu])
            .map_err(Into::into);
    }
}

pub(super) fn create_new_window(app: &AppHandle) -> Result<()> {
    let label = next_window_label(app);
    let mut builder =
        WebviewWindowBuilder::new(app, label, WebviewUrl::App(PathBuf::from(NEW_WINDOW_URL)))
            .title("Claake Code")
            .inner_size(1500.0, 940.0)
            .min_inner_size(1100.0, 720.0)
            .resizable(true)
            .center();

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(tauri::LogicalPosition::new(14.0, 18.0));
    }

    #[cfg(target_os = "windows")]
    {
        builder = builder.decorations(false);
    }

    let window = builder.build().context("unable to create new window")?;
    #[cfg(target_os = "linux")]
    super::dictation::allow_microphone(&window);
    let _ = window.set_focus();
    Ok(())
}

pub(super) fn create_new_window_detached(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(err) = create_new_window(&app) {
            tracing::warn!(%err, "unable to create new window");
        }
    });
}

#[cfg(target_os = "macos")]
pub(super) fn focus_existing_window(app: &AppHandle) -> bool {
    let mut windows = app.webview_windows();
    let window = windows
        .remove("main")
        .or_else(|| windows.into_values().next());

    if let Some(window) = window {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return true;
    }

    false
}

/// Set the window title to the workspace folder name. Falls back to the
/// product name when `folder_name` is empty so the macOS Dock window list
/// never shows a blank entry.
pub(super) fn apply_window_title(window: &tauri::WebviewWindow, folder_name: &str) {
    let trimmed = folder_name.trim();
    let title = if trimmed.is_empty() {
        "Claake Code"
    } else {
        trimmed
    };
    if let Err(err) = window.set_title(title) {
        tracing::warn!(%err, label = %window.label(), "unable to update window title");
    }
}

pub(super) fn next_window_label(app: &AppHandle) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();

    for index in 0..1000 {
        let label = format!("{NEW_WINDOW_LABEL_PREFIX}-{millis}-{index}");
        if app.get_webview_window(&label).is_none() {
            return label;
        }
    }

    format!("{NEW_WINDOW_LABEL_PREFIX}-{millis}-fallback")
}

#[cfg(target_os = "macos")]
pub(super) fn install_macos_dock_menu(app: &AppHandle) {
    let _ = MACOS_APP_HANDLE.set(app.clone());

    let Some(mtm) = MainThreadMarker::new() else {
        tracing::warn!("unable to install macOS dock menu outside main thread");
        return;
    };

    let ns_app = NSApplication::sharedApplication(mtm);
    let delegate: *mut AnyObject = unsafe { objc2::msg_send![&*ns_app, delegate] };
    if delegate.is_null() {
        tracing::warn!("unable to install macOS dock menu without app delegate");
        return;
    }

    let delegate_class = unsafe { &*delegate }.class() as *const AnyClass as *mut AnyClass;
    unsafe {
        let dock_menu_imp = std::mem::transmute::<
            unsafe extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> *mut AnyObject,
            Imp,
        >(macos_application_dock_menu);
        let new_window_imp = std::mem::transmute::<
            unsafe extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject),
            Imp,
        >(macos_new_window_from_dock);

        let _ = class_addMethod(
            delegate_class,
            objc2::sel!(applicationDockMenu:),
            dock_menu_imp,
            c"@@:@".as_ptr().cast(),
        );
        let _ = class_addMethod(
            delegate_class,
            objc2::sel!(claakecodeNewWindowFromDock:),
            new_window_imp,
            c"v@:@".as_ptr().cast(),
        );
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C-unwind" fn macos_application_dock_menu(
    target: &AnyObject,
    _cmd: Sel,
    _sender: *mut AnyObject,
) -> *mut AnyObject {
    let Some(mtm) = MainThreadMarker::new() else {
        return std::ptr::null_mut();
    };

    let menu_title = NSString::from_str("Claake Code");
    let item_title = NSString::from_str(tr("Nouvelle fenêtre", "New Window"));
    let empty_key = NSString::new();
    let menu = NSMenu::initWithTitle(mtm.alloc(), &menu_title);
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &item_title,
            Some(objc2::sel!(claakecodeNewWindowFromDock:)),
            &empty_key,
        )
    };

    unsafe {
        item.setTarget(Some(target));
    }
    menu.addItem(&item);

    Retained::autorelease_return(menu) as *mut AnyObject
}

#[cfg(target_os = "macos")]
unsafe extern "C-unwind" fn macos_new_window_from_dock(
    _target: &AnyObject,
    _cmd: Sel,
    _sender: *mut AnyObject,
) {
    if let Some(app) = MACOS_APP_HANDLE.get() {
        create_new_window_detached(app);
    }
}

pub(super) fn emit_workspace_file_change(
    app: &AppHandle,
    workspace_root: &Path,
    relative_path: &str,
) {
    let _ = app.emit(
        FILE_CHANGE_EVENT_NAME,
        WorkspaceFileChangeEvent {
            workspace_path: workspace_root.display().to_string(),
            relative_path: relative_path.to_string(),
        },
    );
}

pub(super) fn reveal_path(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!(crate::i18n::tr(
            "le chemin n'existe pas",
            "path does not exist"
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg("-R")
            .arg(path)
            .status()
            .context("unable to reveal item in Finder")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'afficher le fichier dans le Finder",
                "Finder reveal failed"
            ));
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let target = reveal_directory(path);
        let status = Command::new("explorer")
            .arg(target)
            .status()
            .context("unable to open directory in Explorer")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir l'Explorateur",
                "Explorer open failed"
            ));
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let status = Command::new("xdg-open")
            .arg(target)
            .status()
            .context("unable to open file manager")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir le gestionnaire de fichiers",
                "file manager open failed"
            ));
        }
        return Ok(());
    }

    #[allow(unreachable_code)]
    Ok(())
}

#[cfg(any(target_os = "windows", all(unix, not(target_os = "macos")), test))]
fn reveal_directory(path: &Path) -> &Path {
    if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    }
}

#[cfg(test)]
mod reveal_path_tests {
    use super::reveal_directory;
    use std::path::Path;

    #[test]
    fn reveal_targets_parent_directory_for_skill_file() {
        let file = Path::new(r"C:\Users\ayman\.claakecode\skills\algorithmic-art\SKILL.md");
        assert_eq!(reveal_directory(file), file.parent().unwrap());
    }
}

pub(super) fn delete_installed_skill(workspace_root: &Path, skill_md: &Path) -> Result<PathBuf> {
    let skill_md = fs::canonicalize(skill_md).context("skill file does not exist")?;
    if skill_md.file_name().and_then(|name| name.to_str()) != Some("SKILL.md") {
        anyhow::bail!(crate::i18n::tr(
            "seul un fichier SKILL.md peut être supprimé",
            "can only delete a SKILL.md file"
        ));
    }

    let folder = skill_md
        .parent()
        .ok_or_else(|| {
            anyhow::anyhow!(crate::i18n::tr(
                "la skill n'a pas de dossier parent",
                "skill has no parent folder"
            ))
        })?
        .to_path_buf();
    let allowed_roots = skill_roots(workspace_root)
        .into_iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .collect::<Vec<_>>();
    let allowed = allowed_roots
        .iter()
        .any(|root| folder.parent() == Some(root.as_path()));
    if !allowed {
        anyhow::bail!(crate::i18n::tr(
            "la skill est hors des dossiers de skills configurés",
            "skill is outside the configured skill folders"
        ));
    }

    fs::remove_dir_all(&folder)
        .with_context(|| format!("unable to delete skill folder {}", folder.display()))?;
    Ok(folder)
}

/// Create a new SKILL.md under one of the configured skill roots.
///
/// `scope` selects which root family to use:
/// - "workspace" → `<workspace>/.claakecode/skills/<slug>/SKILL.md`
/// - "global" or anything else → `~/.claakecode/skills/<slug>/SKILL.md`
///
/// Errors if the target folder already exists.
pub(super) fn create_installed_skill(
    workspace_root: &Path,
    name: &str,
    content: &str,
    scope: &str,
) -> Result<PathBuf> {
    let slug = slug_for_skill(name);
    if slug.is_empty() {
        anyhow::bail!(crate::i18n::tr(
            "le nom de la skill doit contenir au moins une lettre ou un chiffre",
            "skill name must contain at least one letter or digit"
        ));
    }
    let root = match scope {
        "workspace" => workspace_root.join(".claakecode/skills"),
        _ => home_dir()
            .ok_or_else(|| {
                anyhow::anyhow!(crate::i18n::tr(
                    "impossible de trouver le dossier personnel",
                    "could not resolve the user home directory"
                ))
            })?
            .join(".claakecode/skills"),
    };
    fs::create_dir_all(&root)
        .with_context(|| format!("unable to create skill root {}", root.display()))?;
    let folder = root.join(&slug);
    if folder.exists() {
        anyhow::bail!(
            "a skill folder named `{}` already exists at {}",
            slug,
            folder.display()
        );
    }
    fs::create_dir(&folder)
        .with_context(|| format!("unable to create skill folder {}", folder.display()))?;
    let skill_md = folder.join("SKILL.md");
    fs::write(&skill_md, content)
        .with_context(|| format!("unable to write {}", skill_md.display()))?;
    Ok(skill_md)
}

/// Rewrite the contents of an existing SKILL.md.
///
/// Validates that the file lives under one of the configured skill roots
/// before writing, to prevent the command from being abused to write
/// arbitrary files on disk.
pub(super) fn write_installed_skill_content(
    workspace_root: &Path,
    skill_md: &Path,
    content: &str,
) -> Result<()> {
    let canonical = fs::canonicalize(skill_md).context("skill file does not exist")?;
    if canonical.file_name().and_then(|name| name.to_str()) != Some("SKILL.md") {
        anyhow::bail!(crate::i18n::tr(
            "seul un fichier SKILL.md peut être modifié",
            "can only update a SKILL.md file"
        ));
    }
    let folder = canonical
        .parent()
        .ok_or_else(|| {
            anyhow::anyhow!(crate::i18n::tr(
                "la skill n'a pas de dossier parent",
                "skill has no parent folder"
            ))
        })?
        .to_path_buf();
    let allowed_roots = skill_roots(workspace_root)
        .into_iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .collect::<Vec<_>>();
    let allowed = allowed_roots
        .iter()
        .any(|root| folder.parent() == Some(root.as_path()));
    if !allowed {
        anyhow::bail!(crate::i18n::tr(
            "la skill est hors des dossiers de skills configurés",
            "skill is outside the configured skill folders"
        ));
    }
    fs::write(&canonical, content)
        .with_context(|| format!("unable to write {}", canonical.display()))?;
    Ok(())
}

fn slug_for_skill(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut last_dash = true;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

pub(super) fn skill_roots(workspace_root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![
        workspace_root.join(".agents/skills"),
        workspace_root.join(".claakecode/skills"),
    ];
    if let Some(home) = home_dir() {
        roots.push(home.join(".agents/skills"));
        roots.push(home.join(".claakecode/skills"));
    }
    roots
}

pub(super) fn home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }

    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

pub(super) fn open_external_url(raw_url: &str) -> Result<()> {
    let url = raw_url.trim();
    if !is_safe_external_url(url) {
        anyhow::bail!(crate::i18n::tr(
            "seuls les liens http et https peuvent être ouverts",
            "only http and https links can be opened"
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg(url)
            .status()
            .context("unable to open link")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir le lien",
                "link open failed"
            ));
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let status = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .status()
            .context("unable to open link")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir le lien",
                "link open failed"
            ));
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let status = Command::new("xdg-open")
            .arg(url)
            .status()
            .context("unable to open link")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir le lien",
                "link open failed"
            ));
        }
        return Ok(());
    }

    #[allow(unreachable_code)]
    Ok(())
}

pub(super) fn open_with_default_app(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!(crate::i18n::tr(
            "le chemin n'existe pas",
            "path does not exist"
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg(path)
            .status()
            .context("unable to open file with default application")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir avec l'application par défaut",
                "default application open failed"
            ));
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        // `start` is a cmd builtin; the second argument is the window title.
        let status = Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .status()
            .context("unable to open file with default application")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir avec l'application par défaut",
                "default application open failed"
            ));
        }
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let status = Command::new("xdg-open")
            .arg(path)
            .status()
            .context("unable to open file with default application")?;
        if !status.success() {
            anyhow::bail!(crate::i18n::tr(
                "impossible d'ouvrir avec l'application par défaut",
                "default application open failed"
            ));
        }
        return Ok(());
    }

    #[allow(unreachable_code)]
    Ok(())
}

pub(super) fn is_safe_external_url(url: &str) -> bool {
    if url.len() > 4096 || url.chars().any(char::is_control) {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub(super) fn is_workspace_file_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Any | EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

pub(super) fn should_ignore_workspace_event_path(root: &Path, path: &Path) -> bool {
    const IGNORED: &[&str] = &[
        ".git",
        "node_modules",
        "target",
        "dist",
        "build",
        ".next",
        ".turbo",
        ".cache",
        ".idea",
        "__pycache__",
        ".pytest_cache",
        ".venv",
        "venv",
        ".mypy_cache",
        "out",
    ];

    match path.strip_prefix(root) {
        Ok(relative) => relative.components().any(|component| {
            matches!(
                component,
                Component::Normal(value)
                    if IGNORED
                        .iter()
                        .any(|ignored| value.to_string_lossy() == *ignored)
            )
        }),
        Err(_) => false,
    }
}

pub(super) fn event_relative_path(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root).ok().map(|relative| {
        relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(value) => Some(value.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/")
    })
}

pub(super) fn read_clipboard_file_paths() -> Result<Vec<String>> {
    let mut paths = read_platform_clipboard_file_paths().unwrap_or_default();
    if paths.is_empty() {
        paths = read_clipboard_text_paths().unwrap_or_default();
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

#[cfg(target_os = "macos")]
pub(super) fn read_platform_clipboard_file_paths() -> Result<Vec<String>> {
    let script = r#"
use framework "AppKit"
use scripting additions
set pasteboard to current application's NSPasteboard's generalPasteboard()
set urls to pasteboard's readObjectsForClasses:{current application's NSURL} options:(missing value)
if urls is missing value then return ""
set output to {}
repeat with itemUrl in urls
    set itemPath to (itemUrl's |path|()) as text
    if itemPath is not "" then set end of output to itemPath
end repeat
set AppleScript's text item delimiters to linefeed
return output as text
"#;
    let output = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output()
        .context("unable to read macOS clipboard")?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    Ok(parse_clipboard_paths(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

#[cfg(not(target_os = "macos"))]
pub(super) fn read_platform_clipboard_file_paths() -> Result<Vec<String>> {
    Ok(Vec::new())
}

pub(super) fn read_clipboard_text_paths() -> Result<Vec<String>> {
    let output = clipboard_text_command()
        .and_then(|mut command| command.output().ok())
        .filter(|output| output.status.success());
    let Some(output) = output else {
        return Ok(Vec::new());
    };
    Ok(parse_clipboard_paths(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

pub(super) fn clipboard_text_command() -> Option<Command> {
    #[cfg(target_os = "macos")]
    {
        let command = Command::new("pbpaste");
        return Some(command);
    }
    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-Command", "Get-Clipboard"]);
        return Some(command);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut command = Command::new("sh");
        command.args([
            "-c",
            "wl-paste 2>/dev/null || xclip -selection clipboard -o 2>/dev/null || xsel -b -o 2>/dev/null",
        ]);
        return Some(command);
    }
    #[allow(unreachable_code)]
    None
}

pub(super) fn parse_clipboard_paths(raw: &str) -> Vec<String> {
    raw.lines()
        .filter_map(|line| {
            let value = line.trim().trim_matches('"').trim_matches('\'');
            let value = value.strip_prefix("file://").unwrap_or(value);
            if value.is_empty() {
                return None;
            }
            let path = PathBuf::from(percent_decode_path(value));
            if path.exists() {
                Some(path.display().to_string())
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn percent_decode_path(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_value(bytes[idx + 1]), hex_value(bytes[idx + 2])) {
                decoded.push(hi * 16 + lo);
                idx += 3;
                continue;
            }
        }
        decoded.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub(super) fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

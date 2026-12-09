//! Interface language chosen in the frontend: menus and user-facing errors follow it.
use crate::*;
use std::sync::atomic::{AtomicU8, Ordering};

const UNSET: u8 = 0;
const FRENCH: u8 = 1;
const ENGLISH: u8 = 2;

static LANGUAGE: AtomicU8 = AtomicU8::new(UNSET);

/// True when the interface is in French. Until the frontend reports its choice, follows
/// the system language, as the frontend does without a saved choice.
pub(crate) fn french() -> bool {
    match LANGUAGE.load(Ordering::Relaxed) {
        FRENCH => true,
        ENGLISH => false,
        _ => {
            let french = crate::dictation::system_language()
                .is_some_and(|tag| tag.to_lowercase().starts_with("fr"));
            LANGUAGE.store(if french { FRENCH } else { ENGLISH }, Ordering::Relaxed);
            french
        }
    }
}

/// The speech recognition locale: the interface language, in the system's region when the
/// system speaks that language ("fr-CA"), else its main region.
pub(crate) fn speech_locale() -> String {
    let (code, fallback) = if french() {
        ("fr", "fr-FR")
    } else {
        ("en", "en-US")
    };
    crate::dictation::system_language()
        .filter(|tag| tag.to_lowercase().starts_with(code))
        .unwrap_or_else(|| fallback.into())
}

/// The message in the interface language.
pub(crate) fn tr(fr: &'static str, en: &'static str) -> &'static str {
    if french() {
        fr
    } else {
        en
    }
}

#[tauri::command]
pub fn system_language() -> Option<String> {
    crate::dictation::system_language()
}

#[tauri::command]
pub fn set_ui_language(app: AppHandle, language: String) -> Result<(), String> {
    let wants_french = language == "fr";
    if french() == wants_french {
        return Ok(());
    }
    LANGUAGE.store(
        if wants_french { FRENCH } else { ENGLISH },
        Ordering::Relaxed,
    );
    #[cfg(not(target_os = "windows"))]
    platform::install_desktop_menu(&app).map_err(platform::error_to_string)?;
    #[cfg(target_os = "windows")]
    let _ = app;
    Ok(())
}

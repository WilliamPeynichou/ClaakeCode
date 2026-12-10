//! Local voice dictation: whisper.cpp through `whisper-rs`, nothing leaves the machine.
//!
//! Multilingual ggml models are downloaded on demand into the app data directory, one
//! file each, and checked against a pinned SHA-256 (Hugging Face LFS metadata).
use crate::*;
use futures_util::StreamExt;
use ring::digest;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};
use tokio::io::AsyncWriteExt;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const MODEL_URL_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

struct ModelSpec {
    id: &'static str,
    file: &'static str,
    sha256: &'static str,
    size: u64,
}

const MODELS: [ModelSpec; 3] = [
    ModelSpec {
        id: "base",
        file: "ggml-base-q5_1.bin",
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        size: 59_707_625,
    },
    ModelSpec {
        id: "small",
        file: "ggml-small-q5_1.bin",
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        size: 190_085_487,
    },
    ModelSpec {
        id: "large-v3-turbo",
        file: "ggml-large-v3-turbo-q5_0.bin",
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        size: 574_041_195,
    },
];

fn spec(id: &str) -> Result<&'static ModelSpec, String> {
    MODELS
        .iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("Unknown speech model: {id}"))
}

const PROMPT_HEADER: &str = "x-whisper-prompt";
const MODEL_HEADER: &str = "x-whisper-model";
const PARTIAL_HEADER: &str = "x-whisper-partial";
const MAX_VOCABULARY_CHARS: usize = 400;
pub(crate) const DEV_VOCABULARY: &str = "commit, merge, push, pull request, branche, build, tests, composer, Tauri, React, TypeScript, Rust, npm, cargo, refactor, bug, fix";
const PROGRESS_EVENT: &str = "dictation-model-progress";
const GEMINI_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const SAMPLE_RATE: usize = 16_000;
const MAX_SAMPLES: usize = 2 * 60 * SAMPLE_RATE;

/// The loaded model: switching models drops the previous one, big models cost gigabytes.
static CONTEXT: Mutex<Option<(&'static str, Arc<WhisperContext>)>> = Mutex::new(None);
/// The model being downloaded; one download at a time.
static DOWNLOADING: Mutex<Option<&'static str>> = Mutex::new(None);
/// One inference at a time: a final waits here and makes running partials give up.
static INFERENCE: Mutex<()> = Mutex::new(());
static FINALS_WAITING: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ModelStatus {
    id: &'static str,
    installed: bool,
    downloading: bool,
    size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct Progress {
    model: &'static str,
    received: u64,
    total: u64,
}

#[derive(Debug, Serialize)]
pub(super) struct Transcript {
    text: String,
    /// A live partial that was not decoded because the CPU was busy; `text` is empty.
    skipped: bool,
}

fn model_path(app: &AppHandle, spec: &ModelSpec) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("models").join(spec.file))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_matches(digest_bytes: &[u8], expected: &str) -> bool {
    hex(digest_bytes) == expected
}

fn check_length(samples: &[f32]) -> Result<(), String> {
    if samples.is_empty() {
        return Err(crate::i18n::tr("Aucun son enregistré.", "No audio recorded.").into());
    }
    if samples.len() > MAX_SAMPLES {
        return Err(crate::i18n::tr(
            "L'enregistrement dépasse 2 minutes.",
            "Recording is longer than 2 minutes.",
        )
        .into());
    }
    Ok(())
}

#[tauri::command]
pub(super) async fn dictation_models(app: AppHandle) -> Result<Vec<ModelStatus>, String> {
    let downloading = *DOWNLOADING.lock().map_err(|e| e.to_string())?;
    MODELS
        .iter()
        .map(|m| {
            Ok(ModelStatus {
                id: m.id,
                installed: model_path(&app, m)?.is_file(),
                downloading: downloading == Some(m.id),
                size_bytes: m.size,
            })
        })
        .collect()
}

async fn download(app: &AppHandle, spec: &'static ModelSpec, dest: &Path) -> Result<(), String> {
    let part = dest.with_extension("part");
    tokio::fs::create_dir_all(dest.parent().ok_or("invalid model path")?)
        .await
        .map_err(|e| e.to_string())?;
    let response = reqwest::get(format!("{MODEL_URL_BASE}/{}", spec.file))
        .await
        .and_then(|r| r.error_for_status())
        .map_err(download_failed)?;
    let total = response.content_length().unwrap_or(spec.size);
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| e.to_string())?;
    let mut hasher = digest::Context::new(&digest::SHA256);
    let mut received = 0u64;
    let mut last_emit = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(download_failed)?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        if received - last_emit >= 512 * 1024 {
            last_emit = received;
            let _ = app.emit(
                PROGRESS_EVENT,
                Progress {
                    model: spec.id,
                    received,
                    total,
                },
            );
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    if !sha256_matches(hasher.finish().as_ref(), spec.sha256) {
        return Err(crate::i18n::tr(
            "Le modèle téléchargé est corrompu (SHA-256 différent).",
            "Downloaded model is corrupted (SHA-256 mismatch).",
        )
        .into());
    }
    tokio::fs::rename(&part, dest)
        .await
        .map_err(|e| e.to_string())?;
    let _ = app.emit(
        PROGRESS_EVENT,
        Progress {
            model: spec.id,
            received,
            total,
        },
    );
    Ok(())
}

#[tauri::command]
pub(super) async fn dictation_download_model(app: AppHandle, model: String) -> Result<(), String> {
    let spec = spec(&model)?;
    let dest = model_path(&app, spec)?;
    if dest.is_file() {
        return Ok(());
    }
    {
        let mut downloading = DOWNLOADING.lock().map_err(|e| e.to_string())?;
        if downloading.is_some() {
            return Err(crate::i18n::tr(
                "Un modèle est déjà en cours de téléchargement.",
                "A model download is already in progress.",
            )
            .into());
        }
        *downloading = Some(spec.id);
    }
    let result = download(&app, spec, &dest).await;
    if let Ok(mut downloading) = DOWNLOADING.lock() {
        *downloading = None;
    }
    if result.is_err() {
        let _ = tokio::fs::remove_file(dest.with_extension("part")).await;
    }
    result
}

#[tauri::command]
pub(super) async fn dictation_delete_model(app: AppHandle, model: String) -> Result<(), String> {
    let spec = spec(&model)?;
    if *DOWNLOADING.lock().map_err(|e| e.to_string())? == Some(spec.id) {
        return Err(crate::i18n::tr(
            "Ce modèle est en cours de téléchargement.",
            "This model is being downloaded.",
        )
        .into());
    }
    {
        let _turn = INFERENCE.try_lock().map_err(|_| {
            crate::i18n::tr(
                "Le modèle est en cours d'utilisation.",
                "The model is in use.",
            )
        })?;
        let mut loaded = CONTEXT.lock().map_err(|e| e.to_string())?;
        if loaded.as_ref().is_some_and(|(id, _)| *id == spec.id) {
            *loaded = None;
        }
    }
    match tokio::fs::remove_file(model_path(&app, spec)?).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn context(spec: &'static ModelSpec, path: &Path) -> Result<Arc<WhisperContext>, String> {
    let mut loaded = CONTEXT.lock().map_err(|e| e.to_string())?;
    if let Some((id, ctx)) = loaded.as_ref() {
        if *id == spec.id {
            return Ok(ctx.clone());
        }
    }
    *loaded = None;
    let ctx = Arc::new(load_context(path)?);
    *loaded = Some((spec.id, ctx.clone()));
    Ok(ctx)
}

fn load_context(path: &Path) -> Result<WhisperContext, String> {
    let path = path.to_str().ok_or("invalid model path")?;
    // Routes whisper.cpp's per-token stderr output through tracing (debug level, hidden by default).
    whisper_rs::install_logging_hooks();
    WhisperContext::new_with_params(path, WhisperContextParameters::default()).map_err(|e| {
        if crate::i18n::french() {
            format!("Impossible de charger le modèle vocal : {e}")
        } else {
            format!("Could not load the speech model: {e}")
        }
    })
}

/// Decodes `encodeURIComponent` output; invalid escapes are kept as typed.
pub(crate) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| {
                input
                    .get(i + 1..i + 3)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            })
            .flatten();
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn initial_prompt(vocabulary: &str) -> String {
    let extra: String = vocabulary
        .trim()
        .chars()
        .take(MAX_VOCABULARY_CHARS)
        .collect();
    if extra.is_empty() {
        DEV_VOCABULARY.to_string()
    } else {
        format!("{DEV_VOCABULARY}, {extra}")
    }
}

/// The user's first language as a BCP 47 tag ("fr-FR"), from the OS rather than the app,
/// whose bundle only has an English localization.
#[cfg(target_os = "macos")]
pub(crate) fn system_language() -> Option<String> {
    objc2::rc::autoreleasepool(|_| {
        objc2_foundation::NSLocale::preferredLanguages()
            .firstObject()
            .map(|tag| tag.to_string())
    })
}

#[cfg(windows)]
pub(crate) fn system_language() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    // LOCALE_NAME_MAX_LENGTH.
    let mut name = [0u16; 85];
    // SAFETY: `name` holds the documented maximum length, which the call never exceeds.
    let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // `len` counts the trailing NUL.
    (len > 1).then(|| String::from_utf16_lossy(&name[..len as usize - 1]))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn system_language() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
}

fn download_failed(e: reqwest::Error) -> String {
    if crate::i18n::french() {
        format!("Échec du téléchargement du modèle : {e}")
    } else {
        format!("Model download failed: {e}")
    }
}

/// Whisper's code for the interface language: guessing ("auto") often picks English for a
/// short French phrase.
fn whisper_language() -> &'static str {
    if crate::i18n::french() {
        "fr"
    } else {
        "en"
    }
}

/// Whisper invents subtitles credits and thanks on silence; those are never real speech.
fn is_hallucination(text: &str) -> bool {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    plain.is_empty()
        || plain == "you"
        || plain.starts_with("sous titres")
        || plain.starts_with("merci d avoir regardé")
        || plain.starts_with("thank you for watching")
        || plain.starts_with("thanks for watching")
}

fn decode(
    ctx: &WhisperContext,
    samples: &[f32],
    vocabulary: &str,
    threads: usize,
    partial: bool,
) -> Result<String, String> {
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(whisper_language()));
    params.set_n_threads(threads as i32);
    params.set_translate(false);
    let prompt = initial_prompt(vocabulary);
    params.set_initial_prompt(&prompt);
    params.set_no_speech_thold(0.6);
    params.set_suppress_blank(true);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    if partial {
        params.set_abort_callback_safe(|| FINALS_WAITING.load(Ordering::SeqCst) > 0);
    }
    state.full(params, samples).map_err(|e| e.to_string())?;
    let text: String = state
        .as_iter()
        .filter_map(|segment| segment.to_str().ok().map(str::to_owned))
        .collect();
    let text = text.trim();
    Ok(if is_hallucination(text) {
        String::new()
    } else {
        text.to_string()
    })
}

/// Capped at 4: on a 4-core/8-thread Intel i5, 8 threads decode 2.5-3x slower than 4.
fn default_threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().min(4))
}

/// Runs one inference at a time. A final waits its turn and stops running partials; a
/// partial that finds the CPU busy is skipped (`None`).
fn transcribe(
    spec: &'static ModelSpec,
    path: &Path,
    samples: &[f32],
    vocabulary: &str,
    partial: bool,
) -> Result<Option<String>, String> {
    let _turn = if partial {
        match INFERENCE.try_lock() {
            Ok(guard) if FINALS_WAITING.load(Ordering::SeqCst) == 0 => guard,
            _ => return Ok(None),
        }
    } else {
        FINALS_WAITING.fetch_add(1, Ordering::SeqCst);
        let guard = INFERENCE.lock();
        FINALS_WAITING.fetch_sub(1, Ordering::SeqCst);
        guard.map_err(|e| e.to_string())?
    };
    let ctx = context(spec, path)?;
    match decode(&ctx, samples, vocabulary, default_threads(), partial) {
        Err(_) if partial && FINALS_WAITING.load(Ordering::SeqCst) > 0 => Ok(None),
        result => result.map(Some),
    }
}

/// One finished phrase through the Gemini API; `hint` is the on-device transcript. The key is
/// read here and never leaves Rust.
#[tauri::command]
pub(super) async fn gemini_transcribe_audio(
    request: tauri::ipc::Request<'_>,
) -> Result<Transcript, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected raw audio bytes.".into());
    };
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(percent_decode)
            .unwrap_or_default()
    };
    let model = header(MODEL_HEADER);
    let hint = header(PROMPT_HEADER);
    let samples = samples_from_bytes(bytes)?;
    check_length(&samples)?;
    let provider = claakecode_google::gemini_api::GeminiApiProvider::from_default_sources()
        .map_err(|e| e.to_string())?;
    let language = if crate::i18n::french() {
        "French"
    } else {
        "English"
    };
    let text = provider
        .transcribe(&model, &samples, language, &hint, GEMINI_TIMEOUT)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Transcript {
        text,
        skipped: false,
    })
}

/// Raw little-endian f32 PCM (mono, 16 kHz): JSON would turn 2 min of audio into tens of MB.
pub(crate) fn samples_from_bytes(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.len() % 4 != 0 {
        return Err("Invalid audio payload.".into());
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

#[tauri::command]
pub(super) async fn transcribe_audio(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<Transcript, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected raw audio bytes.".into());
    };
    let vocabulary = request
        .headers()
        .get(PROMPT_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    let spec = spec(
        request
            .headers()
            .get(MODEL_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or(MODELS[0].id),
    )?;
    let partial = request.headers().contains_key(PARTIAL_HEADER);
    let samples = samples_from_bytes(bytes)?;
    check_length(&samples)?;
    let path = model_path(&app, spec)?;
    if !path.is_file() {
        return Err(crate::i18n::tr(
            "Le modèle vocal n'est pas installé.",
            "Speech model is not installed.",
        )
        .into());
    }
    let text = tokio::task::spawn_blocking(move || {
        transcribe(spec, &path, &samples, &vocabulary, partial)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(Transcript {
        skipped: text.is_none(),
        text: text.unwrap_or_default(),
    })
}

/// WebKitGTK ships with media streams off and denies permission requests without a handler.
#[cfg(target_os = "linux")]
pub(super) fn allow_microphone(window: &tauri::WebviewWindow) {
    use webkit2gtk::{
        glib::Cast, PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, WebViewExt,
    };
    let _ = window.with_webview(|webview| {
        let view = webview.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_media_stream(true);
        }
        view.connect_permission_request(|_, request| {
            if request
                .downcast_ref::<UserMediaPermissionRequest>()
                .is_none()
            {
                return false;
            }
            request.allow();
            true
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_check_accepts_only_the_matching_digest() {
        let sum = digest::digest(&digest::SHA256, b"abc");
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(sha256_matches(sum.as_ref(), abc));
        assert!(!sha256_matches(sum.as_ref(), MODELS[0].sha256));
    }

    #[test]
    fn audio_longer_than_two_minutes_is_rejected() {
        assert!(check_length(&vec![0.0; MAX_SAMPLES]).is_ok());
        assert!(check_length(&vec![0.0; MAX_SAMPLES + 1]).is_err());
        assert!(check_length(&[]).is_err());
    }

    #[test]
    fn percent_decoding_handles_utf8_and_stray_percent() {
        assert_eq!(percent_decode("caf%C3%A9%20%26%20Cl%C3%A9"), "café & Clé");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb%2"), "a%zzb%2");
    }

    #[test]
    fn prompt_appends_vocabulary_after_dev_words() {
        assert_eq!(initial_prompt("  "), DEV_VOCABULARY);
        assert_eq!(
            initial_prompt("composer, App.tsx"),
            format!("{DEV_VOCABULARY}, composer, App.tsx")
        );
        assert!(initial_prompt(&"é".repeat(1000)).chars().count() < DEV_VOCABULARY.len() + 410);
    }

    #[test]
    fn known_silence_hallucinations_are_dropped() {
        for text in [
            "Merci d'avoir regardé cette vidéo !",
            "Sous-titres réalisés par la communauté d'Amara.org",
            "Thank you for watching.",
            "You",
            "...",
            " ",
            "you.",
        ] {
            assert!(is_hallucination(text), "{text}");
        }
        for text in [
            "Lance les tests",
            "merci, fais le commit",
            "you should push",
        ] {
            assert!(!is_hallucination(text), "{text}");
        }
    }

    #[test]
    fn model_table_is_consistent() {
        for (i, m) in MODELS.iter().enumerate() {
            assert_eq!(m.sha256.len(), 64, "{}", m.id);
            assert!(m.file.starts_with("ggml-") && m.file.ends_with(".bin"));
            assert!(MODELS[..i].iter().all(|o| o.id != m.id && o.file != m.file));
        }
        assert!(spec("nope").is_err());
        assert_eq!(MODELS[0].file, "ggml-base-q5_1.bin");
    }

    fn wav_samples(path: &Path) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        bytes[data..]
            .chunks_exact(2)
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
            .collect()
    }

    /// `VOICE_BENCH_DIR=/tmp/voice-bench cargo test -p claakecode -- --ignored --nocapture bench_whisper`
    /// with `sample.wav` (16 kHz mono) and the ggml files of `MODELS` in that directory.
    #[test]
    #[ignore]
    fn bench_whisper_models() {
        let dir = PathBuf::from(std::env::var("VOICE_BENCH_DIR").unwrap());
        let samples = wav_samples(&dir.join("sample.wav"));
        println!("audio: {:.1} s", samples.len() as f64 / SAMPLE_RATE as f64);
        for m in &MODELS {
            let start = std::time::Instant::now();
            let ctx = load_context(&dir.join(m.file)).unwrap();
            println!("{} load {:.2?}", m.id, start.elapsed());
            for threads in [4, 8] {
                for run in ["cold", "warm"] {
                    let start = std::time::Instant::now();
                    let text = decode(&ctx, &samples, "", threads, false).unwrap();
                    println!(
                        "{} threads={threads} {run} {:.2?}: {text}",
                        m.id,
                        start.elapsed()
                    );
                }
            }
        }
    }

    #[test]
    fn raw_bytes_decode_as_little_endian_f32() {
        let bytes: Vec<u8> = [0.5f32, -1.0]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        assert_eq!(samples_from_bytes(&bytes).unwrap(), vec![0.5, -1.0]);
        assert!(samples_from_bytes(&bytes[..3]).is_err());
    }
}

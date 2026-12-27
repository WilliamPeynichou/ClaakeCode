//! Settings › Local AI: Ollama, this computer, and the models chosen for Claake.
//!
//! Ollama holds the models. Claake only keeps the list of those it uses, to know them when Ollama
//! is stopped.

use std::path::PathBuf;

use claakecode_ollama::{
    default_context, Download, LocalModel, Machine, Measure, OllamaProvider, Server, ServerError, Suggestion, UsedModel,
    CONTEXTS, MIN_CONTEXT, PROVIDER_ID,
};

use crate::{i18n::tr, *};

const MODELS_KEY: &str = "local_models";
const SUGGESTED_KEY: &str = "local_models_suggested";
const SUGGESTED_URL: &str = "https://raw.githubusercontent.com/WilliamPeynichou/ClaakeCode/main/local-models.json";
const SUGGESTED_HERE: &str = include_str!("../../local-models.json");
const CHANGED_EVENT: &str = "local-ai-changed";
const PROGRESS_EVENT: &str = "local-ai-progress";

/// The RLM engine starts with about 15 000 tokens and keeps 20 000 more after each compaction, with
/// a margin of 24 000: with a shorter conversation it would spend its time compacting.
const RLM_MIN_CONTEXT: u32 = 131_072;

/// One download at a time.
static DOWNLOAD: StdMutex<Option<Downloading>> = StdMutex::new(None);
/// One change of the list at a time.
static LIST: StdMutex<()> = StdMutex::new(());

struct Downloading {
    name: String,
    progress: Download,
    stop: Arc<Notify>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadRow {
    name: String,
    #[serde(flatten)]
    progress: Download,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LocalAi {
    ollama: Ollama,
    version: Option<String>,
    machine: Machine,
    /// Memory a model can take at full speed, then at all.
    room: u64,
    most: u64,
    models: Vec<ModelRow>,
    download: Option<DownloadRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Ollama {
    Missing,
    Stopped,
    Running,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelRow {
    #[serde(flatten)]
    model: LocalModel,
    fits_claake: bool,
    /// Set for a model used in Claake.
    context_window: Option<u32>,
    measure: Option<Measure>,
    contexts: Vec<ContextChoice>,
}

/// A length of conversation, and the memory the model then takes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ContextChoice {
    tokens: u32,
    memory_bytes: u64,
}

/// `CLAAKECODE_OLLAMA_URL` lets the tests play Ollama.
fn address() -> String {
    std::env::var("CLAAKECODE_OLLAMA_URL").unwrap_or_else(|_| claakecode_ollama::ADDRESS.into())
}

fn server() -> Server {
    Server::new(address())
}

pub(super) fn used_models(store: &AppStore) -> Vec<UsedModel> {
    store.load_json_setting(MODELS_KEY).ok().flatten().unwrap_or_default()
}

/// The provider of the chat, or `None` without any model.
pub(super) fn provider(store: &AppStore) -> Option<Arc<dyn Provider>> {
    let models = used_models(store);
    (!models.is_empty()).then(|| Arc::new(OllamaProvider::new(&address(), models)) as Arc<dyn Provider>)
}

fn change(app: &AppHandle, state: &DesktopState, edit: impl FnOnce(&mut Vec<UsedModel>)) -> std::result::Result<(), String> {
    let _one = LIST.lock().map_err(error_to_string)?;
    let before = used_models(&state.store);
    let mut models = before.clone();
    edit(&mut models);
    if models == before {
        return Ok(());
    }
    state.store.save_json_setting(MODELS_KEY, &models).map_err(error_to_string)?;
    let mut providers = state.providers.lock().map_err(error_to_string)?;
    match provider(&state.store) {
        Some(provider) => providers.insert(PROVIDER_ID.into(), provider),
        None => providers.remove(PROVIDER_ID),
    };
    drop(providers);
    let _ = app.emit(CHANGED_EVENT, models);
    Ok(())
}

pub(super) fn say(error: ServerError) -> String {
    match error {
        ServerError::Stopped => tr("Ollama ne répond pas : il faut l'ouvrir, puis réessayer.", "Ollama does not answer: open it, then try again."),
        ServerError::UnknownModel => tr("Ollama ne connaît pas ce modèle : le nom est à vérifier.", "Ollama does not know this model: check its name."),
        ServerError::Remote => tr(
            "Ce modèle tourne sur les serveurs d'Ollama, pas sur cet ordinateur : Claake ne l'utilise pas.",
            "This model runs on the servers of Ollama, not on this computer: Claake does not use it.",
        ),
        ServerError::DiskFull => tr("Il n'y a plus assez de place sur le disque.", "There is not enough space left on the disk."),
        ServerError::TooBig => tr(
            "Ce modèle prend trop de mémoire pour cet ordinateur. Une conversation plus courte ou un modèle plus petit peut suffire.",
            "This model takes too much memory for this computer. A shorter conversation or a smaller model may be enough.",
        ),
        ServerError::TooSlow => tr(
            "Pas de réponse en 5 minutes : ce modèle est trop lent pour cet ordinateur.",
            "No answer within 5 minutes: this model is too slow for this computer.",
        ),
        ServerError::Refused(message) => return message,
    }
    .to_string()
}

#[cfg(target_os = "macos")]
fn ollama_app() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    [PathBuf::from("/Applications/Ollama.app"), home.join("Applications/Ollama.app")].into_iter().find(|path| path.is_dir())
}

#[cfg(windows)]
fn ollama_app() -> Option<PathBuf> {
    let programs = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs");
    Some(programs.join("Ollama").join("ollama app.exe")).filter(|path| path.is_file())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn ollama_app() -> Option<PathBuf> {
    None
}

/// The program alone, without an application: the usual case on Linux, or with Homebrew.
fn ollama_program() -> Option<PathBuf> {
    ["/usr/local/bin/ollama", "/usr/bin/ollama", "/opt/homebrew/bin/ollama"].into_iter().map(PathBuf::from).find(|path| path.is_file())
}

#[tauri::command]
pub(super) async fn local_ai(app: AppHandle, state: State<'_, DesktopState>) -> std::result::Result<LocalAi, String> {
    let server = server();
    let (machine, version) = tokio::join!(tokio::task::spawn_blocking(Machine::detect), server.version());
    let machine = machine.map_err(error_to_string)?;
    let installed = if version.is_some() {
        let installed = server.installed(&used_models(&state.store)).await.map_err(say)?;
        // Removed outside Claake.
        change(&app, &state, |used| used.retain(|used| installed.iter().any(|model| model.name == used.model.name)))?;
        installed
    } else {
        used_models(&state.store).into_iter().map(|used| used.model).collect()
    };
    let used = used_models(&state.store);
    let models = installed.into_iter().map(|model| row(model, &used)).collect();
    let ollama = match version {
        Some(_) => Ollama::Running,
        None if ollama_app().or_else(ollama_program).is_some() => Ollama::Stopped,
        None => Ollama::Missing,
    };
    let download = DOWNLOAD.lock().map_err(error_to_string)?;
    let download = download.as_ref().map(|current| DownloadRow { name: current.name.clone(), progress: current.progress });
    Ok(LocalAi { ollama, version, room: machine.room(), most: machine.most(), machine, models, download })
}

fn row(model: LocalModel, used: &[UsedModel]) -> ModelRow {
    let used = used.iter().find(|used| used.model.name == model.name);
    let contexts = CONTEXTS.into_iter().filter(|tokens| *tokens <= model.max_context);
    ModelRow {
        fits_claake: model.fits_claake(),
        context_window: used.map(|used| used.context_window),
        measure: used.and_then(|used| used.measure.clone()),
        contexts: contexts.map(|tokens| ContextChoice { tokens, memory_bytes: model.memory_bytes(tokens) }).collect(),
        model,
    }
}

/// The models of the picker; works when Ollama is stopped.
#[tauri::command]
pub(super) fn local_ai_models(state: State<'_, DesktopState>) -> Vec<UsedModel> {
    used_models(&state.store)
}

/// The list kept on GitHub, or the last one that could be read.
#[tauri::command]
pub(super) async fn local_ai_suggestions(state: State<'_, DesktopState>) -> std::result::Result<Vec<Suggestion>, String> {
    if let Ok(text) = claakecode_app::model_catalog::download(SUGGESTED_URL).await {
        if let Ok(list) = claakecode_ollama::parse_suggested(&text) {
            state.store.save_json_setting(SUGGESTED_KEY, &text).map_err(error_to_string)?;
            return Ok(list);
        }
    }
    let kept = state.store.load_json_setting::<String>(SUGGESTED_KEY).ok().flatten();
    let kept = kept.and_then(|text| claakecode_ollama::parse_suggested(&text).ok());
    kept.map_or_else(|| claakecode_ollama::parse_suggested(SUGGESTED_HERE), Ok)
}

/// Starts Ollama, without its window, and waits until it answers.
#[tauri::command]
pub(super) async fn local_ai_open_ollama() -> std::result::Result<(), String> {
    let mut command = match (ollama_app(), ollama_program()) {
        (Some(app), _) if cfg!(target_os = "macos") => {
            let mut open = std::process::Command::new("/usr/bin/open");
            open.args(["-g", "-j"]).arg(app);
            open
        }
        (Some(app), _) => {
            let mut open = std::process::Command::new(&app);
            open.arg("hidden");
            // On Windows, the application finds its own program by the PATH. Ours is too old when Ollama was installed while
            // Claake was open.
            let path = std::env::var_os("PATH").unwrap_or_default();
            let folders = app.parent().map(PathBuf::from).into_iter().chain(std::env::split_paths(&path));
            open.env("PATH", std::env::join_paths(folders).map_err(error_to_string)?);
            open
        }
        (None, Some(program)) => {
            let mut serve = std::process::Command::new(program);
            serve.arg("serve");
            serve
        }
        (None, None) => return Err(tr("Ollama n'est pas installé.", "Ollama is not installed.").into()),
    };
    let quiet = std::process::Stdio::null;
    command.stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().map_err(error_to_string)?;
    let server = server();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if server.version().await.is_some() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(say(ServerError::Stopped))
}

/// Downloads a model when it is not here yet, then uses it in Claake.
#[tauri::command]
pub(super) async fn local_ai_add(app: AppHandle, state: State<'_, DesktopState>, name: String) -> std::result::Result<(), String> {
    /// Frees the place of the download and says so, whatever its end.
    struct Place(AppHandle);
    impl Drop for Place {
        fn drop(&mut self) {
            if let Ok(mut current) = DOWNLOAD.lock() {
                *current = None;
            }
            let _ = self.0.emit(PROGRESS_EVENT, None::<DownloadRow>);
        }
    }

    let name = name.trim().to_string();
    let server = server();
    let model = match server.model(&name).await {
        Ok(model) => model,
        Err(ServerError::UnknownModel) => {
            let stop = Arc::new(Notify::new());
            let place = {
                let mut current = DOWNLOAD.lock().map_err(error_to_string)?;
                if current.is_some() {
                    return Err(tr("Un téléchargement est déjà en cours.", "A download is already running.").into());
                }
                *current = Some(Downloading { name: name.clone(), progress: Download::default(), stop: stop.clone() });
                Place(app.clone())
            };
            let mut told: Option<std::time::Instant> = None;
            let pull = server.pull(&name, |progress| {
                if let Ok(mut current) = DOWNLOAD.lock() {
                    if let Some(current) = current.as_mut() {
                        current.progress = progress;
                    }
                }
                // Ollama says it many times per second.
                if told.is_none_or(|told| told.elapsed() > Duration::from_millis(250)) {
                    told = Some(std::time::Instant::now());
                    let _ = app.emit(PROGRESS_EVENT, DownloadRow { name: name.clone(), progress });
                }
            });
            tokio::select! {
                result = pull => result.map_err(say)?,
                () = stop.notified() => return Ok(()),
            }
            drop(place);
            server.model(&name).await.map_err(say)?
        }
        Err(error) => return Err(say(error)),
    };
    use_model(&app, &state, model, None).await
}

#[tauri::command]
pub(super) fn local_ai_stop_download() {
    if let Ok(current) = DOWNLOAD.lock() {
        if let Some(current) = current.as_ref() {
            current.stop.notify_one();
        }
    }
}

/// Uses an installed model in Claake, or changes the length of its conversations.
#[tauri::command]
pub(super) async fn local_ai_use(app: AppHandle, state: State<'_, DesktopState>, name: String, context: Option<u32>) -> std::result::Result<(), String> {
    let model = server().model(&name).await.map_err(say)?;
    use_model(&app, &state, model, context).await
}

async fn use_model(app: &AppHandle, state: &DesktopState, model: LocalModel, context: Option<u32>) -> std::result::Result<(), String> {
    if !model.fits_claake() {
        return Err(if model.supports_tools {
            tr("Ce modèle est installé, mais il ne retient pas une conversation assez longue pour Claake.", "This model is installed, but it cannot hold a conversation long enough for Claake.")
        } else {
            tr("Ce modèle est installé, mais il ne sait pas se servir des outils de Claake.", "This model is installed, but it cannot use the tools of Claake.")
        }
        .into());
    }
    let machine = tokio::task::spawn_blocking(Machine::detect).await.map_err(error_to_string)?;
    let context_window = context.unwrap_or_else(|| default_context(&model, machine.room())).clamp(MIN_CONTEXT, model.max_context);
    server().prepare(&model.name, context_window).await.map_err(say)?;
    change(app, state, |used| {
        let measure = used.iter().find(|used| used.model.name == model.name && used.context_window == context_window).and_then(|used| used.measure.clone());
        let new = UsedModel { model, context_window, measure };
        match used.iter_mut().find(|used| used.model.name == new.model.name) {
            Some(old) => *old = new,
            None => used.push(new),
        }
    })?;
    // The open RLM chats select their model again, with its new length of conversation.
    rlm::forget_model_selections(state).await;
    Ok(())
}

/// The model stays on the computer.
#[tauri::command]
pub(super) async fn local_ai_stop_using(app: AppHandle, state: State<'_, DesktopState>, name: String) -> std::result::Result<(), String> {
    change(&app, &state, |used| used.retain(|used| used.model.name != name))?;
    match server().forget(&name).await {
        // The variant takes no room; it goes away with the model.
        Ok(()) | Err(ServerError::Stopped) => Ok(()),
        Err(error) => Err(say(error)),
    }
}

/// Removes the model from the computer.
#[tauri::command]
pub(super) async fn local_ai_delete(app: AppHandle, state: State<'_, DesktopState>, name: String) -> std::result::Result<(), String> {
    server().remove(&name).await.map_err(say)?;
    change(&app, &state, |used| used.retain(|used| used.model.name != name))
}

/// Asks the model two short questions, to know its speed and whether it uses tools.
#[tauri::command]
pub(super) async fn local_ai_measure(app: AppHandle, state: State<'_, DesktopState>, name: String) -> std::result::Result<(), String> {
    let used = used_models(&state.store).into_iter().find(|used| used.model.name == name);
    let used = used.ok_or_else(|| say(ServerError::UnknownModel))?;
    let server = server();
    server.wake(&used).await.map_err(say)?;
    let measure = server.measure(&used.model).await.map_err(say)?;
    change(&app, &state, |models| {
        if let Some(model) = models.iter_mut().find(|model| model.model.name == name && model.context_window == used.context_window) {
            model.measure = Some(measure);
        }
    })
}

/// Before each message of an RLM chat: the engine calls Ollama by itself, and cannot say in the
/// language of the user what is missing. Does nothing for the other models. `words` writes a
/// refusal of Ollama: with `say`, or as it is for the chat, which shows its own way out.
pub(super) async fn ready_for_rlm(store: &AppStore, provider: &str, name: &str, words: fn(ServerError) -> String) -> std::result::Result<(), String> {
    if provider != PROVIDER_ID {
        return Ok(());
    }
    let used = used_models(store).into_iter().find(|used| used.model.name == name);
    let used = used.ok_or_else(|| tr("Ce modèle n'est plus dans Claake : il se rajoute dans Réglages › IA locale.", "This model is no longer in Claake: add it in Settings › Local AI."))?;
    if used.context_window < RLM_MIN_CONTEXT {
        return Err(tr(
            "Le chat RLM demande une conversation d'au moins 128 000 tokens : elle se règle dans Réglages › IA locale.",
            "The RLM chat needs conversations of at least 128,000 tokens: choose that length in Settings › Local AI.",
        )
        .into());
    }
    server().wake(&used).await.map_err(words)
}

/// Gives the models of this computer to the RLM engine. Returns whether there is one.
pub(super) fn declare_to_rlm(store: &AppStore, agent_dir: &Path) -> std::result::Result<bool, String> {
    let models = used_models(store);
    claakecode_app::prime::declare_local_models(agent_dir, &address(), &models).map_err(error_to_string)?;
    Ok(!models.is_empty())
}

/// The same models for the phone, in the shape of the catalog.
pub(super) fn phone_entries(store: &AppStore) -> Vec<Value> {
    used_models(store)
        .into_iter()
        .map(|used| {
            let thinking: &[&str] = if used.model.supports_thinking { &["off", "low", "medium", "high"] } else { &["off"] };
            json!({ "provider": PROVIDER_ID, "id": used.model.name, "label": used.model.name, "thinking": thinking, "defaultThinking": "off" })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(name: &str, max_context: u32, supports_tools: bool) -> LocalModel {
        LocalModel {
            name: name.into(), size_bytes: 6_000_000_000, parameters: None, max_context, token_bytes: 100_000,
            supports_tools, supports_images: false, supports_thinking: true,
        }
    }

    fn store_with(context_window: u32) -> AppStore {
        let store = AppStore::in_memory().unwrap();
        let used = UsedModel { model: model("m:8b", 262_144, true), context_window, measure: None };
        store.save_json_setting(MODELS_KEY, &[used]).unwrap();
        store
    }

    #[test]
    fn a_model_is_offered_with_the_lengths_it_accepts_and_the_memory_they_take() {
        let used = used_models(&store_with(32_768));
        let kept = row(model("m:8b", 40_960, true), &used);
        assert_eq!(kept.context_window, Some(32_768));
        assert_eq!(kept.contexts.iter().map(|choice| choice.tokens).collect::<Vec<_>>(), [16_384, 32_768]);
        assert_eq!(kept.contexts[0].memory_bytes, 6_600_000_000 + 1_638_400_000);
        let other = row(model("old:7b", 4_096, false), &used);
        assert!(!other.fits_claake && other.context_window.is_none() && other.contexts.is_empty());
    }

    #[test]
    fn the_provider_exists_only_with_a_model() {
        assert!(provider(&AppStore::in_memory().unwrap()).is_none());
        let provider = provider(&store_with(32_768)).unwrap();
        assert_eq!(provider.capabilities(&ModelRef::new("ollama", "m:8b")).unwrap().context_window, 32_768);
        assert!(provider.capabilities(&ModelRef::new("anthropic", "m:8b")).is_none());
    }

    #[tokio::test]
    async fn the_rlm_chat_says_what_is_missing_before_it_starts() {
        assert_eq!(ready_for_rlm(&store_with(32_768), "anthropic", "claude", say).await, Ok(()), "the other models are not concerned");
        let short = ready_for_rlm(&store_with(65_536), PROVIDER_ID, "m:8b", say).await.unwrap_err();
        assert!(short.contains("128"), "{short}");
        let gone = ready_for_rlm(&store_with(131_072), PROVIDER_ID, "other:1b", say).await.unwrap_err();
        assert!(gone.contains("Claake"), "{gone}");
    }

    #[test]
    fn the_phone_reads_them_as_the_models_of_the_catalog() {
        assert_eq!(phone_entries(&store_with(32_768)), [json!({
            "provider": "ollama", "id": "m:8b", "label": "m:8b", "thinking": ["off", "low", "medium", "high"], "defaultThinking": "off",
        })]);
    }
}

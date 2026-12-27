//! Settings › Local AI: this computer, the two engines, and the models chosen for Claake.
//!
//! The engines hold the models. Claake only keeps the list of those it uses, to know them when an
//! engine is stopped.

use std::{path::PathBuf, sync::OnceLock};

use claakecode_local::{
    default_context, Builtin, Download, Engine, EngineError, EngineId, LocalModel, LocalProvider, Machine, Measure, Ollama,
    Suggestion, UsedModel, CONTEXTS, MIN_CONTEXT,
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

/// The engine that ships with Claake; `None` in a build made without it.
static BUILTIN: OnceLock<Option<Arc<Builtin>>> = OnceLock::new();
/// One download at a time.
static DOWNLOAD: StdMutex<Option<Downloading>> = StdMutex::new(None);
/// One change of the list at a time.
static LIST: StdMutex<()> = StdMutex::new(());

struct Downloading {
    engine: EngineId,
    name: String,
    progress: Download,
    stop: Arc<Notify>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadRow {
    engine: EngineId,
    name: String,
    #[serde(flatten)]
    progress: Download,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LocalAi {
    machine: Machine,
    /// Memory a model can take at full speed, then at all.
    room: u64,
    most: u64,
    local: EngineRow,
    ollama: EngineRow,
    download: Option<DownloadRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineRow {
    state: EngineState,
    /// Only Ollama says it: the other one is that of Claake.
    version: Option<String>,
    models: Vec<ModelRow>,
    /// Names of the models whose download can go on.
    unfinished: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum EngineState {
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

/// Once the folder of the resources is known. `CLAAKECODE_ENGINE` lets the tests choose the program.
pub(super) fn install(state: &DesktopState, resources: Option<&Path>) {
    let program = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    let program = std::env::var_os("CLAAKECODE_ENGINE")
        .map(PathBuf::from)
        .or_else(|| Some(resources?.join("engine").join(std::env::consts::ARCH).join(program)))
        .filter(|program| program.is_file());
    let builtin = program.and_then(|program| Builtin::new(program, AppStore::default_data_dir().ok()?.join("local-ai")).ok());
    let _ = BUILTIN.set(builtin.map(Arc::new));
    let _ = refresh_providers(state);
}

/// `CLAAKECODE_OLLAMA_URL` lets the tests play Ollama.
fn ollama() -> Ollama {
    Ollama::new(std::env::var("CLAAKECODE_OLLAMA_URL").unwrap_or_else(|_| claakecode_local::OLLAMA_ADDRESS.into()))
}

fn engine(id: EngineId) -> Option<Arc<dyn Engine>> {
    match id {
        EngineId::Local => BUILTIN.get().cloned().flatten().map(|engine| engine as Arc<dyn Engine>),
        EngineId::Ollama => Some(Arc::new(ollama())),
    }
}

fn working(id: EngineId) -> std::result::Result<Arc<dyn Engine>, String> {
    engine(id).ok_or_else(|| say(EngineError::NoStart))
}

pub(super) fn used_models(store: &AppStore) -> Vec<UsedModel> {
    store.load_json_setting(MODELS_KEY).ok().flatten().unwrap_or_default()
}

fn used_with(store: &AppStore, id: EngineId) -> Vec<UsedModel> {
    used_models(store).into_iter().filter(|used| used.engine == id).collect()
}

/// The provider of the chat for the models of an engine, or `None` without any.
fn provider(store: &AppStore, id: EngineId) -> Option<Arc<dyn Provider>> {
    let models = used_with(store, id);
    if models.is_empty() {
        return None;
    }
    Some(Arc::new(LocalProvider::new(engine(id)?, models)))
}

fn refresh_providers(state: &DesktopState) -> std::result::Result<(), String> {
    let mut providers = state.providers.lock().map_err(error_to_string)?;
    for id in EngineId::ALL {
        match provider(&state.store, id) {
            Some(provider) => providers.insert(id.as_str().into(), provider),
            None => providers.remove(id.as_str()),
        };
    }
    Ok(())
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
    refresh_providers(state)?;
    let _ = app.emit(CHANGED_EVENT, models);
    Ok(())
}

pub(super) fn say(error: EngineError) -> String {
    match error {
        EngineError::Stopped => tr("Ollama ne répond pas : il faut l'ouvrir, puis réessayer.", "Ollama does not answer: open it, then try again."),
        EngineError::NoStart if cfg!(target_os = "macos") => tr(
            "Le moteur de Claake n'a pas pu démarrer. Il demande macOS 13.3 ou plus récent.",
            "The engine of Claake could not start. It needs macOS 13.3 or later.",
        ),
        EngineError::NoStart => tr("Le moteur de Claake n'a pas pu démarrer sur cet ordinateur.", "The engine of Claake could not start on this computer."),
        EngineError::UnknownModel => tr("Ce modèle est introuvable : le nom est à vérifier.", "This model cannot be found: check its name."),
        EngineError::Cut => tr(
            "Le téléchargement n'a pas pu continuer : la connexion à Internet est à vérifier. Il reprendra là où il en était.",
            "The download could not go on: check the internet connection. It will continue from there.",
        ),
        EngineError::Remote => tr(
            "Ce modèle tourne sur les serveurs d'Ollama, pas sur cet ordinateur : Claake ne l'utilise pas.",
            "This model runs on the servers of Ollama, not on this computer: Claake does not use it.",
        ),
        EngineError::DiskFull => tr("Il n'y a plus assez de place sur le disque.", "There is not enough space left on the disk."),
        EngineError::TooBig => tr(
            "Ce modèle prend trop de mémoire pour cet ordinateur. Une conversation plus courte ou un modèle plus petit peut suffire.",
            "This model takes too much memory for this computer. A shorter conversation or a smaller model may be enough.",
        ),
        EngineError::TooSlow => tr(
            "Pas de réponse en 5 minutes : ce modèle est trop lent pour cet ordinateur.",
            "No answer within 5 minutes: this model is too slow for this computer.",
        ),
        EngineError::Refused(message) => return message,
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
    let machine = tokio::task::spawn_blocking(Machine::detect);
    let (machine, local, ollama) = tokio::join!(machine, look_at_builtin(&app, &state), look_at_ollama(&app, &state));
    let machine = machine.map_err(error_to_string)?;
    let download = DOWNLOAD.lock().map_err(error_to_string)?;
    let download = download.as_ref().map(|current| DownloadRow { engine: current.engine, name: current.name.clone(), progress: current.progress });
    Ok(LocalAi { room: machine.room(), most: machine.most(), machine, local: local?, ollama: ollama?, download })
}

async fn look_at_builtin(app: &AppHandle, state: &DesktopState) -> std::result::Result<EngineRow, String> {
    let Some(engine) = engine(EngineId::Local) else { return Ok(asleep(state, EngineId::Local, EngineState::Missing)) };
    match engine.installed(&used_models(&state.store)).await {
        Ok(models) => awake(app, state, &*engine, models, None).await,
        Err(EngineError::NoStart) => Ok(asleep(state, EngineId::Local, EngineState::Stopped)),
        Err(error) => Err(say(error)),
    }
}

async fn look_at_ollama(app: &AppHandle, state: &DesktopState) -> std::result::Result<EngineRow, String> {
    let ollama = ollama();
    match ollama.version().await {
        Some(version) => {
            let models = ollama.installed(&used_models(&state.store)).await.map_err(say)?;
            awake(app, state, &ollama, models, Some(version)).await
        }
        None if ollama_app().or_else(ollama_program).is_some() => Ok(asleep(state, EngineId::Ollama, EngineState::Stopped)),
        None => Ok(asleep(state, EngineId::Ollama, EngineState::Missing)),
    }
}

async fn awake(app: &AppHandle, state: &DesktopState, engine: &dyn Engine, models: Vec<LocalModel>, version: Option<String>) -> std::result::Result<EngineRow, String> {
    let id = engine.id();
    // Removed outside Claake.
    change(app, state, |used| used.retain(|used| used.engine != id || models.iter().any(|model| model.name == used.model.name)))?;
    let used = used_with(&state.store, id);
    Ok(EngineRow {
        state: EngineState::Running,
        version,
        models: models.into_iter().map(|model| row(model, &used)).collect(),
        unfinished: engine.unfinished().await.map_err(say)?,
    })
}

/// Only the models that Claake knows.
fn asleep(state: &DesktopState, id: EngineId, how: EngineState) -> EngineRow {
    let used = used_with(&state.store, id);
    EngineRow { state: how, version: None, models: used.iter().map(|one| row(one.model.clone(), &used)).collect(), unfinished: Vec::new() }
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
        if let Ok(list) = claakecode_local::parse_suggested(&text) {
            state.store.save_json_setting(SUGGESTED_KEY, &text).map_err(error_to_string)?;
            return Ok(list);
        }
    }
    let kept = state.store.load_json_setting::<String>(SUGGESTED_KEY).ok().flatten();
    let kept = kept.and_then(|text| claakecode_local::parse_suggested(&text).ok());
    kept.map_or_else(|| claakecode_local::parse_suggested(SUGGESTED_HERE), Ok)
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
            claakecode_core::computer::clean(&mut serve).arg("serve");
            serve
        }
        (None, None) => return Err(tr("Ollama n'est pas installé.", "Ollama is not installed.").into()),
    };
    let quiet = std::process::Stdio::null;
    command.stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().map_err(error_to_string)?;
    let ollama = ollama();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if ollama.version().await.is_some() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(say(EngineError::Stopped))
}

/// Downloads a model when it is not here yet, then uses it in Claake.
#[tauri::command]
pub(super) async fn local_ai_add(app: AppHandle, state: State<'_, DesktopState>, engine: EngineId, name: String) -> std::result::Result<(), String> {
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

    let (id, name) = (engine, name.trim().to_string());
    let engine = working(id)?;
    let model = match engine.model(&name).await {
        Ok(model) => model,
        Err(EngineError::UnknownModel) => {
            let stop = Arc::new(Notify::new());
            let place = {
                let mut current = DOWNLOAD.lock().map_err(error_to_string)?;
                if current.is_some() {
                    return Err(tr("Un téléchargement est déjà en cours.", "A download is already running.").into());
                }
                *current = Some(Downloading { engine: id, name: name.clone(), progress: Download::default(), stop: stop.clone() });
                Place(app.clone())
            };
            let mut told: Option<std::time::Instant> = None;
            let mut tell = |progress| {
                if let Ok(mut current) = DOWNLOAD.lock() {
                    if let Some(current) = current.as_mut() {
                        current.progress = progress;
                    }
                }
                // Ollama says it many times per second.
                if told.map_or(true, |told: std::time::Instant| told.elapsed() > Duration::from_millis(250)) {
                    told = Some(std::time::Instant::now());
                    let _ = app.emit(PROGRESS_EVENT, DownloadRow { engine: id, name: name.clone(), progress });
                }
            };
            tokio::select! {
                result = engine.pull(&name, &mut tell) => result.map_err(say)?,
                () = stop.notified() => return Ok(()),
            }
            let model = engine.model(&name).await.map_err(say)?;
            // The row stays until the model is ready: the engine of Claake then loads it once.
            let used = use_model(&app, &state, &*engine, model, None).await;
            drop(place);
            return used;
        }
        Err(error) => return Err(say(error)),
    };
    use_model(&app, &state, &*engine, model, None).await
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
pub(super) async fn local_ai_use(app: AppHandle, state: State<'_, DesktopState>, engine: EngineId, name: String, context: Option<u32>) -> std::result::Result<(), String> {
    let engine = working(engine)?;
    let model = engine.model(&name).await.map_err(say)?;
    use_model(&app, &state, &*engine, model, context).await
}

async fn use_model(app: &AppHandle, state: &DesktopState, engine: &dyn Engine, model: LocalModel, context: Option<u32>) -> std::result::Result<(), String> {
    refuse_unfit(&model)?;
    let id = engine.id();
    let machine = tokio::task::spawn_blocking(Machine::detect).await.map_err(error_to_string)?;
    let context_window = context.unwrap_or_else(|| default_context(&model, machine.room())).clamp(MIN_CONTEXT, model.max_context);
    // Ollama refuses by itself. The engine of Claake would take the memory of the other applications.
    if id == EngineId::Local && model.memory_bytes(context_window) > machine.most() {
        return Err(say(EngineError::TooBig));
    }
    let model = engine.prepare(model, context_window).await.map_err(say)?;
    if let Err(unfit) = refuse_unfit(&model) {
        engine.forget(&model.name).await.map_err(say)?;
        return Err(unfit);
    }
    change(app, state, |used| {
        let same = |used: &UsedModel| used.engine == id && used.model.name == model.name;
        let measure = used.iter().find(|used| same(used) && used.context_window == context_window).and_then(|used| used.measure.clone());
        let place = used.iter().position(same);
        let new = UsedModel { engine: id, model, context_window, measure };
        match place {
            Some(place) => used[place] = new,
            None => used.push(new),
        }
    })?;
    // The open RLM chats select their model again, with its new length of conversation.
    rlm::forget_model_selections(state).await;
    Ok(())
}

fn refuse_unfit(model: &LocalModel) -> std::result::Result<(), String> {
    if model.fits_claake() {
        return Ok(());
    }
    Err(if model.max_context == 0 {
        tr("Ce modèle est installé, mais le moteur de Claake n'arrive pas à le lire. Il est peut-être trop récent pour lui.", "This model is installed, but the engine of Claake cannot read it. It may be too recent for it.")
    } else if model.supports_tools {
        tr("Ce modèle est installé, mais il ne retient pas une conversation assez longue pour Claake.", "This model is installed, but it cannot hold a conversation long enough for Claake.")
    } else {
        tr("Ce modèle est installé, mais il ne sait pas se servir des outils de Claake.", "This model is installed, but it cannot use the tools of Claake.")
    }
    .into())
}

fn drop_model(app: &AppHandle, state: &DesktopState, id: EngineId, name: &str) -> std::result::Result<(), String> {
    change(app, state, |used| used.retain(|used| used.engine != id || used.model.name != name))
}

/// The model stays on the computer.
#[tauri::command]
pub(super) async fn local_ai_stop_using(app: AppHandle, state: State<'_, DesktopState>, engine: EngineId, name: String) -> std::result::Result<(), String> {
    drop_model(&app, &state, engine, &name)?;
    match working(engine)?.forget(&name).await {
        // The variant of Ollama takes no room; it goes away with the model.
        Ok(()) | Err(EngineError::Stopped | EngineError::NoStart) => Ok(()),
        Err(error) => Err(say(error)),
    }
}

/// Removes the model from the computer, or what was downloaded of it.
#[tauri::command]
pub(super) async fn local_ai_delete(app: AppHandle, state: State<'_, DesktopState>, engine: EngineId, name: String) -> std::result::Result<(), String> {
    working(engine)?.remove(&name).await.map_err(say)?;
    drop_model(&app, &state, engine, &name)
}

/// Asks the model two short questions, to know its speed and whether it uses tools.
#[tauri::command]
pub(super) async fn local_ai_measure(app: AppHandle, state: State<'_, DesktopState>, engine: EngineId, name: String) -> std::result::Result<(), String> {
    let id = engine;
    let used = used_with(&state.store, id).into_iter().find(|used| used.model.name == name);
    let used = used.ok_or_else(|| say(EngineError::UnknownModel))?;
    let engine = working(id)?;
    engine.wake(&used).await.map_err(say)?;
    let measure = engine.measure(&used.model).await.map_err(say)?;
    change(&app, &state, |models| {
        let same = |model: &&mut UsedModel| model.engine == id && model.model.name == name && model.context_window == used.context_window;
        if let Some(model) = models.iter_mut().find(same) {
            model.measure = Some(measure);
        }
    })
}

/// Before each message of an RLM chat: RLM calls the engine by itself, and cannot say in the
/// language of the user what is missing. Does nothing for the other models. `words` writes a
/// refusal of the engine: with `say`, or as it is for the chat, which shows its own way out.
pub(super) async fn ready_for_rlm(store: &AppStore, provider: &str, name: &str, words: fn(EngineError) -> String) -> std::result::Result<(), String> {
    let Some(id) = EngineId::of(provider) else { return Ok(()) };
    let used = used_with(store, id).into_iter().find(|used| used.model.name == name);
    let used = used.ok_or_else(|| tr("Ce modèle n'est plus dans Claake : il se rajoute dans Réglages › IA locale.", "This model is no longer in Claake: add it in Settings › Local AI."))?;
    if used.context_window < RLM_MIN_CONTEXT {
        return Err(tr(
            "Le chat RLM demande une conversation d'au moins 128 000 tokens : elle se règle dans Réglages › IA locale.",
            "The RLM chat needs conversations of at least 128,000 tokens: choose that length in Settings › Local AI.",
        )
        .into());
    }
    engine(id).ok_or(EngineError::NoStart).map_err(words)?.wake(&used).await.map_err(words)
}

/// Gives the models of this computer to RLM. Returns whether there is one.
pub(super) fn declare_to_rlm(store: &AppStore, agent_dir: &Path) -> std::result::Result<bool, String> {
    let engines = EngineId::ALL.into_iter().filter_map(engine).collect::<Vec<_>>();
    let models = used_models(store);
    claakecode_app::prime::declare_local_models(agent_dir, &engines, &models).map_err(error_to_string)?;
    Ok(!models.is_empty())
}

/// The name of a model for RLM: its engine knows it under a second name, with the setting of Claake.
pub(super) fn wire_name(provider: &str, name: &str) -> String {
    EngineId::of(provider).and_then(engine).map_or_else(|| name.to_string(), |engine| engine.wire_name(name))
}

/// The same models for the phone, in the shape of the catalog.
pub(super) fn phone_entries(store: &AppStore) -> Vec<Value> {
    used_models(store)
        .into_iter()
        .map(|used| {
            let thinking: &[&str] = if used.model.supports_thinking { &["off", "low", "medium", "high"] } else { &["off"] };
            json!({ "provider": used.engine.as_str(), "id": used.model.name, "label": used.model.label, "thinking": thinking, "defaultThinking": "off" })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(name: &str, max_context: u32, supports_tools: bool) -> LocalModel {
        LocalModel {
            name: name.into(), label: name.into(), size_bytes: 6_000_000_000, parameters: None, max_context,
            base_bytes: 6_600_000_000, token_bytes: 100_000,
            supports_tools, supports_images: false, supports_thinking: true,
        }
    }

    fn store_with(context_window: u32) -> AppStore {
        let store = AppStore::in_memory().unwrap();
        let used = UsedModel { engine: EngineId::Ollama, model: model("m:8b", 262_144, true), context_window, measure: None };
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
        assert!(provider(&AppStore::in_memory().unwrap(), EngineId::Ollama).is_none());
        assert!(provider(&store_with(32_768), EngineId::Local).is_none());
        let provider = provider(&store_with(32_768), EngineId::Ollama).unwrap();
        assert_eq!(provider.capabilities(&ModelRef::new("ollama", "m:8b")).unwrap().context_window, 32_768);
        assert!(provider.capabilities(&ModelRef::new("anthropic", "m:8b")).is_none());
    }

    #[tokio::test]
    async fn the_rlm_chat_says_what_is_missing_before_it_starts() {
        assert_eq!(ready_for_rlm(&store_with(32_768), "anthropic", "claude", say).await, Ok(()), "the other models are not concerned");
        let short = ready_for_rlm(&store_with(65_536), "ollama", "m:8b", say).await.unwrap_err();
        assert!(short.contains("128"), "{short}");
        let gone = ready_for_rlm(&store_with(131_072), "ollama", "other:1b", say).await.unwrap_err();
        assert!(gone.contains("Claake"), "{gone}");
    }

    #[test]
    fn the_phone_reads_them_as_the_models_of_the_catalog() {
        assert_eq!(phone_entries(&store_with(32_768)), [json!({
            "provider": "ollama", "id": "m:8b", "label": "m:8b", "thinking": ["off", "low", "medium", "high"], "defaultThinking": "off",
        })]);
    }
}

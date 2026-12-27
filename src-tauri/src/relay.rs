//! Settings › Sandbox: the simple requests of the chat, given to a model of this computer.

use claakecode_app::relay::{ask, Choice, Relay, RelayResult, RelaySettings, Reply};

use crate::*;

const TRIAL_EVENT: &str = "relay-trial";
/// Longest wait for the first word of a trial. The user can stop it before.
const TRIAL_PATIENCE: Duration = Duration::from_secs(900);

/// Ends the trials that run.
static STOP: Notify = Notify::const_new();

#[derive(Debug, Clone, Serialize)]
struct TrialText<'a> {
    model: &'a ModelRef,
    delta: &'a str,
}

/// What the user saved, or `None` the first time.
#[tauri::command]
pub(super) fn relay_settings(state: State<'_, DesktopState>) -> std::result::Result<Option<RelaySettings>, String> {
    RelaySettings::load(&state.store).map_err(error_to_string)
}

#[tauri::command]
pub(super) fn save_relay_settings(state: State<'_, DesktopState>, settings: RelaySettings) -> std::result::Result<(), String> {
    settings.save(&state.store).map_err(error_to_string)
}

/// Who would answer this request.
#[tauri::command]
pub(super) fn relay_choose(settings: RelaySettings, prompt: String) -> Choice {
    settings.choose(&prompt)
}

/// Tokens read before the request: by the small model, then by the model of the chat.
#[tauri::command]
pub(super) fn relay_weights(state: State<'_, DesktopState>, settings: RelaySettings, workspace_path: String) -> std::result::Result<(u32, u32), String> {
    let workspace = normalize_workspace_root(&workspace_path).map_err(error_to_string)?;
    let skills = state.store.load_skill_settings().map_err(error_to_string)?;
    let system = system_prompt_for_workspace(&workspace, &state.system_prompt, &skills, state.store.claaky_enabled()).map_err(error_to_string)?;
    let tools = tool_descriptors_for_workspace(&workspace, AgentMode::Act, &skills);
    let chat = ProviderRequest::new(state.default_model.clone(), Vec::new()).with_system(system).with_tools(tools);
    let small = settings.request(state.default_model.clone(), &[], "");
    Ok((claakecode_openrouter::rough_token_estimate(&small), claakecode_openrouter::rough_token_estimate(&chat)))
}

/// The answer of a model to a trial: the small one, or the one it is compared with. Both read the same.
#[tauri::command]
pub(super) async fn relay_try(app: AppHandle, state: State<'_, DesktopState>, settings: RelaySettings, model: ModelRef, prompt: String) -> std::result::Result<Reply, String> {
    let provider = provider_from_registry(&state, &model.provider)?;
    let mut request = settings.request(model.clone(), &[], &prompt);
    if claakecode_local::EngineId::of(&model.provider).is_none() {
        // Some online models always think.
        request.effort = None;
    }
    let tell = |delta: &str| drop(app.emit(TRIAL_EVENT, TrialText { model: &model, delta }));
    tokio::select! {
        reply = ask(&*provider, request, TRIAL_PATIENCE, tell) => reply,
        _ = STOP.notified() => Err("stopped".into()),
    }
}

#[tauri::command]
pub(super) fn relay_stop() {
    STOP.notify_waiters();
}

#[tauri::command]
pub(super) fn relay_results(state: State<'_, DesktopState>) -> std::result::Result<Vec<RelayResult>, String> {
    RelayResult::all(&state.store).map_err(error_to_string)
}

/// Keeps a trial, with what the user thinks of it.
#[tauri::command]
pub(super) fn relay_judge(state: State<'_, DesktopState>, result: RelayResult) -> std::result::Result<(), String> {
    result.record(&state.store).map_err(error_to_string)
}

#[tauri::command]
pub(super) fn relay_forget(state: State<'_, DesktopState>) -> std::result::Result<(), String> {
    RelayResult::forget_all(&state.store).map_err(error_to_string)
}

/// Whether the small model could answer this message: words alone, written by the user.
pub(super) fn is_plain(input: &SendMessageInput) -> bool {
    input.relay != Some(false)
        && input.attachments.is_empty()
        && !input.voice
        && !input.unattended
        && input.plan_control.is_none()
        && !matches!(input.message_visibility, Some(MessageVisibilityInput::SystemReminder))
}

/// The small model that tries a request first, if the rules give it one.
pub(super) fn for_turn(state: &DesktopState, workspace: &Path, mode: AgentMode, chat: &ModelRef, text: &str) -> Option<Relay> {
    if !matches!(mode, AgentMode::Act | AgentMode::Ask) || claakecode_local::EngineId::of(&chat.provider).is_some() || crate::taff::is_space(workspace) {
        return None;
    }
    let settings = RelaySettings::load(&state.store).ok().flatten().filter(|settings| settings.on)?;
    let Choice::Local { rule, .. } = settings.choose(text) else { return None };
    let model = &settings.rules[rule].model;
    // It may have been removed since.
    let label = local_ai::used_models(&state.store).into_iter().find(|used| used.reference() == *model)?.model.label;
    let provider = provider_from_registry(state, &model.provider).ok()?;
    Some(Relay { settings, rule, provider, label })
}

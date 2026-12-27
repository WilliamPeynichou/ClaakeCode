//! Settings › Model routing: the simple requests of the chat, given to the models of this computer.

use claakecode_app::relay::{Flow, Harness, Problem, Relay, RelayResult, Reply, Results, Small, Step, TrialEvent};
use tauri::ipc::Channel;

use crate::*;

/// Ends the trials that run.
static STOP: Notify = Notify::const_new();

type Problems = Vec<(String, Problem)>;

/// What the screen of the boxes needs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RelayPlan {
    /// The one of the user, or nothing before the first change.
    saved: Option<Flow>,
    suggested: Flow,
    /// Of this computer, with their names for the user.
    models: Vec<(ModelRef, String)>,
    problems: Problems,
}

/// Nothing without a model of this computer.
#[tauri::command]
pub(super) fn relay_plan(state: State<'_, DesktopState>, french: bool) -> std::result::Result<Option<RelayPlan>, String> {
    let models: Vec<_> = local_ai::used_models(&state.store).into_iter().map(|used| (used.reference(), used.model.label)).collect();
    let Some((first, _)) = models.first() else { return Ok(None) };
    let suggested = Flow::suggested(first.clone(), french);
    let saved = Flow::load(&state.store).map_err(error_to_string)?;
    let problems = problems(&state, saved.as_ref().unwrap_or(&suggested));
    Ok(Some(RelayPlan { saved, suggested, models, problems }))
}

#[tauri::command]
pub(super) fn save_relay_flow(state: State<'_, DesktopState>, flow: Flow) -> std::result::Result<Problems, String> {
    flow.save(&state.store).map_err(error_to_string)?;
    Ok(problems(&state, &flow))
}

fn problems(state: &DesktopState, flow: &Flow) -> Problems {
    let models: Vec<_> = local_ai::used_models(&state.store).iter().map(|used| used.reference()).collect();
    flow.problems(&models).into_iter().map(|(id, problem)| (id.into(), problem)).collect()
}

/// Tokens read before the request: with these instructions, then by the model of the chat.
#[tauri::command]
pub(super) fn relay_weights(state: State<'_, DesktopState>, instructions: String, workspace_path: String) -> std::result::Result<(u32, u32), String> {
    let workspace = normalize_workspace_root(&workspace_path).map_err(error_to_string)?;
    let skills = state.store.load_skill_settings().map_err(error_to_string)?;
    let system = system_prompt_for_workspace(&workspace, &state.system_prompt, &skills, state.store.claaky_enabled()).map_err(error_to_string)?;
    let tools = tool_descriptors_for_workspace(&workspace, AgentMode::Act, &skills);
    let chat = ProviderRequest::new(state.default_model.clone(), Vec::new()).with_system(system).with_tools(tools);
    let small = ProviderRequest::new(state.default_model.clone(), Vec::new()).with_system(instructions);
    Ok((claakecode_openrouter::rough_token_estimate(&small), claakecode_openrouter::rough_token_estimate(&chat)))
}

/// Follows a request through the boxes, from the first one or from `start`. Nothing when the user stops it.
#[tauri::command]
pub(super) async fn relay_try(
    state: State<'_, DesktopState>, flow: Flow, start: Option<String>, prompt: String, on_event: Channel<TrialEvent>,
) -> std::result::Result<Option<Vec<Step>>, String> {
    let relay = Relay { flow, models: small_models(&state) };
    let tell = |event| drop(on_event.send(event));
    Ok(tokio::select! {
        steps = relay.trial(&state.store, start.as_deref(), &prompt, tell) => Some(steps),
        _ = STOP.notified() => None,
    })
}

/// The answer of another model that is told the same as a box.
#[tauri::command]
pub(super) async fn relay_compare(state: State<'_, DesktopState>, harness: Harness, model: ModelRef, prompt: String) -> std::result::Result<Option<Reply>, String> {
    let provider = provider_from_registry(&state, &model.provider)?;
    tokio::select! {
        reply = harness.compare(&*provider, model, &prompt) => reply.map(Some),
        _ = STOP.notified() => Ok(None),
    }
}

#[tauri::command]
pub(super) fn relay_stop() {
    STOP.notify_waiters();
}

#[tauri::command]
pub(super) fn relay_results(state: State<'_, DesktopState>) -> std::result::Result<Results, String> {
    Results::load(&state.store).map_err(error_to_string)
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

fn small_models(state: &DesktopState) -> Vec<Small> {
    let found = local_ai::used_models(&state.store).into_iter().filter_map(|used| {
        let model = used.reference();
        let provider = provider_from_registry(state, &model.provider).ok()?;
        Some(Small { model, label: used.model.label, provider })
    });
    found.collect()
}

/// Whether a small model could answer this message: words alone, written by the user.
pub(super) fn is_plain(input: &SendMessageInput) -> bool {
    input.relay != Some(false)
        && input.attachments.is_empty()
        && !input.voice
        && !input.unattended
        && input.plan_control.is_none()
        && !matches!(input.message_visibility, Some(MessageVisibilityInput::SystemReminder))
}

/// The way of a request, when it goes through a small model.
pub(super) fn for_turn(state: &DesktopState, workspace: &Path, mode: AgentMode, chat: &ModelRef, text: &str) -> Option<Relay> {
    if !matches!(mode, AgentMode::Act | AgentMode::Ask) || claakecode_local::EngineId::of(&chat.provider).is_some() || crate::taff::is_space(workspace) {
        return None;
    }
    let flow = Flow::load(&state.store).ok().flatten().filter(|flow| flow.on)?;
    let relay = Relay { flow, models: small_models(state) };
    relay.tries(text).then_some(relay)
}

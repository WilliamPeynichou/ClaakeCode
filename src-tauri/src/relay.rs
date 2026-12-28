//! Small models of this computer for the simple requests: the screen of Settings › Model routing, and the mode of the chats
//! that follows its boxes.

use std::{sync::PoisonError, time::Instant};

use claakecode_app::{
    relay::{
        is_local_exchange,
        screen::{Needs, RelayScreen, ScreenEvent},
        Asked, Flow, Relay, RelayResult, Small,
    },
    screen::Drawing,
};
use tauri::ipc::Channel;

use crate::*;

/// The screen, since it was last opened.
static SCREEN: StdMutex<Option<RelayScreen>> = StdMutex::new(None);

fn screen() -> Option<RelayScreen> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// `show`: for the drawings that do not come from an action of the user.
#[tauri::command]
pub(super) async fn relay_open(state: State<'_, DesktopState>, workspace_path: String, french: bool, show: Channel<Drawing>) -> std::result::Result<Drawing, String> {
    let state = state.inner().clone();
    let needs = Needs {
        store: state.store.clone(),
        french,
        models: small_models(&state),
        tokens: claakecode_openrouter::rough_token_estimate,
        chat_tokens: chat_tokens(&state, &workspace_path)?,
        provider: Box::new(move |model| provider_from_registry(&state, &model.provider)),
    };
    let screen = RelayScreen::open(needs, move |drawing| drop(show.send(drawing)));
    let drawing = screen.draw();
    *SCREEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(screen);
    Ok(drawing)
}

#[tauri::command]
pub(super) async fn relay_event(event: ScreenEvent) -> std::result::Result<Drawing, String> {
    Ok(screen().ok_or("this screen is not open")?.event(event))
}

/// What the model of the chat reads before a request.
fn chat_tokens(state: &DesktopState, workspace_path: &str) -> std::result::Result<u32, String> {
    let workspace = normalize_workspace_root(workspace_path).map_err(error_to_string)?;
    let skills = state.store.load_skill_settings().map_err(error_to_string)?;
    let system = system_prompt_for_workspace(&workspace, &state.system_prompt, &skills, state.store.claaky_enabled()).map_err(error_to_string)?;
    let tools = tool_descriptors_for_workspace(&workspace, AgentMode::Act, &skills);
    let request = ProviderRequest::new(state.default_model.clone(), Vec::new()).with_system(system).with_tools(tools);
    Ok(claakecode_openrouter::rough_token_estimate(&request))
}

fn small_models(state: &DesktopState) -> Vec<Small> {
    let found = local_ai::used_models(&state.store).into_iter().filter_map(|used| {
        let model = used.reference();
        let provider = provider_from_registry(state, &model.provider).ok()?;
        Some(Small { model, label: used.model.label, provider })
    });
    found.collect()
}

/// Whether the user chose the boxes for this message, and a small model could answer it: it sees neither files nor images.
pub(super) fn is_for_boxes(input: &SendMessageInput) -> bool {
    input.mode == Some(AgentModeInput::Relay)
        && input.attachments.is_empty()
        && !input.voice
        && !input.unattended
        && input.plan_control.is_none()
        && !matches!(input.message_visibility, Some(MessageVisibilityInput::SystemReminder))
}

/// The way of a request, when it goes through a small model. Until the user changes the boxes, they are the first ones.
pub(super) fn way_of(state: &DesktopState, workspace: &Path, text: &str) -> Option<Relay> {
    if crate::taff::is_space(workspace) {
        return None;
    }
    let models = small_models(state);
    let first = models.first()?.model.clone();
    let flow = Flow::load(&state.store).ok()?.unwrap_or_else(|| Flow::suggested(first, i18n::french()));
    let relay = Relay { flow, models };
    relay.tries(text).then_some(relay)
}

/// The results have changed.
pub(super) fn refresh() {
    if let Some(screen) = screen() {
        screen.refresh();
    }
}

/// What happened to a request of an RLM chat before its engine.
pub(super) enum BeforeEngine {
    Answered,
    /// The small models left it. The chat has kept the request.
    Left,
    /// The engine is already at work: the request waits for it, as any other.
    Busy,
}

/// Gives a request of an RLM chat to the small models. The engine is not even started for the ones they answer.
pub(super) async fn before_the_engine(
    app: &AppHandle, state: &DesktopState, workspace_id: &str, conversation_id: &str, relay: Relay, text: &str, (count, earlier): (usize, &[ChatMessage]),
) -> std::result::Result<BeforeEngine, String> {
    let (cancel, mut commands) = mpsc::unbounded_channel();
    {
        let mut active = state.active_turns.lock().await;
        if active.contains_key(conversation_id) {
            return Ok(BeforeEngine::Busy);
        }
        active.insert(conversation_id.to_string(), TurnCancel::new(cancel));
    }
    register_active_turn(app, state, workspace_id, conversation_id).await;
    let tell = |event| drop(emit_agent_event(app, workspace_id, conversation_id, &event));
    tell(AgentEvent::TurnStarted);
    let started = Instant::now();
    let saved = state.store.append_conversation_message(workspace_id, conversation_id, &ChatMessage::user_text(text));
    let tried = relay.answer(&Asked { text, earlier, chat: Some((conversation_id.to_string(), count)) }, &state.store, &tell, &mut commands).await;
    let saved = saved.and_then(|()| state.store.append_conversation_messages(workspace_id, conversation_id, tried.message().as_slice()));
    refresh();
    let interrupted = tried.answer.as_ref().map(|answer| answer.interrupted);
    if interrupted == Some(false) {
        tell(AgentEvent::TextFinished);
    }
    rlm::clear_rlm_active(app, state, conversation_id).await;
    match interrupted {
        Some(true) => tell(AgentEvent::Interrupted),
        Some(false) => tell(AgentEvent::TurnFinished { duration_ms: Some(started.elapsed().as_millis() as i64) }),
        None => {}
    }
    saved.map_err(error_to_string)?;
    Ok(if interrupted.is_some() { BeforeEngine::Answered } else { BeforeEngine::Left })
}

/// The same request, now for the engine of an RLM chat: the local answer, that it has not read, goes away.
pub(super) fn take_back(state: &DesktopState, workspace_id: &str, conversation_id: &str, index: usize, text: &str) -> std::result::Result<(), String> {
    let conversation = state.store.load_conversation(workspace_id, conversation_id).map_err(error_to_string)?;
    let Some(mut conversation) = conversation.filter(|conversation| is_local_exchange(conversation.history.get(index..).unwrap_or_default())) else { return Ok(()) };
    RelayResult::asked_again(&state.store, conversation_id, index, &conversation.history[index], text).map_err(error_to_string)?;
    refresh();
    conversation.history.truncate(index);
    state.store.save_conversation(&conversation).map_err(error_to_string)
}

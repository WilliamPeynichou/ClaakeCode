//! Agent bench and SQL lesson commands. The bundled corpus runs with an explicitly selected
//! classic or native Prime RLM engine and spends model quota. Native memories are not validated.
use crate::*;
use claakecode_app::bench::{self, BenchHarness, BenchTask, BundledTasks, TaskOutcome};
use claakecode_app::lessons::{Lesson, NewLesson};
use claakecode_app::model_turns::{turn_cost, ModelTurn};
use claakecode_app::prime::CompactionProfile;
use claakecode_app::token_tally::UsageCoverage;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

const MAX_REPETITIONS: u32 = 5;
/// Runs per targeted task and per series (without, then with the lesson).
const VALIDATION_REPETITIONS: u32 = 5;
/// Tasks outside the lesson's tags, run without and with it to catch regressions elsewhere.
const CONTROL_TASKS: usize = 3;
const CONTROL_REPETITIONS: u32 = 2;
const BASE_SYSTEM: &str = "You are a coding agent working in the current directory. Complete the task with your tools, verify your work, then stop.";

/// One bench at a time: the cancel handle of the running task, if any.
static ACTIVE: Mutex<Option<TurnCancel>> = Mutex::new(None);

struct ActiveGuard;
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None;
        }
    }
}

fn begin() -> Result<ActiveGuard, String> {
    let mut active = ACTIVE.lock().map_err(error_to_string)?;
    if active.is_some() {
        return Err(crate::i18n::tr(
            "un bench est déjà en cours",
            "a bench run is already active",
        )
        .into());
    }
    *active = Some(TurnCancel::empty());
    Ok(ActiveGuard)
}

fn stopped() -> bool {
    ACTIVE
        .lock()
        .ok()
        .and_then(|active| active.as_ref().map(TurnCancel::is_cancelled))
        .unwrap_or(true)
}

/// One side of a duel.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BenchArm {
    harness: BenchHarness,
    /// RLM only; the default keeps today's compaction.
    #[serde(default)]
    engine: CompactionProfile,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StartBenchDuelInput {
    provider_id: String,
    model_id: String,
    tags: Vec<String>,
    repetitions: u32,
    /// Baseline first.
    arms: [BenchArm; 2],
    /// No new pair starts once this share of the five-hour window is used, in percent.
    stop_at_percent: Option<f64>,
    /// `started_at_ms` of the baseline report of an unfinished duel to go on with.
    resume: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BenchRunReport {
    provider: String,
    model: String,
    #[serde(default)]
    harness: BenchHarness,
    #[serde(default)]
    engine: CompactionProfile,
    tags: Vec<String>,
    started_at_ms: i64,
    /// Runs that this side needs for a whole duel, and how many of them for one task. 0 in old reports.
    #[serde(default)]
    planned: usize,
    #[serde(default)]
    repetitions: u32,
    /// Used share of the five-hour window that ended the duel before its last pair, in percent.
    #[serde(default)]
    paused_at_percent: Option<f64>,
    outcomes: Vec<TaskOutcome>,
    stopped: bool,
    /// Tokens at API list price (your price, else the catalog). `None` when a run was not measured.
    #[serde(default)]
    api_cost_usd: Option<f64>,
}

/// The main RLM session keeps its Claude cache for one hour: writing it costs twice the input price.
fn api_cost(state: &DesktopState, report: &BenchRunReport) -> Option<f64> {
    let prices = state.store.model_prices().ok()?;
    let pricing = claakecode_app::model_turns::effective_pricing(&prices, &report.provider, &report.model)?.0;
    let one_hour = report.harness == BenchHarness::Rlm && report.provider == "anthropic";
    let cost = |outcome: &TaskOutcome| {
        let turn = ModelTurn {
            prompt_tokens: (outcome.usage == UsageCoverage::Complete).then_some(outcome.prompt_tokens),
            output_tokens: Some(outcome.output_tokens),
            cache_read_tokens: Some(outcome.cache_read_tokens),
            cache_creation_tokens: Some(outcome.cache_creation_tokens),
            responses: outcome.tool_rounds + 1,
            ..Default::default()
        };
        let long_writes = if one_hour { outcome.main_cache_creation_tokens as f64 } else { 0.0 };
        let extra = long_writes * (2.0 * pricing.rates.input - pricing.rates.cache_write) / 1_000_000.0;
        Some(turn_cost(&turn, &pricing)? + extra)
    };
    report.outcomes.iter().map(cost).sum()
}

/// One run of one task. `None` when the user has stopped the bench.
async fn run_one(
    state: &DesktopState,
    provider: Option<&Arc<dyn Provider>>,
    model: &ModelRef,
    arm: BenchArm,
    corpus: &BundledTasks,
    task: &BenchTask,
    extra_system: Option<&str>,
) -> Option<TaskOutcome> {
    if stopped() {
        return None;
    }
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let cancel = ACTIVE.lock().ok().and_then(|active| active.clone())?;
    cancel.register(cmd_tx);
    let task_dir = corpus.task_dir(task);
    Some(match arm.harness {
        BenchHarness::Classic => {
            let provider = provider.expect("classic provider resolved before starting").clone();
            let store = state.store.clone();
            let cmd = Some((cancel, cmd_rx));
            bench::run_task(provider, model.clone(), task, &task_dir, store, BASE_SYSTEM, extra_system, cmd).await
        }
        BenchHarness::Rlm => {
            let start = |data_root: PathBuf, workspace: PathBuf, prompt: String| async move {
                let (provider, name) = (&model.provider, &model.name);
                crate::rlm::create_bench_rlm_session(state, &data_root, &workspace, provider, name, &prompt, arm.engine)
                    .await
                    .map_err(anyhow::Error::msg)
            };
            bench::run_rlm_task(task, &task_dir, BASE_SYSTEM, extra_system, cancel, cmd_rx, start).await
        }
    })
}

/// Runs `tasks` x `repetitions` in sequence; stops between tasks (and inside one) on cancel.
async fn run_series(
    app: &AppHandle,
    state: &DesktopState,
    provider: Option<&Arc<dyn Provider>>,
    model: &ModelRef,
    arm: BenchArm,
    corpus: &BundledTasks,
    tasks: &[&BenchTask],
    repetitions: u32,
    extra_system: Option<&str>,
    label: &str,
) -> Vec<TaskOutcome> {
    let total = tasks.len() as u32 * repetitions;
    let mut outcomes = Vec::new();
    for task in tasks {
        for _ in 0..repetitions {
            let Some(outcome) = run_one(state, provider, model, arm, corpus, task, extra_system).await else {
                return outcomes;
            };
            let failed_to_run = outcome.error.is_some();
            outcomes.push(outcome.clone());
            let _ = app.emit(
                "bench-run-progress",
                json!({ "harness": arm.harness, "label": label, "completed": outcomes.len(), "total": total, "outcome": outcome }),
            );
            if failed_to_run {
                return outcomes;
            }
        }
    }
    outcomes
}

fn tasks_with_any_tag<'a>(corpus: &'a BundledTasks, tags: &[String]) -> Vec<&'a BenchTask> {
    corpus.tasks.iter().filter(|task| task.tags.iter().any(|tag| tags.contains(tag))).collect()
}

/// How many bundled tasks a run on these tags covers, so the UI can show the number of agent
/// runs before anything starts.
#[tauri::command]
pub(super) fn count_bench_tasks(tags: Vec<String>) -> Result<usize, String> {
    let corpus = BundledTasks::load().map_err(error_to_string)?;
    Ok(tasks_with_any_tag(&corpus, &tags).len())
}

/// Every task once, then every task again: a duel that ends early has seen as many tasks as possible.
fn pairs<'a>(tasks: &[&'a BenchTask], repetitions: u32) -> Vec<&'a BenchTask> {
    (0..repetitions).flat_map(|_| tasks.iter().copied()).collect()
}

/// The side that plays first changes with each pair, so that neither always finds the machine warm.
fn playing_order(pair: usize) -> [usize; 2] {
    if pair % 2 == 0 { [0, 1] } else { [1, 0] }
}

/// A pair counts only when both sides have run: what comes after the last whole pair is played again.
fn keep_whole_pairs(reports: &mut [BenchRunReport; 2]) {
    let ran = |report: &BenchRunReport| report.outcomes.iter().take_while(|outcome| outcome.error.is_none()).count();
    let whole = ran(&reports[0]).min(ran(&reports[1]));
    for report in reports {
        report.outcomes.truncate(whole);
        report.stopped = false;
        report.paused_at_percent = None;
    }
}

fn saved_runs(state: &DesktopState) -> Vec<BenchRunReport> {
    state.store.load_json_setting("bench_runs").ok().flatten().unwrap_or_default()
}

/// Saved after each pair: closing the app loses at most one.
fn save_duel(state: &DesktopState, reports: &mut [BenchRunReport; 2]) -> Result<(), String> {
    let mut history = saved_runs(state);
    history.retain(|run| reports.iter().all(|report| report.started_at_ms != run.started_at_ms));
    for report in reports.iter_mut() {
        report.api_cost_usd = api_cost(state, report);
    }
    history.extend(reports.iter().cloned());
    let keep = history.len().saturating_sub(20);
    state.store.save_json_setting("bench_runs", &history[keep..].to_vec()).map_err(error_to_string)
}

/// Both sides play each task one after the other, so a duel that ends early still compares whole pairs.
#[tauri::command]
pub(super) async fn start_bench_duel(
    app: AppHandle,
    state: State<'_, DesktopState>,
    input: StartBenchDuelInput,
) -> Result<[BenchRunReport; 2], String> {
    if input.tags.is_empty() {
        return Err(crate::i18n::tr(
            "au moins un tag est requis : chaque tâche consomme du quota du modèle",
            "at least one tag is required: each task spends model quota",
        )
        .into());
    }
    if input.repetitions == 0 || input.repetitions > MAX_REPETITIONS {
        return Err(format!("repetitions must be between 1 and {MAX_REPETITIONS}"));
    }
    if cfg!(windows) {
        return Err(crate::i18n::tr(
            "le duel vérifie ses tâches avec des commandes qui ne tournent pas encore sous Windows",
            "the duel checks its tasks with commands that do not run on Windows yet",
        )
        .into());
    }
    let classic = input.arms.iter().any(|arm| arm.harness == BenchHarness::Classic);
    let provider = classic.then(|| provider_from_registry(&state, &input.provider_id)).transpose()?;
    let model = ModelRef::new(&input.provider_id, &input.model_id);
    let corpus = BundledTasks::load().map_err(error_to_string)?;
    let pairs = pairs(&tasks_with_any_tag(&corpus, &input.tags), input.repetitions);
    if pairs.is_empty() {
        return Err(crate::i18n::tr(
            "aucune tâche de bench n'a l'un de ces tags",
            "no bench task has one of these tags",
        )
        .into());
    }
    let _active = begin()?;
    let now = chrono_now_ms();
    let mut index = 0;
    let mut reports = input.arms.map(|arm| {
        index += 1;
        BenchRunReport {
            provider: input.provider_id.clone(),
            model: input.model_id.clone(),
            harness: arm.harness,
            engine: arm.engine,
            tags: input.tags.clone(),
            // Two reports of the same duel, baseline first.
            started_at_ms: input.resume.unwrap_or(now) + index - 1,
            planned: pairs.len(),
            repetitions: input.repetitions,
            paused_at_percent: None,
            outcomes: Vec::new(),
            stopped: false,
            api_cost_usd: None,
        }
    });
    if input.resume.is_some() {
        let saved = saved_runs(&state);
        for report in &mut reports {
            let same = |run: &&BenchRunReport| {
                run.started_at_ms == report.started_at_ms && run.model == report.model && run.tags == report.tags
                    && (run.planned, run.repetitions) == (report.planned, report.repetitions)
                    && (run.harness, run.engine) == (report.harness, report.engine)
            };
            let run = saved.iter().find(same).ok_or("this duel cannot be continued")?;
            report.outcomes = run.outcomes.clone();
        }
        keep_whole_pairs(&mut reports);
    }
    for pair in reports[0].outcomes.len()..pairs.len() {
        if let Some(limit) = input.stop_at_percent {
            let used = crate::quotas::five_hour_percent(&input.provider_id).await?;
            if used.is_some_and(|used| used >= limit) {
                reports.iter_mut().for_each(|report| report.paused_at_percent = used);
                break;
            }
        }
        for side in playing_order(pair) {
            let task = pairs[pair];
            let ran = run_one(&state, provider.as_ref(), &model, input.arms[side], &corpus, task, None).await;
            if let Some(outcome) = ran {
                reports[side].outcomes.push(outcome.clone());
                let progress = json!({ "side": side, "total": pairs.len(), "outcome": outcome });
                let _ = app.emit("bench-duel-progress", progress);
            }
        }
        let failed = reports.iter().any(|report| report.outcomes.last().is_some_and(|outcome| outcome.error.is_some()));
        if stopped() || failed {
            reports.iter_mut().for_each(|report| report.stopped = true);
            break;
        }
        save_duel(&state, &mut reports)?;
    }
    save_duel(&state, &mut reports)?;
    Ok(reports)
}

#[tauri::command]
pub(super) fn stop_bench_run() -> Result<(), String> {
    match ACTIVE.lock().map_err(error_to_string)?.as_ref() {
        Some(cancel) => {
            cancel.cancel_all();
            Ok(())
        }
        None => Err(crate::i18n::tr("aucun bench en cours", "no bench run is active").into()),
    }
}

#[tauri::command]
pub(super) fn get_bench_runs(
    state: State<'_, DesktopState>,
) -> Result<Vec<BenchRunReport>, String> {
    Ok(saved_runs(&state))
}

/// Verdict for two saved runs of the same tasks: `second` against the baseline `first`.
#[tauri::command]
pub(super) fn compare_bench_runs(first: BenchRunReport, second: BenchRunReport) -> bench::ArmComparison {
    bench::compare_arms(&first.outcomes, &second.outcomes, first.stopped || second.stopped)
}

/// Runs one validation series and refuses partial or failed series: a verdict on missing runs
/// would be meaningless, so the lesson then keeps its status.
async fn validation_series(
    app: &AppHandle,
    state: &DesktopState,
    provider: Option<&Arc<dyn Provider>>,
    model: &ModelRef,
    harness: BenchHarness,
    corpus: &BundledTasks,
    tasks: &[&BenchTask],
    repetitions: u32,
    extra_system: Option<&str>,
    label: &str,
) -> Result<Vec<bool>, String> {
    let arm = BenchArm { harness, engine: CompactionProfile::Standard };
    let outcomes = run_series(
        app, state, provider, model, arm, corpus, tasks, repetitions, extra_system, label,
    )
    .await;
    if let Some(error) = outcomes.iter().find_map(|outcome| outcome.error.as_ref()) {
        return Err(format!(
            "validation failed to run a task ({error}): the lesson keeps its status"
        ));
    }
    if stopped() || outcomes.len() != tasks.len() * repetitions as usize {
        return Err(crate::i18n::tr(
            "validation arrêtée : la leçon garde son statut",
            "validation stopped: the lesson keeps its status",
        )
        .into());
    }
    Ok(outcomes.iter().map(|outcome| outcome.passed).collect())
}

/// Lot D5, hardened: 5 runs without the lesson and 5 with it on each task sharing its tags,
/// plus 2 + 2 runs on up to 3 control tasks outside its tags; then `bench::promotion_verdict`.
#[tauri::command]
pub(super) async fn validate_lesson(
    app: AppHandle,
    state: State<'_, DesktopState>,
    lesson_id: String,
    provider_id: String,
    model_id: String,
    harness: BenchHarness,
) -> Result<Lesson, String> {
    let find = |state: &DesktopState| -> Result<Lesson, String> {
        state
            .store
            .list_lessons(None)
            .map_err(error_to_string)?
            .into_iter()
            .find(|lesson| lesson.id == lesson_id)
            .ok_or_else(|| "lesson not found".to_string())
    };
    let lesson = find(&state)?;
    let provider = match harness {
        BenchHarness::Classic => Some(provider_from_registry(&state, &provider_id)?),
        BenchHarness::Rlm => None,
    };
    let model = ModelRef::new(&provider_id, &model_id);
    let corpus = BundledTasks::load().map_err(error_to_string)?;
    let selected = bench::tasks_for_tags(&corpus.tasks, &lesson.tags);
    if selected.is_empty() {
        return Err(crate::i18n::tr(
            "aucune tâche de bench ne valide cette leçon",
            "no bench task to validate this lesson",
        )
        .into());
    }
    let _active = begin()?;
    let extra = format!(
        "<lesson_under_test>\n{}: {}\n</lesson_under_test>",
        lesson.title, lesson.content
    );
    let controls = bench::control_tasks(&corpus.tasks, &selected, CONTROL_TASKS);
    let provider = provider.as_ref();
    let (target_reps, control_reps) = (VALIDATION_REPETITIONS, CONTROL_REPETITIONS);
    let lesson_block = Some(extra.as_str());
    let without = validation_series(
        &app, &state, provider, &model, harness, &corpus, &selected, target_reps, None, "without",
    )
    .await?;
    let with = validation_series(
        &app, &state, provider, &model, harness, &corpus, &selected, target_reps, lesson_block, "with",
    )
    .await?;
    let control_without = validation_series(
        &app, &state, provider, &model, harness, &corpus, &controls, control_reps, None,
        "control-without",
    )
    .await?;
    let control_with = validation_series(
        &app, &state, provider, &model, harness, &corpus, &controls, control_reps, lesson_block,
        "control-with",
    )
    .await?;
    let expected = selected.len() * VALIDATION_REPETITIONS as usize;
    let verdict = bench::promotion_verdict(&without, &with, &control_without, &control_with);
    let current = find(&state)?;
    if current.title != lesson.title
        || current.content != lesson.content
        || current.tags != lesson.tags
    {
        return Err(crate::i18n::tr(
            "la leçon a changé pendant la validation : relancez le bench pour son texte actuel",
            "lesson changed during validation: rerun the bench for its current text",
        )
        .into());
    }
    state
        .store
        .set_lesson_status(
            &lesson.id,
            verdict.status,
            Some(verdict.score_without),
            Some(verdict.score_with),
            expected as u32,
        )
        .map_err(error_to_string)?;
    find(&state)
}

fn chrono_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// --- Lot E1: lessons ---

#[tauri::command]
pub(super) fn list_lessons(state: State<'_, DesktopState>, status: Option<String>) -> Result<Vec<Lesson>, String> {
    state.store.list_lessons(status.as_deref()).map_err(error_to_string)
}

/// Editing a lesson sends it back to `candidate` and clears its scores.
#[tauri::command]
pub(super) fn update_lesson(state: State<'_, DesktopState>, id: String, title: String, content: String) -> Result<(), String> {
    state.store.update_lesson_text(&id, &title, &content).map_err(error_to_string)
}

#[tauri::command]
pub(super) fn delete_lesson(state: State<'_, DesktopState>, id: String) -> Result<(), String> {
    state.store.delete_lesson(&id).map_err(error_to_string)
}

#[tauri::command]
pub(super) fn clear_lessons(state: State<'_, DesktopState>) -> Result<(), String> {
    state.store.clear_lessons().map_err(error_to_string)
}

#[tauri::command]
pub(super) fn add_lesson(state: State<'_, DesktopState>, title: String, content: String, evidence: String) -> Result<Lesson, String> {
    state
        .store
        .insert_lesson(NewLesson { title, content, evidence, source_kind: "user".into(), ..Default::default() })
        .map_err(error_to_string)
}

/// Base lessons shipped with the app, added as candidates. Returns how many were new.
#[tauri::command]
pub(super) fn import_seed_lessons(state: State<'_, DesktopState>) -> Result<usize, String> {
    state.store.import_seed_lessons().map_err(error_to_string)
}

#[tauri::command]
pub(super) fn import_prime_memory(state: State<'_, DesktopState>, title: String, content: String) -> Result<Lesson, String> {
    state
        .store
        .insert_lesson(NewLesson {
            title,
            content,
            evidence: "imported from RLM memory".into(),
            source_kind: "prime_import".into(),
            ..Default::default()
        })
        .map_err(error_to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old_report() -> serde_json::Value {
        json!({"provider": "anthropic", "model": "m", "harness": "rlm", "tags": ["bug"], "startedAtMs": 1,
            "stopped": false, "outcomes": [{"taskId": "a", "passed": true, "toolRounds": 1, "inputTokens": 1,
            "outputTokens": 1, "durationMs": 1, "error": null}]})
    }

    #[test]
    fn saved_reports_load_with_and_without_the_engine_fields() {
        let old: BenchRunReport = serde_json::from_value(old_report()).unwrap();
        assert_eq!(old.engine, CompactionProfile::Standard);
        assert_eq!(old.outcomes[0].compactions, None);
        let mut document = old_report();
        document["engine"] = json!("earlyDropReasoning");
        document["outcomes"][0]["compactions"] = json!(2);
        let new: BenchRunReport = serde_json::from_value(document).unwrap();
        assert_eq!(new.engine, CompactionProfile::EarlyDropReasoning);
        assert_eq!(new.outcomes[0].compactions, Some(2));
        let input: StartBenchDuelInput = serde_json::from_value(json!({"providerId": "p", "modelId": "m", "tags": ["bug"],
            "repetitions": 1, "arms": [{"harness": "classic"}, {"harness": "rlm"}]})).unwrap();
        assert_eq!(input.arms[1].engine, CompactionProfile::Standard);
        assert_eq!((input.stop_at_percent, input.resume), (None, None));
    }

    #[test]
    fn a_duel_goes_on_after_its_last_whole_pair() {
        let mut document = old_report();
        let outcome = document["outcomes"][0].clone();
        document["outcomes"] = json!([outcome, outcome, outcome]);
        let first: BenchRunReport = serde_json::from_value(document.clone()).unwrap();
        document["outcomes"][1]["error"] = json!("the engine stopped");
        document["outcomes"].as_array_mut().unwrap().pop();
        document["stopped"] = json!(true);
        let mut reports = [first, serde_json::from_value(document).unwrap()];
        keep_whole_pairs(&mut reports);
        assert!(reports.iter().all(|report| report.outcomes.len() == 1 && !report.stopped));
        assert_eq!((playing_order(0), playing_order(1)), ([0, 1], [1, 0]));
    }

    #[test]
    fn comparing_old_reports_says_the_compactions_were_not_measured() {
        let old: BenchRunReport = serde_json::from_value(old_report()).unwrap();
        let comparison = compare_bench_runs(old.clone(), old);
        assert_eq!(comparison.verdict, bench::ArmVerdict::Incomplete);
    }
}

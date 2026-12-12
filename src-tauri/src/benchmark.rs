use crate::*;
use claakecode_core::{ChatMessage, ProviderRequest, StreamEvent};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::{sync::atomic::{AtomicBool, AtomicU64, Ordering}, time::Instant};

const SUITE_VERSION: &str = "benchmark-v2";
const SYSTEM: &str = "Complete the fixed benchmark task. Do not use tools. Follow the requested output format exactly.";
/// (id, category, prompt). Each answer is checked deterministically by `verify_case`.
const CASES: &[(&str, &str, &str)] = &[
    ("probability", "reasoning", "A box has 3 red and 2 blue balls. Two balls are drawn without replacement. What is the probability that both are red? Return only the exact fraction."),
    ("logic", "reasoning", "Alice is older than Bob. Carol is younger than Bob. Dan is older than Alice. Who is the youngest? Return only the name."),
    ("arithmetic", "math", "Compute 37 * 43 - 128. Return only the number."),
    ("sort", "math", "Sort [7, 2, 5, 2, 11, -3] in ascending order. Return only the resulting list."),
    ("fizzbuzz", "code", "Write a Rust function `fn fizz(n: u32) -> String` returning \"Fizz\" for multiples of 3, \"Buzz\" for multiples of 5, \"FizzBuzz\" for multiples of both, otherwise the number. Return only the code."),
    ("bug", "code", "This Python function should return the largest value of a non-empty list:\ndef biggest(xs):\n    best = 0\n    for x in xs:\n        if x > best:\n            best = x\n    return best\nFor which input does it return a wrong result: [3, 1, 2], [-5, -2, -9] or [0, 4]? Return only that list."),
    ("json", "format", "Return only a JSON object, without markdown, with the key \"city\" set to \"Paris\" and the key \"population_millions\" set to the number 2.1."),
    ("three_words", "format", "Write exactly three lowercase words about the sea, separated by single spaces, without punctuation."),
    ("retrieval", "context", "Line 1: the amber crate holds 6305 bolts.\nLine 2: the basalt crate holds 3471 bolts.\nLine 3: the cedar crate holds 7468 bolts.\nLine 4: the delta crate holds 1791 bolts.\nLine 5: the ember crate holds 2186 bolts.\nLine 6: the fjord crate holds 9779 bolts.\nLine 7: the granite crate holds 2542 bolts.\nLine 8: the harbor crate holds 6991 bolts.\nLine 9: the indigo crate holds 1950 bolts.\nLine 10: the juniper crate holds 9313 bolts.\nLine 11: the kelp crate holds 4517 bolts.\nLine 12: the lagoon crate holds 1614 bolts.\nLine 13: the meadow crate holds 2408 bolts.\nLine 14: the nickel crate holds 8104 bolts.\nLine 15: the onyx crate holds 7851 bolts.\nLine 16b: the vault code is 4817.\nLine 16: the prairie crate holds 2144 bolts.\nLine 17: the quartz crate holds 4943 bolts.\nLine 18: the raven crate holds 2486 bolts.\nLine 19: the sierra crate holds 7955 bolts.\nLine 20: the tundra crate holds 1968 bolts.\nLine 21: the umber crate holds 3028 bolts.\nLine 22: the violet crate holds 4657 bolts.\nLine 23: the willow crate holds 2013 bolts.\nLine 24: the xenon crate holds 7499 bolts.\nWhat is the vault code? Return only the number."),
];
const MAX_REPETITIONS: u32 = 10;
const MAX_OUTPUT: u32 = 4096;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all="camelCase")]
pub(super) struct StartBenchmarkInput {
    pub provider_id: String,
    pub model_id: String,
    pub budget_usd: f64,
    pub max_output_tokens: u32,
    pub repetitions: u32,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub(super) struct BenchmarkRun {
    pub run_id: String,
    pub provider: String,
    pub model: String,
    pub suite_version: String,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub status: String,
    pub completed_cases: u32,
    pub total_cases: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub estimated_cost: f64,
    pub median_ttft_ms: Option<f64>,
    pub median_output_tokens_per_second: Option<f64>,
    pub verified_checks: u32,
    pub error: Option<String>,
    /// Sum of provider-reported USD amounts and how many cases reported one (OpenRouter).
    #[serde(default)]
    pub billed_cost_usd: f64,
    #[serde(default)]
    pub billed_cases: u32,
    #[serde(default)]
    pub cases: Vec<BenchmarkCaseResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
pub(super) struct BenchmarkCaseResult {
    pub case_id: String,
    pub category: String,
    pub repetition: u32,
    pub passed: bool,
    pub output_tokens: u64,
    pub latency_ms: u64,
    pub ttft_ms: Option<u64>,
}

#[derive(Clone)]
struct RunControl(Arc<AtomicBool>);

#[tauri::command]
pub(super) async fn start_active_benchmark(app: AppHandle, state: State<'_, DesktopState>, input: StartBenchmarkInput) -> Result<String, String> {
    if !input.confirmed { return Err("explicit confirmation is required".into()); }
    if !input.budget_usd.is_finite() || input.budget_usd <= 0.0 { return Err("a positive finite USD budget is required".into()); }
    if input.repetitions == 0 || input.repetitions > MAX_REPETITIONS { return Err("repetitions must be between 1 and 10".into()); }
    if input.max_output_tokens == 0 || input.max_output_tokens > MAX_OUTPUT { return Err("maxOutputTokens must be between 1 and 4096".into()); }
    let provider = provider_from_registry(&state, &input.provider_id)?;
    let model = ModelRef::new(&input.provider_id, &input.model_id);
    let prices = state.store.model_prices().map_err(error_to_string)?;
    // Benchmark prompts stay far below any long-context threshold: base rates apply.
    let price = claakecode_app::model_turns::effective_pricing(&prices, &input.provider_id, &input.model_id)
        .ok_or("benchmark blocked: no list price known for this model, set one in the prices")?.0.rates;
    if ![price.input, price.output, price.cache_read, price.cache_write].iter().all(|v| v.is_finite() && *v >= 0.0) { return Err("model prices are invalid".into()); }
    let worst_case = (CASES.len() * input.repetitions as usize) as f64 * (input.max_output_tokens as f64 * price.output / 1_000_000.0 + 1000.0 * price.input / 1_000_000.0);
    if worst_case > input.budget_usd { return Err(format!("budget too small: conservative reservation is ${worst_case:.6}")); }
    let id = format!("{}-{}", now_ms(), NEXT_RUN_ID.fetch_add(1, Ordering::Relaxed));
    let started = now_ms();
    let mut run = BenchmarkRun { run_id:id.clone(), provider:input.provider_id.clone(), model:input.model_id.clone(), suite_version:SUITE_VERSION.into(), started_at_ms:started, finished_at_ms:None, status:"running".into(), completed_cases:0, total_cases:(CASES.len() as u32)*input.repetitions, input_tokens:0, output_tokens:0, estimated_cost:0.0, median_ttft_ms:None, median_output_tokens_per_second:None, verified_checks:0, error:None, billed_cost_usd:0.0, billed_cases:0, cases:Vec::new() };
    persist_run(&state.store, &run)?;
    let cancel = RunControl(Arc::new(AtomicBool::new(false)));
    RUNS.get_or_init(||StdMutex::new(HashMap::new())).lock().map_err(|_| "benchmark runtime unavailable")?.insert(id.clone(), cancel.clone());
    let store=state.store.clone(); let app2=app.clone(); let run_id=id.clone();
    tauri::async_runtime::spawn(async move {
        let mut ttfts=Vec::new(); let mut speeds=Vec::new();
        'cases: for rep in 0..input.repetitions {
            for (case_id,category,prompt) in CASES {
                if cancel.0.load(Ordering::Relaxed) { run.status="stopped".into(); break 'cases; }
                // Conservative per-request reservation is checked immediately before each provider request.
                let reserve=input.max_output_tokens as f64*price.output/1_000_000.0+1000.0*price.input/1_000_000.0;
                if run.estimated_cost+reserve > input.budget_usd { run.status="budget_exhausted".into(); break 'cases; }
                let request=ProviderRequest::new(model.clone(), vec![ChatMessage::user_text((*prompt).to_string())]).with_system(SYSTEM); let mut request=request; request.max_output_tokens=Some(input.max_output_tokens);
                let estimate=match provider.estimate_tokens(request.clone()).await { Ok(v)=>v, Err(e)=>{run.status="error".into();run.error=Some(e.to_string());break 'cases;} };
                if estimate.input_tokens > 1000 { run.status="budget_exhausted".into(); break 'cases; }
                let start=Instant::now(); let mut first=None; let mut out=String::new(); let mut tokens=0u64;
                let mut stream=match provider.stream(request).await {Ok(s)=>s,Err(e)=>{run.status="error".into();run.error=Some(e.to_string());break 'cases;}};
                loop { tokio::select! { _=async { while !cancel.0.load(Ordering::Relaxed) { tokio::time::sleep(std::time::Duration::from_millis(20)).await; } } => { drop(stream); run.status="stopped".into(); break 'cases; }, event=stream.next()=> match event { Some(Ok(StreamEvent::TextDelta{delta,..}))=>{first.get_or_insert(start.elapsed().as_millis() as u64); tokens+=delta.split_whitespace().count() as u64; out.push_str(&delta);}, Some(Ok(StreamEvent::MessageStop{usage,..}))=>{tokens=u64::from(usage.output_tokens); run.input_tokens+=u64::from(usage.input_tokens); run.output_tokens+=tokens; if let Some(cost)=usage.cost_usd {run.billed_cost_usd+=cost; run.billed_cases+=1;}}, Some(Ok(_))=>{}, Some(Err(e))=>{run.status="partial_error".into();run.error=Some(e.to_string());break 'cases;}, None=>break } } }
                let elapsed=start.elapsed().as_secs_f64(); if let Some(t)=first {ttfts.push(t as f64)} if elapsed>0.0 {speeds.push(tokens as f64/elapsed)}
                run.estimated_cost+=(estimate.input_tokens as f64*price.input+tokens as f64*price.output as f64)/1_000_000.0;
                let passed=verify_case(case_id,&out); run.verified_checks+=passed as u32; run.completed_cases+=1;
                run.cases.push(BenchmarkCaseResult{case_id:(*case_id).into(),category:(*category).into(),repetition:rep+1,passed,output_tokens:tokens,latency_ms:(elapsed*1000.0) as u64,ttft_ms:first});
                let _=app2.emit("active-benchmark-progress",json!({"runId":run_id,"caseId":case_id,"repetition":rep+1,"completed":run.completed_cases,"total":run.total_cases,"status":run.status,"estimatedCostUsd":run.estimated_cost}));
                if run.status=="running" {let _=persist_run(&store,&run);}
            }
        }
        if run.status=="running" {run.status="completed".into();}
        run.median_ttft_ms=median(&mut ttfts); run.median_output_tokens_per_second=median(&mut speeds); run.finished_at_ms=Some(now_ms()); let _=persist_run(&store,&run);
        if let Ok(mut active)=RUNS.get_or_init(||StdMutex::new(HashMap::new())).lock(){active.remove(&run_id);}
    });
    Ok(id)
}

fn verify_case(id: &str, output: &str) -> bool {
    let answer = output.trim();
    let compact: String = answer.chars().filter(|c| !c.is_whitespace()).collect();
    let words: Vec<&str> = answer.split_whitespace().collect();
    match id {
        "probability" => compact.contains("3/10"),
        "logic" => answer.trim_end_matches('.').eq_ignore_ascii_case("carol"),
        "arithmetic" => compact.trim_end_matches('.') == "1463",
        "sort" => compact.contains("[-3,2,2,5,7,11]"),
        "fizzbuzz" => compact.contains("fnfizz(n:u32)->String") && answer.contains("\"FizzBuzz\"")
            && (compact.contains("%15") || (compact.contains("%3") && compact.contains("%5"))),
        "bug" => compact.contains("[-5,-2,-9]") && !compact.contains("[3,1,2]") && !compact.contains("[0,4]"),
        "json" => serde_json::from_str::<serde_json::Value>(answer).is_ok_and(|v| {
            v.as_object().is_some_and(|o| o.len() == 2) && v["city"] == "Paris" && v["population_millions"].as_f64() == Some(2.1)
        }),
        "three_words" => words.len() == 3 && words.iter().all(|w| w.chars().all(|c| c.is_ascii_lowercase())),
        "retrieval" => compact.trim_end_matches('.') == "4817",
        _ => false,
    }
}
fn median(values: &mut [f64]) -> Option<f64> { if values.is_empty() { return None; } values.sort_by(f64::total_cmp); let mid=values.len()/2; Some(if values.len()%2==0 {(values[mid-1]+values[mid])/2.0} else {values[mid]}) }
static NEXT_RUN_ID: AtomicU64 = AtomicU64::new(1);
fn now_ms()->i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }
fn persist_run(store:&AppStore, run:&BenchmarkRun)->Result<(),String>{ let mut all:Vec<BenchmarkRun>=store.load_json_setting("active_benchmark_runs").map_err(error_to_string)?.unwrap_or_default(); if let Some(r)=all.iter_mut().find(|r|r.run_id==run.run_id){*r=run.clone()}else{all.insert(0,run.clone())}; all.truncate(100); store.save_json_setting("active_benchmark_runs",&all).map_err(error_to_string) }
static RUNS: std::sync::OnceLock<StdMutex<HashMap<String,RunControl>>>=std::sync::OnceLock::new();
fn runs()-> &'static StdMutex<HashMap<String,RunControl>> {RUNS.get_or_init(||StdMutex::new(HashMap::new()))}
#[tauri::command]
pub(super) fn stop_active_benchmark(run_id:String)->Result<(),String>{let active=runs().lock().map_err(error_to_string)?;let c=active.get(&run_id).ok_or("benchmark is not active")?;c.0.store(true,Ordering::Relaxed);Ok(())}
#[tauri::command]
pub(super) fn get_active_benchmark_runs(state:State<'_,DesktopState>)->Result<Vec<BenchmarkRun>,String>{state.store.load_json_setting("active_benchmark_runs").map_err(error_to_string).map(|v|v.unwrap_or_default())}

#[cfg(test)]
mod tests {
    use super::verify_case;

    #[test]
    fn verifier_accepts_correct_answers_and_rejects_wrong_ones() {
        let good = [
            ("probability", "3/10"), ("logic", "Carol."), ("arithmetic", "1463"), ("sort", "[-3, 2, 2, 5, 7, 11]"),
            ("fizzbuzz", "```rust\nfn fizz(n: u32) -> String { if n % 15 == 0 { \"FizzBuzz\".into() } else if n % 3 == 0 { \"Fizz\".into() } else if n % 5 == 0 { \"Buzz\".into() } else { n.to_string() } }\n```"),
            ("bug", "[-5, -2, -9]"), ("json", "{\"city\": \"Paris\", \"population_millions\": 2.1}"),
            ("three_words", "calm blue waves"), ("retrieval", "4817"),
        ];
        for (id, answer) in good { assert!(verify_case(id, answer), "{id}"); }
        let bad = [("probability", "1/5"), ("arithmetic", "1591"), ("bug", "[3, 1, 2] or [-5, -2, -9]"),
            ("json", "```json\n{\"city\": \"Paris\"}\n```"), ("three_words", "Calm blue waves."), ("logic", "Dan")];
        for (id, answer) in bad { assert!(!verify_case(id, answer), "{id}"); }
        assert_eq!(super::CASES.len(), 9);
    }
}

import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { api, type BenchmarkRun } from "../lib/ipc";
import { language, useT } from "../lib/i18n";

const fmt = (n: number) => n.toLocaleString(language() === "fr" ? "fr-FR" : "en-US", { maximumFractionDigits: 4 });
/** Number of cases in benchmark-v2 (src-tauri/src/benchmark.rs). */
export const BENCHMARK_CASES = 9;
type Progress = { runId: string; completed: number; total: number; status: string; estimatedCostUsd: number };

export function ActiveBenchmarkSection() {
  const t = useT().sections.activeBenchmark;
  const [runs, setRuns] = useState<BenchmarkRun[]>([]);
  const [providerId, setProviderId] = useState("");
  const [modelId, setModelId] = useState("");
  const [budget, setBudget] = useState("1");
  const [repetitions, setRepetitions] = useState("1");
  const [maxTokens, setMaxTokens] = useState("512");
  const [progress, setProgress] = useState<Progress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const reload = () => api.getActiveBenchmarkRuns().then(setRuns).catch((e) => setError(String(e)));
  useEffect(() => { void reload(); let stop: UnlistenFn | undefined; void listen<Progress>("active-benchmark-progress", (event) => { setProgress(event.payload); void reload(); }).then((unlisten) => { stop = unlisten; }); return () => stop?.(); }, []);
  const selected = providerId && modelId;
  const launch = async () => {
    if (!selected || !confirm) return;
    setBusy(true); setError(null);
    try {
      const runId = await api.startActiveBenchmark({ providerId, modelId, budgetUsd: Number(budget), maxOutputTokens: Number(maxTokens), repetitions: Number(repetitions), confirmed: true });
      setProgress({ runId, completed: 0, total: BENCHMARK_CASES * Number(repetitions), status: "running", estimatedCostUsd: 0 });
      setConfirm(false); await reload();
    } catch (e) { setError(String(e)); } finally { setBusy(false); }
  };
  return <section className="active-benchmark" aria-labelledby="active-benchmark-title">
    <h2 id="active-benchmark-title">{t.title}</h2>
    <p className="python-runtime__muted">{t.intro}</p>
    <div className="active-benchmark__form">
      <label>{t.providerId}<input value={providerId} onChange={(e) => setProviderId(e.target.value)} placeholder={t.providerIdPlaceholder} /></label>
      <label>{t.modelId}<input value={modelId} onChange={(e) => setModelId(e.target.value)} placeholder={t.modelIdPlaceholder} /></label>
      <label>{t.budget}<input type="number" min="0.000001" step="0.01" value={budget} onChange={(e) => setBudget(e.target.value)} /></label>
      <label>{t.repetitions}<input type="number" min="1" max="10" value={repetitions} onChange={(e) => setRepetitions(e.target.value)} /></label>
      <label>{t.maxTokens}<input type="number" min="1" max="4096" value={maxTokens} onChange={(e) => setMaxTokens(e.target.value)} /></label>
    </div>
    <p>{t.estimate(fmt(Number(budget) || 0))}</p>
    {error && <p role="alert" className="python-runtime__error">{error}</p>}
    {confirm ? <div><p role="alert">{t.confirmText(Number(repetitions) * BENCHMARK_CASES, `${providerId}/${modelId}`, fmt(Number(budget) || 0))}</p><button type="button" disabled={busy || !selected} onClick={() => void launch()}>{t.confirmLaunch}</button><button type="button" onClick={() => setConfirm(false)}>{t.cancel}</button></div> : <button type="button" disabled={busy || !selected || Number(budget) <= 0} onClick={() => setConfirm(true)}>{t.prepare}</button>}
    {progress && <div role="status"><p>{t.progress(progress.completed, progress.total, progress.status, fmt(progress.estimatedCostUsd))}</p>{progress.status === "running" && <button type="button" onClick={() => void api.stopActiveBenchmark(progress.runId).catch((e) => setError(String(e)))}>{t.stop}</button>}</div>}
    <h3>{t.history}</h3>
    {!runs.length ? <p className="python-runtime__muted">{t.empty}</p> : <div className="model-stats__table-wrap"><table className="model-stats__table"><thead><tr><th>{t.colModelSuite}</th><th>{t.colStatus}</th><th>{t.colCases}</th><th>{t.colTokens}</th><th>{t.colCost}</th><th>{t.colTtft}</th><th>{t.colSpeed}</th><th>{t.colChecks}</th></tr></thead><tbody>{runs.map((r) => <tr key={r.runId}><th>{r.provider}/{r.model}<small>{r.suiteVersion}</small></th><td>{r.status}</td><td>{r.completedCases}/{r.totalCases}</td><td>{fmt(r.inputTokens + r.outputTokens)}</td><td>{fmt(r.estimatedCost)}</td><td>{r.medianTtftMs == null ? "—" : `${fmt(r.medianTtftMs)} ms`}</td><td>{r.medianOutputTokensPerSecond == null ? "—" : fmt(r.medianOutputTokensPerSecond)}</td><td>{r.verifiedChecks}</td></tr>)}</tbody></table></div>}
    <p className="python-runtime__muted">{t.note}</p>
  </section>;
}

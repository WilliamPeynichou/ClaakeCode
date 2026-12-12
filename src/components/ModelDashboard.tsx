import { useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type BenchmarkRun, type MeasuredModelStats } from "../lib/ipc";
import { language, useT } from "../lib/i18n";
import "../styles/model-dashboard.css";

const COLORS = ["var(--accent)", "#5b8def", "#f2a541", "#e5534b", "#a371f7", "#39c5cf", "#d97fb4", "#8b949e"];
const TOP = 8;

const locale = () => (language() === "fr" ? "fr-FR" : "en-US");
const compact = (n: number) => new Intl.NumberFormat(locale(), { notation: "compact", maximumFractionDigits: 1 }).format(n);
const usd = (n: number) => new Intl.NumberFormat(locale(), { style: "currency", currency: "USD", maximumFractionDigits: n < 1 ? 4 : 2 }).format(n);
const pct = (n: number, d: number) => (d > 0 ? `${new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 }).format((n * 100) / d)} %` : "—");

type ModelRow = {
  key: string; provider: string; model: string; turns: number; errors: number;
  input: number; cache: number; output: number; reasoning: number; prompt: number;
  billedUsd: number; billedTurns: number; apiCost: number; pricedTurns: number;
  durationMs: number | null; tokensPerSecond: number | null;
};

/** Merges harness/sub-agent rows of the same model. Medians are turn-weighted, which is an approximation. */
function byModel(rows: MeasuredModelStats[]): ModelRow[] {
  const map = new Map<string, ModelRow & { durW: number; speedW: number }>();
  for (const r of rows) {
    const key = `${r.provider}/${r.model}`;
    const m = map.get(key) ?? { key, provider: r.provider, model: r.model, turns: 0, errors: 0, input: 0, cache: 0, output: 0, reasoning: 0, prompt: 0, billedUsd: 0, billedTurns: 0, apiCost: 0, pricedTurns: 0, durationMs: null, tokensPerSecond: null, durW: 0, speedW: 0 };
    m.turns += r.turns; m.errors += r.errors;
    m.prompt += r.promptTokens;
    m.cache += r.cacheReadTokens + r.cacheCreationTokens;
    m.input += Math.max(0, r.promptTokens - r.cacheReadTokens - r.cacheCreationTokens);
    m.output += r.outputTokens; m.reasoning += r.reasoningTokens;
    m.billedUsd += r.billedUsd ?? 0; m.billedTurns += r.billedTurns ?? 0;
    m.apiCost += r.apiCostUsd ?? 0; m.pricedTurns += r.pricedTurns ?? 0;
    if (r.medianDurationMs != null) { m.durationMs = ((m.durationMs ?? 0) * m.durW + r.medianDurationMs * r.turns) / (m.durW + r.turns); m.durW += r.turns; }
    if (r.medianTokensPerSecond != null && r.speedSamples) { m.tokensPerSecond = ((m.tokensPerSecond ?? 0) * m.speedW + r.medianTokensPerSecond * r.speedSamples) / (m.speedW + r.speedSamples); m.speedW += r.speedSamples; }
    map.set(key, m);
  }
  return [...map.values()].sort((a, b) => b.input + b.cache + b.output - (a.input + a.cache + a.output));
}

function Kpi({ label, value, sub }: { label: string; value: string; sub: string }) {
  return <div className="md-kpi"><span className="md-kpi__label">{label}</span><strong className="md-kpi__value">{value}</strong><span className="md-kpi__sub">{sub}</span></div>;
}

function Donut({ rows, unit }: { rows: ModelRow[]; unit: string }) {
  const total = rows.reduce((s, r) => s + r.turns, 0);
  let angle = 0;
  const radius = 42, circumference = 2 * Math.PI * radius;
  return <svg viewBox="0 0 120 120" className="md-donut" aria-hidden>
    <circle cx="60" cy="60" r={radius} className="md-donut__track" />
    {rows.map((r, i) => {
      const length = total ? (r.turns / total) * circumference : 0;
      const el = <circle key={r.key} cx="60" cy="60" r={radius} stroke={COLORS[i % COLORS.length]} strokeDasharray={`${length} ${circumference - length}`} strokeDashoffset={-angle} />;
      angle += length;
      return el;
    })}
    <text x="60" y="58" className="md-donut__total">{compact(total)}</text>
    <text x="60" y="74" className="md-donut__unit">{unit}</text>
  </svg>;
}

function Scatter({ rows, t }: { rows: ModelRow[]; t: ReturnType<typeof useT>["sections"]["modelDashboard"] }) {
  const points = rows.filter((r) => r.durationMs != null && r.tokensPerSecond != null);
  if (!points.length) return <p className="python-runtime__muted">{t.empty}</p>;
  const W = 420, H = 220, pad = 34;
  const maxX = Math.max(...points.map((p) => p.durationMs! / 1000)) * 1.15 || 1;
  const maxY = Math.max(...points.map((p) => p.tokensPerSecond!)) * 1.15 || 1;
  const maxTurns = Math.max(...points.map((p) => p.turns));
  const x = (v: number) => pad + (v / maxX) * (W - pad - 10);
  const y = (v: number) => H - pad - (v / maxY) * (H - pad - 10);
  return <svg viewBox={`0 0 ${W} ${H}`} className="md-scatter" role="img" aria-label={t.speedTitle}>
    {[0.25, 0.5, 0.75, 1].map((f) => <line key={f} x1={pad} x2={W - 10} y1={y(maxY * f)} y2={y(maxY * f)} className="md-grid" />)}
    <line x1={pad} x2={W - 10} y1={H - pad} y2={H - pad} className="md-axis" />
    <line x1={pad} x2={pad} y1={10} y2={H - pad} className="md-axis" />
    <text x={W - 10} y={H - 10} textAnchor="end" className="md-axis-label">{t.speedAxisX} → {compact(maxX)}</text>
    <text x={pad + 4} y={18} className="md-axis-label">{t.speedAxisY} ↑ {compact(maxY)}</text>
    {points.map((p) => {
      const i = rows.indexOf(p);
      return <g key={p.key}>
        <circle cx={x(p.durationMs! / 1000)} cy={y(p.tokensPerSecond!)} r={5 + 13 * Math.sqrt(p.turns / maxTurns)} fill={COLORS[i % COLORS.length]} className="md-dot">
          <title>{`${p.model} · ${compact(p.durationMs! / 1000)} s · ${compact(p.tokensPerSecond!)} tok/s · n=${p.turns}`}</title>
        </circle>
      </g>;
    })}
  </svg>;
}

type Leader = { key: string; run: BenchmarkRun; score: number; cost: number; real: boolean; categories: Record<string, [number, number]> };

function leaders(runs: BenchmarkRun[]): Leader[] {
  const latest = new Map<string, BenchmarkRun>();
  for (const run of runs) {
    if (run.suiteVersion !== "benchmark-v2" || run.status === "running" || !run.completedCases) continue;
    const key = `${run.provider}/${run.model}`;
    const seen = latest.get(key);
    if (!seen || run.startedAtMs > seen.startedAtMs) latest.set(key, run);
  }
  return [...latest.entries()].map(([key, run]) => {
    const categories: Record<string, [number, number]> = {};
    for (const c of run.cases ?? []) {
      const cell = categories[c.category] ?? [0, 0];
      categories[c.category] = [cell[0] + Number(c.passed), cell[1] + 1];
    }
    const real = !!run.billedCases && run.billedCases === run.completedCases;
    return { key, run, score: run.verifiedChecks / run.completedCases, cost: real ? run.billedCostUsd ?? 0 : run.estimatedCost, real, categories };
  }).sort((a, b) => b.score - a.score || a.cost - b.cost);
}

const CATEGORIES = ["reasoning", "math", "code", "format", "context"];

export function ModelDashboard({ measured }: { measured: MeasuredModelStats[] }) {
  const t = useT().sections.modelDashboard;
  const [runs, setRuns] = useState<BenchmarkRun[]>([]);
  useEffect(() => {
    const load = () => void api.getActiveBenchmarkRuns().then(setRuns).catch(() => setRuns([]));
    load();
    const off = listen("active-benchmark-progress", load);
    return () => void off.then((stop) => stop());
  }, []);

  const rows = useMemo(() => byModel(measured), [measured]);
  const top = rows.slice(0, TOP);
  const board = useMemo(() => leaders(runs), [runs]);
  const sum = (f: (r: ModelRow) => number) => rows.reduce((s, r) => s + f(r), 0);
  const turns = sum((r) => r.turns);
  const billedTurns = sum((r) => r.billedTurns);
  const maxTokens = Math.max(1, ...top.map((r) => r.input + r.cache + r.output));
  // Per model: what the provider billed when it says so, else the cost at API price.
  const modelCost = (r: ModelRow) => (r.billedTurns ? r.billedUsd : r.apiCost);
  const maxCost = Math.max(0, ...top.map(modelCost));

  return <section className="md" aria-labelledby="md-title">
    <h2 id="md-title" className="md__title">{t.title}</h2>
    <div className="md-kpis">
      <Kpi label={t.kpiTokens} value={compact(sum((r) => r.input + r.cache + r.output))} sub={t.kpiTokensSub(compact(sum((r) => r.prompt)), compact(sum((r) => r.output)))} />
      <Kpi label={t.kpiTurns} value={compact(turns)} sub={t.kpiTurnsSub(rows.length)} />
      <Kpi label={t.kpiBilled} value={usd(sum((r) => r.billedUsd))} sub={t.kpiBilledSub(compact(billedTurns), compact(turns))} />
      <Kpi label={t.kpiEstimated} value={usd(sum((r) => r.apiCost))} sub={t.kpiEstimatedSub(compact(sum((r) => r.pricedTurns)), compact(turns))} />
      <Kpi label={t.kpiCache} value={pct(sum((r) => r.cache), sum((r) => r.prompt))} sub={t.kpiCacheSub} />
      <Kpi label={t.kpiErrors} value={pct(sum((r) => r.errors), turns)} sub={t.kpiErrorsSub} />
    </div>

    {!rows.length ? <p className="python-runtime__muted">{t.empty}</p> : <div className="md-grid-2">
      <div className="md-card md-card--wide">
        <h3>{t.tokensTitle}</h3>
        <div className="md-legend"><i data-k="input" />{t.legendInput}<i data-k="cache" />{t.legendCache}<i data-k="output" />{t.legendOutput}</div>
        {top.map((r) => {
          const total = r.input + r.cache + r.output;
          return <div key={r.key} className="md-bar" title={`${r.key} · ${t.legendReasoning} ${compact(r.reasoning)}`}>
            <span className="md-bar__label">{r.model}<small>{r.provider}</small></span>
            <span className="md-bar__track" style={{ width: `${(total / maxTokens) * 100}%` }}>
              <span data-k="input" style={{ flexGrow: r.input }} /><span data-k="cache" style={{ flexGrow: r.cache }} /><span data-k="output" style={{ flexGrow: r.output }} />
            </span>
            <span className="md-bar__value">{compact(total)}</span>
          </div>;
        })}
      </div>

      <div className="md-card">
        <h3>{t.costTitle}</h3>
        <div className="md-legend"><i data-k="billed" />{t.legendBilled}<i data-k="estimated" />{t.legendEstimated}</div>
        {maxCost <= 0 ? <p className="python-runtime__muted">{t.noCost}</p> : top.map((r) => {
          const cost = modelCost(r);
          return <div key={r.key} className="md-bar" title={r.billedTurns ? t.kpiBilledSub(compact(r.billedTurns), compact(r.turns)) : t.kpiEstimatedSub(compact(r.pricedTurns), compact(r.turns))}>
            <span className="md-bar__label">{r.model}</span>
            <span className="md-bar__track" style={{ width: `${(cost / maxCost) * 100}%` }}>
              <span data-k={r.billedTurns ? "billed" : "estimated"} style={{ flexGrow: 1 }} />
            </span>
            <span className="md-bar__value">{cost > 0 ? usd(cost) : "—"}</span>
          </div>;
        })}
      </div>

      <div className="md-card md-share">
        <h3>{t.shareTitle}</h3>
        <div className="md-share__body">
          <Donut rows={top} unit={t.turnsUnit} />
          <ul>{top.map((r, i) => <li key={r.key}><i style={{ background: COLORS[i % COLORS.length] }} />{r.model}<b>{pct(r.turns, turns)}</b></li>)}</ul>
        </div>
      </div>

      <div className="md-card md-card--wide">
        <h3>{t.speedTitle}</h3>
        <p className="python-runtime__muted">{t.speedHint}</p>
        <Scatter rows={top} t={t} />
      </div>
    </div>}

    <div className="md-card md-card--wide">
      <h3>{t.leaderboardTitle}</h3>
      <p className="python-runtime__muted">{t.leaderboardHint}</p>
      {!board.length ? <p className="python-runtime__muted">{t.noBenchmark}</p> : <div className="model-stats__table-wrap"><table className="model-stats__table md-board">
        <thead><tr><th>{t.colModel}</th><th>{t.colScore}</th>{CATEGORIES.map((c) => <th key={c}>{c}</th>)}<th>{t.colCostPerSuccess}</th><th>{t.colTtft}</th><th>{t.colSpeed}</th></tr></thead>
        <tbody>{board.map((b, i) => <tr key={b.key}>
          <th><span className="md-rank">{i + 1}</span>{b.run.model}<small className="model-stats__sub">{b.run.provider} · n={b.run.completedCases}</small></th>
          <td><span className="md-score" style={{ ["--score" as string]: b.score }}>{pct(b.score, 1)}</span></td>
          {CATEGORIES.map((c) => { const cell = b.categories[c]; return <td key={c} className="md-heat" style={{ ["--score" as string]: cell ? cell[0] / cell[1] : 0 }}>{cell ? `${cell[0]}/${cell[1]}` : "—"}</td>; })}
          <td title={b.real ? t.real : t.estimated}>{b.run.verifiedChecks ? usd(b.cost / b.run.verifiedChecks) : "—"}<small> {b.real ? t.real : t.estimated}</small></td>
          <td>{b.run.medianTtftMs == null ? "—" : `${compact(b.run.medianTtftMs)} ms`}</td>
          <td>{b.run.medianOutputTokensPerSecond == null ? "—" : compact(b.run.medianOutputTokensPerSecond)}</td>
        </tr>)}</tbody>
      </table></div>}
    </div>
  </section>;
}

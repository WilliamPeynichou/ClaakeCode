import { useEffect, useMemo, useState } from "react";
import { api, type ModelStatsFilter, type ModelUsageBucket } from "../lib/ipc";
import { language, messages, useT } from "../lib/i18n";
import { modelStatsCalendarRange } from "../lib/modelStatsPeriod";

type Props = { period: "month" | "year"; value: string; harness: ModelStatsFilter["harness"] };
const locale = () => (language() === "fr" ? "fr-FR" : "en-US");
const cost = (n: number | null) => n == null ? messages().sections.usage.unknown : `${n.toLocaleString(locale(), { maximumFractionDigits: 4 })}`;

function makeBuckets(period: Props["period"], value: string) {
  const whole = modelStatsCalendarRange(period, value);
  if (!whole) return [];
  const result: { startAtMs: number; endAtMs: number }[] = [];
  let cursor = new Date(whole.startAtMs);
  while (cursor.getTime() < whole.endAtMs && result.length < 366) {
    const startAtMs = cursor.getTime();
    const next = new Date(cursor);
    if (period === "month") next.setDate(next.getDate() + 1);
    else next.setMonth(next.getMonth() + 1);
    const endAtMs = Math.min(next.getTime(), whole.endAtMs);
    result.push({ startAtMs, endAtMs });
    cursor = next;
  }
  return result;
}

export function UsageTimeline({ period, value, harness }: Props) {
  const t = useT().sections.usage;
  const number = new Intl.NumberFormat(locale());
  const buckets = useMemo(() => makeBuckets(period, value), [period, value]);
  const [data, setData] = useState<ModelUsageBucket[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    let active = true;
    setData(null); setError(null);
    if (!buckets.length) return;
    setLoading(true);
    api.getModelUsageSeries({ buckets, harness })
      .then((rows) => { if (active) setData(rows); })
      .catch((e) => { if (active) setError(String(e)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [buckets, harness]);
  const totals = useMemo(() => data ? data.reduce((a, b) => ({
    turns: a.turns + b.turns, inputTokens: a.inputTokens + b.inputTokens,
    outputTokens: a.outputTokens + b.outputTokens, promptTokens: a.promptTokens + b.promptTokens,
    unknownUsageTurns: a.unknownUsageTurns + b.unknownUsageTurns,
    billedUsd: a.billedUsd + (b.billedUsd ?? 0), billedTurns: a.billedTurns + (b.billedTurns ?? 0),
    cost: a.cost == null || b.estimatedCost == null ? null : a.cost + b.estimatedCost,
  }), { turns: 0, inputTokens: 0, outputTokens: 0, promptTokens: 0, unknownUsageTurns: 0, billedUsd: 0, billedTurns: 0, cost: 0 as number | null }) : null, [data]);
  const max = Math.max(1, ...(data ?? []).map((b) => b.outputTokens));
  const bucketLabel = (b: ModelUsageBucket) => new Date(b.startAtMs).toLocaleDateString(locale(), period === "year" ? { month: "short" } : { day: "numeric" });
  return <section className="usage-timeline" aria-labelledby="usage-timeline-title">
    <h2 id="usage-timeline-title">{t.title(period)}</h2>
    <p className="python-runtime__muted">{t.timezone(Intl.DateTimeFormat().resolvedOptions().timeZone)}</p>
    {loading && <p role="status" className="python-runtime__muted">{t.loading}</p>}
    {error && <p role="alert" className="python-runtime__error">{error}</p>}
    {data && totals && <>
      <div className="usage-timeline__totals" aria-label={t.totalsLabel}>
        <span><strong>{number.format(totals.turns)}</strong> {t.turns}</span>
        <span><strong>{number.format(totals.inputTokens)}</strong> {t.inputTokens}</span>
        <span><strong>{number.format(totals.outputTokens)}</strong> {t.outputTokens}</span>
        <span><strong>{totals.cost == null ? "—" : cost(totals.cost)}</strong> {t.estimatedCost}</span>
        {totals.billedTurns > 0 && <span><strong>{cost(totals.billedUsd)} USD</strong> {t.billedCost(number.format(totals.billedTurns))}</span>}
      </div>
      {!data.some((b) => b.turns > 0) ? <p className="python-runtime__muted">{t.none}</p> : <div className="usage-timeline__chart" role="list" aria-label={t.chartLabel}>
        {data.map((b) => <div key={b.startAtMs} className="usage-timeline__item" role="listitem" title={t.itemTitle(bucketLabel(b), number.format(b.turns), number.format(b.inputTokens), number.format(b.outputTokens), cost(b.estimatedCost), b.unknownUsageTurns)}>
          <span className="usage-timeline__bar"><span style={{ height: `${Math.max(2, b.outputTokens / max * 100)}%` }} /></span>
          <small>{bucketLabel(b)}</small>
        </div>)}
      </div>}
      {totals.unknownUsageTurns > 0 && <p className="python-runtime__muted">{t.unknownTokens(number.format(totals.unknownUsageTurns))}</p>}
      <p className="python-runtime__muted">{t.footnote}</p>
    </>}
  </section>;
}

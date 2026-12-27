import { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { api } from "../../lib/ipc";
import { useLanguage, useT } from "../../lib/i18n";
import { modelIdFromRef } from "../../lib/models";
import {
  connect, leadsTo, removeBox, replaceBox, wordsOf,
  type RelayBox, type RelayCase, type RelayFlow, type RelayPlan, type RelaySmall, type RelaySort, type RelayTest,
} from "../../lib/relay";
import { Field } from "./fields";

const EARLIER = [0, 2, 4, 8];
const PATIENCE = [10, 30, 60, 120, 300];

type Common = { flow: RelayFlow; onChange: (flow: RelayFlow) => void };

/** The settings of a box. The wires are also chosen here, without the mouse. */
export function RelayInspector({ box, flow, models, workspacePath, canTry, onTry, onChange }: Common & {
  box: RelayBox; models: RelayPlan["models"]; workspacePath: string; canTry: boolean; onTry: () => void;
}) {
  const t = useT().sections.relay;
  const own = box.kind === "sort" || box.kind === "model";
  return (
    <>
      {own ? (
        <div className="relay-panel__line">
          <Field label={t.panel.name} value={box.name} onChange={(name) => name && onChange(replaceBox(flow, { ...box, name }))} />
          <button type="button" className="local-ai__trash" aria-label={t.panel.remove} title={t.panel.remove} onClick={() => onChange(removeBox(flow, box.id))}>
            <Icon icon="solar:trash-bin-minimalistic-linear" />
          </button>
        </div>
      ) : <h2>{box.name}</h2>}
      <p>{t.boxes[box.kind].help}</p>
      {box.kind === "sort" && <Cases box={box} flow={flow} onChange={onChange} />}
      {box.kind === "model" && <Harness box={box} flow={flow} models={models} workspacePath={workspacePath} onChange={onChange} />}
      {box.kind !== "chat" && <LeadsTo flow={flow} from={box.id} way={null} label={box.kind === "sort" ? t.rest : box.kind === "model" ? t.leaves : t.panel.leadsTo} onChange={onChange} />}
      {box.kind === "model" && <button type="button" className="settings-pane__btn" disabled={!canTry} title={canTry ? undefined : t.panel.writeFirst} onClick={onTry}>{t.panel.tryAlone}</button>}
    </>
  );
}

function LeadsTo({ flow, from, way, label, onChange }: Common & { from: string; way: string | null; label: string }) {
  const t = useT().sections.relay;
  return (
    <label className="relay-panel__field">
      <span>{label}</span>
      <select aria-label={t.panel.wireOf(label)} value={leadsTo(flow, from, way) ?? ""} onChange={(event) => onChange(connect(flow, from, way, event.target.value || null))}>
        <option value="">{t.panel.noWire}</option>
        {flow.boxes.filter((box) => box.id !== from && box.kind !== "request").map((box) => <option key={box.id} value={box.id}>{box.name}</option>)}
      </select>
    </label>
  );
}

function Cases({ box, flow, onChange }: Common & { box: RelaySort }) {
  const t = useT().sections.relay;
  const save = (cases: RelayCase[]) => onChange(replaceBox(flow, { ...box, cases }));
  const update = (index: number, part: Partial<Pick<RelayCase, "name" | "maxWords">> | RelayTest) =>
    save(box.cases.map((one, at) => (at === index ? ({ ...one, ...part } as RelayCase) : one)));
  const tests: Record<RelayTest["test"], RelayTest> = { words: { test: "words", words: [] }, file: { test: "file" }, any: { test: "any" } };
  return (
    <>
      <ol className="relay-panel__cases">
        {box.cases.map((one, index) => (
          <li key={one.id}>
            <div className="relay-panel__line">
              <Field label={t.panel.caseName} value={one.name} onChange={(name) => name && update(index, { name })} />
              <button type="button" className="local-ai__trash" disabled={index === 0} aria-label={t.panel.up(one.name)} title={t.panel.up(one.name)} onClick={() => save([...box.cases.slice(0, index - 1), one, box.cases[index - 1], ...box.cases.slice(index + 1)])}>
                <Icon icon="solar:arrow-up-linear" />
              </button>
              <button type="button" className="local-ai__trash" aria-label={t.panel.removeCase(one.name)} title={t.panel.removeCase(one.name)} onClick={() => save(box.cases.filter((_, at) => at !== index))}>
                <Icon icon="solar:trash-bin-minimalistic-linear" />
              </button>
            </div>
            <label className="relay-panel__field">
              <span>{t.panel.test}</span>
              <select value={one.test} onChange={(event) => update(index, tests[event.target.value as RelayTest["test"]])}>
                {(["words", "file", "any"] as const).map((test) => <option key={test} value={test}>{t.panel.tests[test]}</option>)}
              </select>
            </label>
            {one.test === "words" && <Field label={t.panel.words(one.name)} value={one.words.join(", ")} placeholder={t.panel.wordsExample} lines={2} onChange={(words) => update(index, { test: "words", words: wordsOf(words) })} />}
            <label className="relay-panel__field">
              <span>{t.panel.maxWords}</span>
              <input type="number" min={1} max={9999} value={one.maxWords ?? ""} placeholder={t.panel.noLimit} onChange={(event) => update(index, { maxWords: Math.round(Number(event.target.value)) || null })} />
            </label>
            <LeadsTo flow={flow} from={box.id} way={one.id} label={t.panel.leadsTo} onChange={onChange} />
          </li>
        ))}
      </ol>
      <button type="button" className="settings-pane__btn" onClick={() => save([...box.cases, { id: crypto.randomUUID(), name: t.panel.newCase, test: "words", words: [], maxWords: null }])}>{t.panel.addCase}</button>
      <small>{t.panel.wordsHint}</small>
    </>
  );
}

function Harness({ box, flow, models, workspacePath, onChange }: Common & { box: RelaySmall; models: RelayPlan["models"]; workspacePath: string }) {
  const t = useT().sections.relay;
  const lang = useLanguage();
  const [weights, setWeights] = useState<[number, number] | null>(null);
  const update = (part: Partial<RelaySmall>) => onChange(replaceBox(flow, { ...box, ...part }));
  useEffect(() => {
    let current = true;
    void api.relayWeights(box.instructions, workspacePath).then((next) => current && setWeights(next), () => {});
    return () => void (current = false);
  }, [box.instructions, workspacePath]);
  const number = (count: number) => count.toLocaleString(lang === "fr" ? "fr-FR" : "en-US");
  const value = modelIdFromRef(box.model);
  return (
    <>
      <label className="relay-panel__field">
        <span>{t.panel.model}</span>
        <select value={value} onChange={(event) => update({ model: models.find(([model]) => modelIdFromRef(model) === event.target.value)![0] })}>
          {!models.some(([model]) => modelIdFromRef(model) === value) && <option value={value}>{t.panel.gone(box.model.name)}</option>}
          {models.map(([model, label]) => <option key={modelIdFromRef(model)} value={modelIdFromRef(model)}>{label}</option>)}
        </select>
      </label>
      <h3>{t.panel.instructions}</h3>
      <Field label={t.panel.instructions} value={box.instructions} lines={9} onChange={(instructions) => update({ instructions })} />
      {weights && <small>{t.panel.weight(number(weights[0]), number(weights[1]))}</small>}
      <label className="relay-panel__field">
        <span>{t.panel.earlier}</span>
        <select value={box.earlier} onChange={(event) => update({ earlier: Number(event.target.value) })}>
          {EARLIER.map((count) => <option key={count}>{count}</option>)}
        </select>
      </label>
      <label className="relay-panel__field">
        <span>{t.panel.patience}</span>
        <select value={box.patienceSeconds} onChange={(event) => update({ patienceSeconds: Number(event.target.value) })}>
          {PATIENCE.map((count) => <option key={count} value={count}>{t.panel.seconds(count)}</option>)}
        </select>
      </label>
    </>
  );
}

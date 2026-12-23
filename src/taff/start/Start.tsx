import { useCallback, useEffect, useState } from "react";
import { BlobAvatar } from "../../components/BlobAvatar";
import { SettingsPane } from "../../components/SettingsPane";
import { useLanguage } from "../../lib/i18n";
import { api } from "../../lib/ipc";
import { SETTINGS_TEXT } from "../settings/text";
import { spacesApi, type TaffProject } from "../spaces/api";
import { Crew } from "../ui/Crew";
import { useText } from "../useText";
import { JOB_FACE, JOBS, START_TEXT, type Job } from "./text";
import "./start.css";

const KEY = "claake.taff.started";

/** The first steps are over, or were skipped. */
export function hasStarted(): boolean {
  try {
    return localStorage.getItem(KEY) !== null;
  } catch {
    return true;
  }
}

export function setStarted() {
  try {
    localStorage.setItem(KEY, "yes");
  } catch {
    // The first steps then come back at the next launch.
  }
}

/** `null` until it is known. */
function useConnected(): boolean | null {
  const [connected, setConnected] = useState<boolean | null>(null);
  const load = useCallback(
    () => void api.listConfiguredModelProviders().then((providers) => setConnected(providers.length > 0), () => setConnected(true)),
    [],
  );
  useEffect(() => {
    load();
    window.addEventListener("claakecode:providers-changed", load);
    return () => window.removeEventListener("claakecode:providers-changed", load);
  }, [load]);
  return connected;
}

/** The first steps in Taff: a subscription, then a first result from documents that are already there. */
export function Start({ freePath, onExample, onSkip }: {
  freePath: string;
  /** The project is ready: its first conversation gets this request. */
  onExample: (project: TaffProject, request: string) => void;
  onSkip: () => void;
}) {
  const t = useText(START_TEXT);
  const settings = useText(SETTINGS_TEXT);
  const language = useLanguage();
  const connected = useConnected();
  const [job, setJob] = useState<Job>("teaching");
  const [state, setState] = useState<"choosing" | "preparing" | "failed">("choosing");
  if (connected === null) return null;

  const prepare = async (request: string) => {
    setState("preparing");
    try {
      onExample(await spacesApi.createExample(job, language), request);
    } catch (err) {
      console.error(err);
      setState("failed");
    }
  };
  return (
    <main className="taff-start">
      {connected ? <Crew {...JOB_FACE[job]} /> : <Crew seed="galet" tone="leaf" />}
      <h1>{connected ? t.jobTitle : t.hello}</h1>
      <p>{connected ? t.jobHint : t.helloHint}</p>
      {connected ? (
        <>
          <div className="taff-start__jobs" role="tablist" aria-label={t.jobTitle}>
            {JOBS.map((id) => (
              <button key={id} type="button" role="tab" className="taff-btn" aria-selected={job === id} onClick={() => setJob(id)}>
                <BlobAvatar {...JOB_FACE[id]} size={24} />
                {t.jobs[id]}
              </button>
            ))}
          </div>
          <div className="taff-start__cards">
            {t.requests[job].map((request) => (
              <button key={request.title} type="button" className="taff-start__card" disabled={state === "preparing"} onClick={() => void prepare(request.text)}>
                <strong>{request.title}</strong>
                <span>{request.result}</span>
              </button>
            ))}
          </div>
          {state !== "choosing" && <p role={state === "failed" ? "alert" : "status"}>{state === "failed" ? t.failed : t.preparing}</p>}
        </>
      ) : (
        <div className="taff-start__account">
          <SettingsPane workspacePath={freePath} simple={{ ...settings, providers: t.account, usage: null, only: "providers" }} />
        </div>
      )}
      <button type="button" className="taff-start__skip" onClick={onSkip}>{t.skip}</button>
    </main>
  );
}

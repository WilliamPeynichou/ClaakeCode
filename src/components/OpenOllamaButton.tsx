import { useState } from "react";
import { api } from "../lib/ipc";
import { useT } from "../lib/i18n";
import "../styles/local-ai.css";

/** Starts Ollama from the place where a message could not be answered. */
export function OpenOllamaButton({ className }: { className: string }) {
  const t = useT().sections.localAi;
  const [state, setState] = useState<"stopped" | "opening" | "open">("stopped");
  const [error, setError] = useState<string | null>(null);
  const open = async () => {
    setState("opening");
    setError(null);
    try {
      await api.openOllama();
      setState("open");
    } catch (e) {
      setError(String(e));
      setState("stopped");
    }
  };
  if (state === "open") return <p>{t.opened}</p>;
  return (
    <>
      {error && <p role="alert">{error}</p>}
      <button type="button" className={className} disabled={state === "opening"} onClick={() => void open()}>
        {state === "opening" ? t.opening : t.open}
      </button>
    </>
  );
}

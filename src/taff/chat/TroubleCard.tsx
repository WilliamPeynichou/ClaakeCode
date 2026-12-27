import { useEffect } from "react";
import { OpenOllamaButton } from "../../components/OpenOllamaButton";
import { useText } from "../useText";
import { CHAT_TEXT } from "./text";
import { troubleOf } from "./trouble";

/** Says what happened in plain words. The technical message only goes to the log. */
export function TroubleCard({ message, onOpenSettings }: { message: string; onOpenSettings: (section: "providers" | "localAi") => void }) {
  const t = useText(CHAT_TEXT);
  useEffect(() => console.error(message), [message]);
  const trouble = troubleOf(message);
  const section = trouble === "account" ? "providers" : ["engine", "memory", "model", "repeats"].includes(trouble) ? "localAi" : null;
  return (
    <div className="taff-trouble" role="alert">
      <p>{t.troubles[trouble]}</p>
      {trouble === "stopped" && <OpenOllamaButton className="taff-btn" />}
      {section && <button type="button" className="taff-btn" onClick={() => onOpenSettings(section)}>{t.openSettings}</button>}
    </div>
  );
}

import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useT } from "../lib/i18n";

/** In-app notice when a ticket of the user becomes resolved (the system notification comes from Rust). */
export function TicketResolvedToast() {
  const t = useT().sections.support;
  const [version, setVersion] = useState<{ value: string | null } | null>(null);

  useEffect(() => {
    const unlisten = listen<{ fixedInVersion: string | null }>("ticket-resolved", (event) => {
      setVersion({ value: event.payload.fixedInVersion });
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  if (!version) return null;
  return (
    <div className="ticket-toast" role="status">
      <span>{t.resolvedToast(version.value)}</span>
      <button type="button" className="settings-pane__btn" onClick={() => setVersion(null)}>{t.close}</button>
    </div>
  );
}

import { Icon } from "@iconify/react";
import { useLanguage, useT } from "../../lib/i18n";
import { lapse, type RelayNote } from "../../lib/relay";

/** Says that a model of this computer answered, or that it left the request. */
export function RelayNoteBlock({ note, model, onAskAgain }: { note: RelayNote; model?: string; onAskAgain?: () => void }) {
  const t = useT().sections.relay.note;
  const time = lapse(note.duration_ms, useLanguage());
  const text = {
    trying: () => t.trying(note.model),
    answered: () => t.answered(note.model),
    passed: () => t.passed(note.model, time),
    failed: () => t.failed(note.model, time),
  }[note.state]();
  return (
    <div className="msg" data-role="assistant">
      <div className="relay-note" data-state={note.state}>
        <Icon icon="solar:cpu-linear" width={13} height={13} />
        <span>{text}</span>
        {note.state === "answered" && model && onAskAgain && <button type="button" onClick={onAskAgain}>{t.redo(model)}</button>}
      </div>
    </div>
  );
}

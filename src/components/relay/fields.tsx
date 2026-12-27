import { useEffect, useState } from "react";

/** Saved when the user leaves it: a list of words is not cut while it is written. */
export function Field({ label, value, placeholder, lines, onChange }: { label: string; value: string; placeholder?: string; lines?: number; onChange: (value: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const save = () => {
    if (draft !== value) onChange(draft.trim());
  };
  const common = { "aria-label": label, value: draft, placeholder, onBlur: save };
  if (lines) return <textarea {...common} rows={lines} onChange={(event) => setDraft(event.target.value)} />;
  return (
    <input
      {...common} type="text" spellCheck={false} onChange={(event) => setDraft(event.target.value)}
      onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
    />
  );
}

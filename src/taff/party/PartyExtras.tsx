import { useState, type FormEvent } from "react";
import { BlobAvatar } from "../../components/BlobAvatar";
import { MAX_PARTY_MESSAGE_CHARS } from "../../lib/party";
import { Dialog } from "../ui/Dialog";
import { useText } from "../useText";
import { useTaffParty } from "./context";
import { PARTY_TEXT } from "./text";
import "./party.css";

/** An invitation that has just come in, over any page. */
export function InviteCard({ onSee }: { onSee: () => void }) {
  const t = useText(PARTY_TEXT);
  const { received, setReceived } = useTaffParty();
  if (!received) return null;
  const close = () => setReceived(null);
  return (
    <div className="taff-party-invite" role="status">
      <BlobAvatar seed={received.fromLogin} size={44} />
      <p>{t.invites(received.fromLogin, received.slug)}</p>
      <button type="button" className="taff-btn taff-btn--main" onClick={() => {
        close();
        onSee();
      }}>{t.see}</button>
      <button type="button" className="taff-btn" onClick={close}>{t.close}</button>
    </div>
  );
}

/** Sends an answer of Claaky to the shared chat, after the user has read it again and shortened it. */
export function SendToParty({ text, onClose }: { text: string; onClose: () => void }) {
  const t = useText(PARTY_TEXT);
  const party = useTaffParty();
  const [draft, setDraft] = useState(() => Array.from(text.trim()).slice(0, MAX_PARTY_MESSAGE_CHARS).join(""));
  const [state, setState] = useState<"writing" | "sending" | "sent">("writing");
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setState("sending");
    const sent = await party.post("chat", draft.trim(), [], text.trim().startsWith(draft.trim()));
    setState(sent ? "sent" : "writing");
  };
  return (
    <Dialog title={t.sendTitle(party.state?.slug ?? "")} onClose={onClose}>
      {state === "sent" ? (
        <>
          <p role="status">{t.sent}</p>
          <div className="taff-dialog__actions"><button type="button" className="taff-btn" onClick={onClose}>OK</button></div>
        </>
      ) : (
        <form onSubmit={(event) => void submit(event)}>
          <textarea rows={8} value={draft} maxLength={MAX_PARTY_MESSAGE_CHARS} aria-label={t.sendTo} onChange={(e) => setDraft(e.target.value)} autoFocus />
          <small>{t.sendHint(MAX_PARTY_MESSAGE_CHARS)}</small>
          {party.error && <p role="alert">{t.failed} {party.error}</p>}
          <div className="taff-dialog__actions">
            <button type="button" className="taff-btn" onClick={onClose}>{t.cancel}</button>
            <button type="submit" className="taff-btn taff-btn--main" disabled={!draft.trim() || state === "sending"}>{t.send}</button>
          </div>
        </form>
      )}
    </Dialog>
  );
}

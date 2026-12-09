import { ClaakyRoom } from "./ClaakyRoom";
import { useT } from "../../lib/i18n";

/** Editor empty state: Claaky's 3D room (reacts to the agent), with two quick starts. */
export function ClaakyEmpty() {
  const t = useT();
  const act = (action: "new-chat" | "new-rlm-chat") =>
    window.dispatchEvent(new CustomEvent("claakecode:claaky-action", { detail: action }));

  return (
    <div className="editor-empty claaky-empty">
      <ClaakyRoom size={400} />
      <span className="editor-empty__title">{t.app.claakyEmpty.title}</span>
      <span className="editor-empty__sub">
        {t.app.claakyEmpty.sub}
      </span>
      <div className="claaky-empty__actions">
        <button type="button" className="claaky-empty__btn" onClick={() => act("new-chat")}>
          {t.app.claakyEmpty.chat}
        </button>
        <button type="button" className="claaky-empty__btn" onClick={() => act("new-rlm-chat")}>
          {t.app.claakyEmpty.rlm}
        </button>
      </div>
    </div>
  );
}

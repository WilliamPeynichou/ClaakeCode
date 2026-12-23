import { BlobAvatar } from "../../components/BlobAvatar";
import { ClaakeCodeMark } from "../../components/ClaakeCodeMark";
import { WindowControls } from "../../components/WindowControls";
import { loadLastWorkspace, loadRecents } from "../../lib/recents";
import { hasChosenMode, setAppMode, type AppMode } from "../appMode";
import { useText } from "../useText";
import { START_TEXT } from "./text";
import "../taff.css";
import "./start.css";

/** Someone who has never used the app: no mode chosen, no folder opened. */
export const isNewcomer = () => !hasChosenMode() && !loadLastWorkspace() && loadRecents().length === 0;

/** The very first screen: everyday work or code. Nobody has to find the switch by chance. */
export function FirstChoice({ onDone }: { onDone: () => void }) {
  const { choice } = useText(START_TEXT);
  const choose = (mode: AppMode) => () => {
    setAppMode(mode);
    onDone();
  };
  return (
    <div className="taff">
      <div className="titlebar" data-tauri-drag-region>
        <WindowControls />
      </div>
      <main className="taff-start taff-start--first">
        <ClaakeCodeMark size={52} decorative />
        <h1>{choice.title}</h1>
        <div className="taff-start__cards">
          <button type="button" className="taff-start__card" onClick={choose("taff")} autoFocus>
            <span className="taff-start__faces">
              <BlobAvatar seed="corail" tone="rose" size={40} />
              <BlobAvatar seed="ciel" tone="sun" size={40} />
              <BlobAvatar seed="plume" tone="blue" size={40} />
            </span>
            <strong>{choice.taff}</strong>
            <span>{choice.taffHint}</span>
          </button>
          <button type="button" className="taff-start__card" onClick={choose("code")}>
            <span className="taff-start__faces"><BlobAvatar seed="miel" tone="indigo" size={40} /></span>
            <strong>{choice.code}</strong>
            <span>{choice.codeHint}</span>
          </button>
        </div>
        <p>{choice.hint}</p>
      </main>
    </div>
  );
}

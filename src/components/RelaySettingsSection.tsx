import { api } from "../lib/ipc";
import { useLanguage } from "../lib/i18n";
import { modelRefFromId, runsHere, type ModelEntry } from "../lib/models";
import { RustScreen } from "./RustScreen";
import "../styles/local-ai.css";
import "../styles/relay.css";

/** Made in Rust: `crates/claakecode-app/src/relay/screen.rs`. `models`: those of the chat, to compare with. */
export function RelaySettingsSection({ workspacePath, models, onOpenLocalAi }: { workspacePath: string; models: readonly ModelEntry[]; onOpenLocalAi: () => void }) {
  const french = useLanguage() === "fr";
  const others = models.filter((model) => !runsHere(model.provider)).map((model) => ({ model: modelRefFromId(model.value), label: model.label }));
  return (
    <RustScreen
      key={`${french} ${workspacePath}`} tells={{ others }} onGo={onOpenLocalAi}
      open={(show) => api.relayOpen(workspacePath, french, show)} send={api.relayEvent}
    />
  );
}

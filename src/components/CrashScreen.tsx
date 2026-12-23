import { Component, type ReactNode } from "react";
import { messages } from "../lib/i18n";
import "./crashScreen.css";

/** Shown when the display breaks, in the place of an empty window. */
export class CrashScreen extends Component<{ children: ReactNode }, { broken: boolean }> {
  state = { broken: false };

  static getDerivedStateFromError() {
    return { broken: true };
  }

  render() {
    if (!this.state.broken) return this.props.children;
    const t = messages().common;
    return (
      <main className="crash-screen" role="alert" data-tauri-drag-region>
        <h1>{t.crashTitle}</h1>
        <p>{t.crashText}</p>
        <button type="button" autoFocus onClick={() => window.location.reload()}>{t.crashReload}</button>
      </main>
    );
  }
}

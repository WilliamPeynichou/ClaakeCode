import { Component, type ReactNode } from "react";
import "./crashScreen.css";

type Words = { title: string; text: string; reload: string };

/** Shown when the display breaks, in the place of an empty window. `words` is called at that moment: the language may have changed. */
export class CrashScreen extends Component<{ words: () => Words; children: ReactNode }, { broken: boolean }> {
  state = { broken: false };

  static getDerivedStateFromError() {
    return { broken: true };
  }

  render() {
    if (!this.state.broken) return this.props.children;
    const { title, text, reload } = this.props.words();
    return (
      <main className="crash-screen" role="alert" data-tauri-drag-region>
        <h1>{title}</h1>
        <p>{text}</p>
        <button type="button" autoFocus onClick={() => window.location.reload()}>{reload}</button>
      </main>
    );
  }
}

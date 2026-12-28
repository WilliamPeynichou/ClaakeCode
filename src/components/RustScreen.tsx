import { useEffect, useRef } from "react";
import { putInPlace } from "../lib/drawing";

/** `at`: its number. An older drawing that comes late is not shown. */
export type Drawing = { at: number; html: string };

type Point = { x: number; y: number };

/** As `Event` in `crates/claakecode-app/src/screen.rs`. */
export type ScreenEvent =
  | { kind: "act"; on: unknown; value: string }
  | { kind: "press"; on: unknown; at: Point }
  | { kind: "move" | "release"; at: Point }
  | { kind: "scroll"; by: Point }
  | { kind: "zoom"; by: number; at: Point }
  | { kind: "size"; width: number; height: number }
  | { kind: "cancel" | "gone" };

type Screen = {
  /** `show`: for the drawings that do not come from an action of the user. */
  open: (show: (drawing: Drawing) => void) => Promise<Drawing>;
  send: (event: ScreenEvent) => Promise<Drawing>;
  /** Another place of the app, that a `data-go` names. */
  onGo: (place: string) => void;
};

/**
 * A screen made in Rust: Rust keeps its state, decides and draws it. Here, only what a window alone can do, the same for all
 * of them: put the drawing in place, and tell what the user did. The drawing says what comes back:
 * - `data-act`: when a button is pressed, a field changed (`data-live`: at each letter) or a dialog closed with Escape;
 * - `data-keys`: for each key;
 * - `data-stage`: the part where things are moved by hand; `data-grab`: what the hand takes there;
 * - `data-go`: another place of the app.
 */
export function RustScreen({ tells, ...screen }: Screen & { /** An action for what the window knows: sent again when it changes. */ tells: unknown }) {
  const root = useRef<HTMLDivElement>(null);
  const first = useRef(screen);
  const tell = useRef<(event: ScreenEvent) => void>(() => {});
  const told = JSON.stringify(tells);
  useEffect(() => {
    const leave = new AbortController();
    tell.current = connect(root.current!, first.current, leave.signal);
    return () => leave.abort();
  }, []);
  useEffect(() => tell.current({ kind: "act", on: JSON.parse(told), value: "" }), [told]);
  return <div ref={root} style={{ display: "contents" }} />;
}

function connect(here: HTMLElement, { open, send, onGo }: Screen, left: AbortSignal): (event: ScreenEvent) => void {
  let shown = 0;
  let stage: HTMLElement | null = null;
  const size = new ResizeObserver(([{ contentRect: { width, height } }]) => tell({ kind: "size", width, height }));

  const show = ({ at, html }: Drawing) => {
    if (left.aborted || at <= shown) return;
    shown = at;
    putInPlace(here, html);
    here.querySelectorAll<HTMLDialogElement>("dialog:not([open])").forEach((dialog) => dialog.showModal());
    const now = here.querySelector<HTMLElement>("[data-stage]");
    if (now === stage) return;
    size.disconnect();
    stage = now;
    if (stage) size.observe(stage);
  };

  // One at a time, in order. While Rust answers, only the last place of the hand is kept.
  const waiting: ScreenEvent[] = [];
  let busy = true;
  const tell = (event: ScreenEvent) => {
    const last = waiting.at(-1);
    if (event.kind === "move" && last?.kind === "move") last.at = event.at;
    else if (event.kind === "scroll" && last?.kind === "scroll") last.by = { x: last.by.x + event.by.x, y: last.by.y + event.by.y };
    else waiting.push(event);
    if (!busy) void work();
  };
  const work = async (first?: Promise<Drawing>) => {
    busy = true;
    if (first) await first.then(show, console.error);
    while (waiting.length > 0) await send(waiting.shift()!).then(show, console.error);
    busy = false;
  };
  void work(open(show).catch((error) => {
    here.textContent = String(error);
    throw error;
  }));

  const act = (element: HTMLElement | SVGElement) => tell({ kind: "act", on: JSON.parse(element.dataset.act!), value: "value" in element ? String(element.value) : "" });
  const place = (event: { clientX: number; clientY: number }): Point => {
    const edge = stage!.getBoundingClientRect();
    return { x: event.clientX - edge.left, y: event.clientY - edge.top };
  };
  const on = <Type extends keyof HTMLElementEventMap>(type: Type, listener: (event: HTMLElementEventMap[Type], target: HTMLElement) => void, options: AddEventListenerOptions = {}) =>
    here.addEventListener(type, (event) => listener(event, event.target as HTMLElement), { ...options, signal: left });

  on("click", (_, target) => {
    const pressed = target.closest<HTMLElement>("button[data-act], [role=button][data-act], [data-go]");
    if (pressed?.dataset.go) onGo(pressed.dataset.go);
    else if (pressed) act(pressed);
  });
  on("input", (_, target) => void (target.matches("[data-live]") && act(target)));
  on("change", (_, target) => void (target.matches("[data-act]:not([data-live])") && act(target)));
  // They stay open until the next drawing says otherwise.
  for (const type of ["cancel", "close"] as const) {
    on(type, (event, target) => {
      if (!target.matches("dialog[data-act]")) return;
      event.preventDefault();
      act(target);
    }, { capture: true });
  }
  on("keydown", (event, target) => {
    const name = [(event.metaKey || event.ctrlKey) && "Mod", event.shiftKey && "Shift", event.key].filter(Boolean).join("+");
    if (target.matches("[role=button][data-act]") && (name === "Enter" || name === " ")) {
      event.preventDefault();
      return act(target);
    }
    const writing = target.matches("input, textarea, select");
    for (let element = target.closest<HTMLElement>("[data-keys]"); element; element = element.parentElement!.closest("[data-keys]")) {
      const action = JSON.parse(element.dataset.keys!)[name];
      if (!action || event.isComposing || (writing && element !== target)) continue;
      event.preventDefault();
      return tell({ kind: "act", on: action, value: "" });
    }
  });

  on("pointerdown", (event, target) => {
    if (event.button !== 0 || !stage?.contains(target) || stage.contains(target.closest("[data-act]"))) return;
    stage.setPointerCapture(event.pointerId);
    tell({ kind: "press", on: JSON.parse(target.closest<HTMLElement>("[data-grab]")?.dataset.grab ?? "null"), at: place(event) });
  });
  on("pointermove", (event) => void (stage?.hasPointerCapture(event.pointerId) && tell({ kind: "move", at: place(event) })));
  on("pointerup", (event) => void (stage?.hasPointerCapture(event.pointerId) && tell({ kind: "release", at: place(event) })));
  on("pointercancel", () => tell({ kind: "cancel" }));
  on("wheel", (event, target) => {
    if (!stage?.contains(target)) return;
    event.preventDefault();
    if (event.ctrlKey || event.metaKey) tell({ kind: "zoom", by: Math.exp(-event.deltaY / 200), at: place(event) });
    else tell({ kind: "scroll", by: { x: event.deltaX, y: event.deltaY } });
  }, { passive: false });
  // Safari has its own events for a pinch, the others send a wheel with Ctrl.
  let scale = 1;
  for (const type of ["gesturestart", "gesturechange"]) {
    here.addEventListener(type, (event) => {
      if (!stage?.contains(event.target as Node)) return;
      event.preventDefault();
      const pinch = event as MouseEvent & { scale: number };
      if (type === "gesturechange") tell({ kind: "zoom", by: pinch.scale / scale, at: place(pinch) });
      scale = pinch.scale;
    }, { passive: false, signal: left });
  }

  left.addEventListener("abort", () => {
    size.disconnect();
    tell({ kind: "gone" });
  });
  return tell;
}

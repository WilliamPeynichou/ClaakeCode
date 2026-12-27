import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { Icon } from "@iconify/react";
import { useT } from "../../lib/i18n";
import {
  BOX_WIDTH, around, boxHeight, connect, leadsTo, removeBox, waysOut, wayIn, wayOut, wirePath,
  type Point, type RelayBox, type RelayFlow, type RelayProblem,
} from "../../lib/relay";

const ICONS = { request: "solar:chat-round-line-linear", sort: "solar:routing-2-linear", model: "solar:cpu-linear", chat: "solar:cloud-linear" };
const GRID = 10;
const ZOOM = { least: 0.35, readable: 0.75, most: 1.6 };

type View = Point & { zoom: number };
export type WayOut = { from: string; case: string | null };
/** What a box shows during a trial. */
export type BoxState = { text: string; state: "running" | "done" | "left" };

type Gesture =
  | { kind: "look"; start: Point; view: View }
  | { kind: "move"; box: RelayBox; start: Point; by: Point }
  | { kind: "wire"; way: WayOut; to: Point; over: string | null };

type Props = {
  flow: RelayFlow;
  modelName: (box: RelayBox) => string;
  problems: Map<string, RelayProblem[]>;
  /** The boxes and the ways out that a trial went through. */
  states: Map<string, BoxState>;
  taken: readonly WayOut[];
  selected: string | null;
  /** Hidden by the panel, on the right. */
  covered: number;
  onSelect: (id: string | null) => void;
  onChange: (flow: RelayFlow) => void;
  /** A wire that is dropped on an empty place asks for a new box. */
  onDrop: (way: WayOut, at: Point, screen: Point) => void;
  children?: ReactNode;
};

const same = (a: WayOut, b: WayOut) => a.from === b.from && a.case === b.case;
const round = (value: number) => Math.round(value / GRID) * GRID;

/** The boxes and their wires. The wheel moves the view; with Ctrl or a pinch, it zooms. */
export function RelayBoard({ flow, modelName, problems, states, taken, selected, covered, onSelect, onChange, onDrop, children }: Props) {
  const t = useT().sections.relay;
  const board = useRef<HTMLDivElement>(null);
  const [view, setView] = useState<View>({ x: 0, y: 0, zoom: 1 });
  const [gesture, setGesture] = useState<Gesture | null>(null);
  // Everything stays in sight until the user moves the view.
  const [follows, setFollows] = useState(true);

  const boxes = flow.boxes.map((box) => (gesture?.kind === "move" && gesture.box.id === box.id ? { ...box, x: round(box.x + gesture.by.x), y: round(box.y + gesture.by.y) } : box));
  const find = (id: string) => boxes.find((box) => box.id === id);
  const isTaken = (way: WayOut) => taken.some((one) => same(one, way));
  const area = around(boxes, 400);

  const showAll = useCallback(() => {
    const room = board.current;
    if (!room || !flow.boxes.length) return;
    const width = room.clientWidth - covered;
    const fit = (shown: ReturnType<typeof around>, zoom: number) =>
      setView({ x: (width - shown.width * zoom) / 2 - shown.x * zoom, y: (room.clientHeight - shown.height * zoom) / 2 - shown.y * zoom, zoom });
    const all = around(flow.boxes, 28);
    const zoom = Math.max(ZOOM.least, Math.min(1, width / all.width, room.clientHeight / all.height));
    const one = flow.boxes.filter((box) => box.id === selected);
    if (one.length && zoom < ZOOM.readable) fit(around(one, 0), ZOOM.readable);
    else fit(all, zoom);
  }, [flow.boxes, covered, selected]);

  useLayoutEffect(() => {
    if (!follows) return;
    showAll();
    const watch = new ResizeObserver(showAll);
    watch.observe(board.current!);
    return () => watch.disconnect();
  }, [follows, showAll]);

  const zoomBy = useCallback((factor: number, at?: Point) => {
    setFollows(false);
    setView((view) => {
      const room = board.current!;
      const { x, y } = at ?? { x: room.clientWidth / 2, y: room.clientHeight / 2 };
      const zoom = Math.max(ZOOM.least, Math.min(ZOOM.most, view.zoom * factor));
      return { x: x - ((x - view.x) * zoom) / view.zoom, y: y - ((y - view.y) * zoom) / view.zoom, zoom };
    });
  }, []);

  const onBoard = (event: { clientX: number; clientY: number }): Point => {
    const edge = board.current!.getBoundingClientRect();
    return { x: event.clientX - edge.left, y: event.clientY - edge.top };
  };

  useEffect(() => {
    const room = board.current!;
    // React listens to the wheel without the right to stop the scroll of the page.
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      if (event.ctrlKey || event.metaKey) return zoomBy(Math.exp(-event.deltaY / 200), onBoard(event));
      setFollows(false);
      setView((view) => ({ ...view, x: view.x - event.deltaX, y: view.y - event.deltaY }));
    };
    // Safari has its own events for a pinch, the others send a wheel with Ctrl.
    let scale = 1;
    const pinch = (event: Event) => {
      event.preventDefault();
      const gesture = event as MouseEvent & { scale: number };
      if (event.type === "gesturechange") zoomBy(gesture.scale / scale, onBoard(gesture));
      scale = gesture.scale;
    };
    const listeners: [string, (event: never) => void][] = [["wheel", wheel], ["gesturestart", pinch], ["gesturechange", pinch]];
    for (const [type, listener] of listeners) room.addEventListener(type, listener as EventListener, { passive: false });
    return () => {
      for (const [type, listener] of listeners) room.removeEventListener(type, listener as EventListener);
    };
  }, [zoomBy]);

  // Once the user has moved the view, only a selected box that is out of sight moves it.
  useEffect(() => {
    const box = flow.boxes.find((box) => box.id === selected);
    if (follows || !box) return;
    setView((view) => {
      const room = board.current!;
      const shift = (start: number, size: number, most: number) => Math.min(0, most - 16 - start - size) || Math.max(0, 16 - start);
      const x = shift(view.x + box.x * view.zoom, BOX_WIDTH * view.zoom, room.clientWidth - covered);
      const y = shift(view.y + box.y * view.zoom, boxHeight(box) * view.zoom, room.clientHeight);
      return x || y ? { ...view, x: view.x + x, y: view.y + y } : view;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selected, covered]);

  const inside = (event: { clientX: number; clientY: number }): Point => {
    const at = onBoard(event);
    return { x: (at.x - view.x) / view.zoom, y: (at.y - view.y) / view.zoom };
  };

  const press = (event: PointerEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement;
    if (event.button !== 0 || target.closest("[data-cut], button")) return;
    const start = { x: event.clientX, y: event.clientY };
    const box = find(target.closest<HTMLElement>("[data-box]")?.dataset.box ?? "");
    const way = target.closest<HTMLElement>("[data-way]")?.dataset.way;
    event.currentTarget.setPointerCapture(event.pointerId);
    if (box && way !== undefined) setGesture({ kind: "wire", way: { from: box.id, case: way || null }, to: inside(event), over: null });
    else if (box) setGesture({ kind: "move", box, start, by: { x: 0, y: 0 } });
    else setGesture({ kind: "look", start, view });
  };

  const drag = (event: PointerEvent<HTMLDivElement>) => {
    if (!gesture) return;
    if (gesture.kind === "wire") {
      const under = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-box]")?.dataset.box;
      const box = find(under ?? "");
      setGesture({ ...gesture, to: inside(event), over: box && box.kind !== "request" && box.id !== gesture.way.from ? box.id : null });
      return;
    }
    const by = { x: event.clientX - gesture.start.x, y: event.clientY - gesture.start.y };
    if (gesture.kind === "move") {
      setGesture({ ...gesture, by: { x: by.x / view.zoom, y: by.y / view.zoom } });
    } else if (by.x || by.y) {
      setFollows(false);
      setView({ ...gesture.view, x: gesture.view.x + by.x, y: gesture.view.y + by.y });
    }
  };

  const release = (event: PointerEvent<HTMLDivElement>) => {
    if (!gesture) return;
    setGesture(null);
    if (gesture.kind === "wire") {
      const under = document.elementFromPoint(event.clientX, event.clientY);
      if (gesture.over) onChange(connect(flow, gesture.way.from, gesture.way.case, gesture.over));
      else if (board.current!.contains(under) && !under!.closest("[data-box], button")) onDrop(gesture.way, inside(event), onBoard(event));
      return;
    }
    if (gesture.kind === "move") {
      const moved = find(gesture.box.id)!;
      if (moved.x === gesture.box.x && moved.y === gesture.box.y) return onSelect(moved.id);
      setFollows(false);
      onChange({ ...flow, boxes });
      return;
    }
    if (Math.hypot(event.clientX - gesture.start.x, event.clientY - gesture.start.y) < 4) onSelect(null);
  };

  const byKey = (event: KeyboardEvent, box: RelayBox) => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (step) {
      const [x, y] = step.map((value) => value * GRID * (event.shiftKey ? 5 : 1));
      onChange({ ...flow, boxes: flow.boxes.map((other) => (other.id === box.id ? { ...other, x: other.x + x, y: other.y + y } : other)) });
    } else if (event.key === "Enter" || event.key === " ") onSelect(box.id);
    else if ((event.key === "Delete" || event.key === "Backspace") && (box.kind === "sort" || box.kind === "model")) onChange(removeBox(flow, box.id));
    else return;
    event.preventDefault();
  };

  const subtitle = (box: RelayBox) => (box.kind === "model" ? modelName(box) : t.boxes[box.kind].does);
  const label = (box: RelayBox, way: string | null) => (box.kind === "sort" ? (box.cases.find((one) => one.id === way)?.name ?? t.rest) : box.kind === "model" ? t.leaves : t.boxes.request.name);

  return (
    <div
      ref={board} className="relay-board" data-gesture={gesture?.kind} data-follows={follows || undefined}
      style={{ backgroundPosition: `${view.x}px ${view.y}px`, backgroundSize: `${view.zoom * 20}px ${view.zoom * 20}px` }}
      onPointerDown={press} onPointerMove={drag} onPointerUp={release} onPointerCancel={() => setGesture(null)}
    >
      <div className="relay-board__plane" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}>
        <svg style={{ left: area.x, top: area.y }} width={area.width} height={area.height} viewBox={`${area.x} ${area.y} ${area.width} ${area.height}`}>
          {[...flow.wires].sort((a, b) => Number(isTaken(a)) - Number(isTaken(b))).map((wire) => {
            const [from, to] = [find(wire.from), find(wire.to)];
            if (!from || !to || (gesture?.kind === "wire" && same(gesture.way, wire))) return null;
            const { line, middle } = wirePath(wayOut(from, wire.case), wayIn(to));
            const cut = () => onChange(connect(flow, wire.from, wire.case, null));
            return (
              <g key={`${wire.from} ${wire.case}`} className="relay-wire" data-taken={isTaken(wire) || undefined}>
                <path className="relay-wire__room" d={line} />
                <path d={line} />
                <g
                  data-cut role="button" tabIndex={0} aria-label={t.cut(label(from, wire.case), to.name)} transform={`translate(${middle.x} ${middle.y})`}
                  onClick={cut} onKeyDown={(event) => (event.key === "Enter" || event.key === " " || event.key === "Delete" || event.key === "Backspace") && (event.preventDefault(), cut())}
                >
                  <circle r={9} />
                  <path d="M-3 -3L3 3M3 -3L-3 3" />
                </g>
              </g>
            );
          })}
          {gesture?.kind === "wire" && find(gesture.way.from) && (
            <g className="relay-wire" data-drawn="">
              <path d={wirePath(wayOut(find(gesture.way.from)!, gesture.way.case), gesture.over ? wayIn(find(gesture.over)!) : gesture.to).line} />
            </g>
          )}
        </svg>
        {boxes.map((box) => {
          const [state, wrong] = [states.get(box.id), problems.get(box.id)];
          return (
            <div
              key={box.id} data-box={box.id} data-kind={box.kind} data-state={state?.state} data-selected={selected === box.id || undefined}
              data-over={(gesture?.kind === "wire" && gesture.over === box.id) || undefined}
              className="relay-box" role="button" tabIndex={0} aria-pressed={selected === box.id}
              aria-label={[box.name, subtitle(box), state?.text, ...(wrong ?? []).map((problem) => t.problems[problem])].filter(Boolean).join(", ")}
              style={{ left: box.x, top: box.y, width: BOX_WIDTH, height: boxHeight(box) }} onKeyDown={(event) => byKey(event, box)}
            >
              {box.kind !== "request" && <i className="relay-box__in" />}
              <div className="relay-box__head">
                <span className="relay-box__icon"><Icon icon={ICONS[box.kind]} width={16} height={16} /></span>
                <span className="relay-box__name"><strong>{box.name}</strong><small title={state?.text ?? subtitle(box)}>{state?.text ?? subtitle(box)}</small></span>
                {wrong && <span className="relay-box__wrong" title={wrong.map((problem) => t.problems[problem]).join(". ")}><Icon icon="solar:danger-triangle-linear" width={15} height={15} /></span>}
              </div>
              {waysOut(box).map((way) => (
                <div key={way.case ?? ""} className="relay-box__way" data-way={way.case ?? ""} data-taken={isTaken({ from: box.id, case: way.case }) || undefined} style={{ top: way.y }}>
                  {box.kind !== "request" && <span data-rest={way.case === null || undefined}>{label(box, way.case)}</span>}
                  <i data-free={leadsTo(flow, box.id, way.case) ? undefined : ""} />
                </div>
              ))}
            </div>
          );
        })}
      </div>
      {children}
      <div className="relay-board__zoom">
        <button type="button" aria-label={t.zoomOut} title={t.zoomOut} onClick={() => zoomBy(1 / 1.2)}><Icon icon="solar:magnifer-zoom-out-linear" width={16} height={16} /></button>
        <button type="button" aria-label={t.zoomIn} title={t.zoomIn} onClick={() => zoomBy(1.2)}><Icon icon="solar:magnifer-zoom-in-linear" width={16} height={16} /></button>
        <button type="button" disabled={follows} onClick={() => setFollows(true)}>{t.showAll}</button>
      </div>
    </div>
  );
}

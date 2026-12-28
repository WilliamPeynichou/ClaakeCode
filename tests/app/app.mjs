// Opens the real app through tauri-driver and uses it like a person: by what is on the screen.
import { spawn } from "node:child_process";
import fs from "node:fs";

const DRIVER = "http://127.0.0.1:4444";
const ELEMENT = "element-6066-11e4-a52e-4f735466cecf";
const ENTER = "\uE007";
export const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function openApp(application, shots) {
  fs.mkdirSync(shots, { recursive: true });
  const driver = spawn("tauri-driver", [], { stdio: "ignore" });
  await wait(2500);
  const call = async (method, path, body) => {
    const response = await fetch(DRIVER + path, { method, body: body && JSON.stringify(body) });
    const { value } = await response.json();
    if (value?.error) throw new Error(`${value.error}: ${value.message}`);
    return value;
  };
  const { sessionId } = await call("POST", "/session", { capabilities: { alwaysMatch: { "tauri:options": { application } } } });
  const session = (method, path, body) => call(method, `/session/${sessionId}${path}`, body);

  const run = (script, ...args) => session("POST", "/execute/sync", { script, args });
  const shot = async (name) => fs.writeFileSync(`${shots}/${name}.png`, Buffer.from(await session("GET", "/screenshot"), "base64"));
  const text = () => run("return document.body.innerText");
  const fail = async (message) => {
    await shot("failure");
    throw new Error(`${message}\n${(await text()).slice(0, 2000)}`);
  };
  /** The last one that shows: a dialog comes after what it covers. */
  const visible = async (using, value) => {
    const found = [];
    for (const element of await session("POST", "/elements", { using, value })) {
      if (await session("GET", `/element/${element[ELEMENT]}/displayed`)) found.push(element[ELEMENT]);
    }
    return found.at(-1);
  };
  const until = async (what, test, ms = 30_000) => {
    for (const end = Date.now() + ms; Date.now() < end; await wait(400)) {
      if (await test()) return;
    }
    await fail(`never came: ${what}`);
  };
  /** Writes in a field, then presses Enter. */
  const enter = async (css, words) => {
    const box = await visible("css selector", css);
    if (!box) await fail(`no field: ${css}`);
    await session("POST", `/element/${box}/value`, { text: words + ENTER });
  };
  // On Windows, the driver answers before the page is there.
  await until("the window", () => run("return document.querySelectorAll('#root *').length"), 90_000);
  return {
    shot, text, until, run,
    invoke: (command, input) => run("return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])", command, input),
    /** From the middle of an element to the middle of another, with the button of the mouse down. */
    drag: async (from, to) => {
      const middle = async (css) => {
        const [x, y] = await run("const edge = document.querySelector(arguments[0]).getBoundingClientRect(); return [edge.x + edge.width / 2, edge.y + edge.height / 2]", css);
        return { type: "pointerMove", duration: 200, x: Math.round(x), y: Math.round(y) };
      };
      const actions = [await middle(from), { type: "pointerDown", button: 0 }, await middle(to), { type: "pause", duration: 100 }, { type: "pointerUp", button: 0 }];
      await session("POST", "/actions", { actions: [{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions }] });
    },
    /** Turns the wheel on a board drawn by Rust: time until its plane moves, for the middle gesture and the slowest ones. */
    pace: (board, plane) => run(`
      const [board, plane] = [...arguments].map((css) => document.querySelector(css));
      const gesture = (deltaX) => new Promise((resolve) => {
        const start = performance.now();
        const moved = new MutationObserver(() => { moved.disconnect(); resolve(performance.now() - start); });
        moved.observe(plane, { attributes: true, attributeFilter: ["style"] });
        board.dispatchEvent(new WheelEvent("wheel", { deltaX, bubbles: true, cancelable: true }));
      });
      return (async () => {
        const times = [];
        for (let turn = 0; turn < 100; turn++) times.push(await gesture(turn % 2 ? 4 : -4));
        times.sort((a, b) => a - b);
        return [times[50], times[94]].map((time) => time.toFixed(1) + " ms").join(", ");
      })()`, board, plane),
    /** Starts again with these values in the memory of the window. */
    startWith: async (values) => {
      await run("for (const [key, value] of Object.entries(arguments[0])) localStorage.setItem(key, value)", values);
      await session("POST", "/refresh", {});
      await wait(1500);
    },
    count: (css) => run("return document.querySelectorAll(arguments[0]).length", css),
    sees: (words, ms) => until(words, async () => (await text()).includes(words), ms),
    /** A message appears little by little: its buttons are not displayed at once. */
    tap: async (xpath) => {
      let element;
      await until(`something to press: ${xpath}`, async () => (element = await visible("xpath", xpath)), 10_000);
      await session("POST", `/element/${element}/click`, {});
      await wait(500);
    },
    /** Sends a message. Without `words`, the one that is already written. */
    say: (words = "") => enter(".chat-col textarea", words),
    enter,
    written: () => run("return [...document.querySelectorAll('textarea')].map((box) => box.value).join('\\n')"),
    close: async () => {
      await session("DELETE", "").catch(() => {});
      driver.kill();
    },
  };
}

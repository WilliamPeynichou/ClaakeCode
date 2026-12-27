// The programs of the computer, when Claake runs from an AppImage, whose Python and libraries must not reach them.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { openApp } from "./app.mjs";

const image = process.env.APPDIR ?? "/tmp/image-of-claake";
const project = path.join(os.homedir(), "programs");
fs.mkdirSync(project, { recursive: true });
const read = (name) => (fs.existsSync(path.join(project, name)) ? fs.readFileSync(path.join(project, name), "utf8").trim() : "");

// What `AppRun` does. With this home, `python3` stops at once.
Object.assign(process.env, { APPDIR: image, PYTHONHOME: `${image}/usr/`, LD_LIBRARY_PATH: `${image}/usr/lib/` });
const app = await openApp(path.resolve(process.env.CLAAKE_APP ?? "target/debug/claakecode"), "shots");
try {
  await app.startWith({ "claakecode.language": "fr", "claake.mode": "code", "claakecode.lastWorkspace": project });
  await app.until("the app", () => app.count('[title="Réglages"]'), 60_000);
  const command = (name, input) => app.run("return window.__TAURI_INTERNALS__.invoke(arguments[0], { input: arguments[1] })", name, input);
  const session = { sessionId: "programs", token: "programs" };
  await command("spawn_terminal", { ...session, workspacePath: project, cols: 80, rows: 24 });
  await command("write_terminal", { ...session, data: "env > variables.txt; python3 -c 'print(6 * 7)' > python.txt 2>&1; echo ok > end.txt\n" });
  await app.until("the end of the commands", () => read("end.txt") === "ok", 60_000);
  assert.equal(read("python.txt"), "42");
  assert.match(read("variables.txt"), /^PATH=/m);
  assert.ok(!read("variables.txt").includes(image), read("variables.txt"));
  console.log("ok");
} finally {
  await app.close();
}
process.exit(0);

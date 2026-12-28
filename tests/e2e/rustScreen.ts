import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { createInterface } from 'node:readline';

const PROGRAM = path.join(process.env.CARGO_TARGET_DIR ?? 'target', 'debug/examples/relay_screen');

/** Gives a page the real screen, drawn by Rust. Only the models are played. The mock of Tauri calls `rustScreen`. */
export async function playRustScreen(page: any) {
  if (!existsSync(PROGRAM)) throw new Error(`${PROGRAM} is missing: cargo build -p claakecode-app --example relay_screen`);
  const rust = spawn(PROGRAM, { stdio: ['pipe', 'pipe', 'inherit'] });
  const waiting: ((drawing: unknown) => void)[] = [];
  createInterface({ input: rust.stdout }).on('line', (line) => {
    const { answer, shown } = JSON.parse(line);
    if (answer) waiting.shift()!(answer);
    else page.evaluate((drawing: unknown) => (window as any).__mock.show(drawing), shown).catch(() => {});
  });
  page.once('close', () => rust.stdin.end());
  await page.exposeFunction('rustScreen', (line: object) => new Promise((answer) => {
    waiting.push(answer);
    rust.stdin.write(`${JSON.stringify(line)}\n`);
  }));
}

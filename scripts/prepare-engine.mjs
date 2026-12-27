// Bundles the engine of the local models (crates/claakecode-local/src/builtin.rs): the `llama-server` of a pinned
// llama.cpp release, SHA-256 verified, with only the libraries it needs. One folder per processor.
//
// Opt-in, like the RLM engine: CLAAKECODE_BUNDLE_PRIME=1 (release CI) or --force.
import { execFile as execFileCallback } from "node:child_process";
import { promises as fs } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { downloadAndUnpack, targetTriples } from "./prepare-prime-sidecar.mjs";

const execFile = promisify(execFileCallback);

/** llama.cpp 1.1.1: the last stable version built for the Macs with an Intel processor. */
const BUILD = "b12977";
/** With Vulkan, which works with the graphics cards of every maker; without a card, the processor does the work. */
const ARCHIVES = {
  "aarch64-apple-darwin": ["macos-arm64.tar.gz", "3eca6041c3a4e1a42c56136c34b88c55f5dc52028b8947f3e688548de1d7b1c9"],
  "x86_64-apple-darwin": ["macos-x64.tar.gz", "3c8fd1a9910907f13bb47481499222bad2ad47d23772347cb1c16663ace83a0f"],
  "x86_64-unknown-linux-gnu": ["ubuntu-vulkan-x64.tar.gz", "0c594d3959fc30b3bec61f7a6a488552bc78d97f3793ebd9e96400a4c168381a"],
  "x86_64-pc-windows-msvc": ["win-vulkan-x64.zip", "7eb25d19b6279242eadcd6bca45a1ffb2660b7de7fe074014ae6e2dc739c511f"],
};
/** The other files are tools for a terminal. */
const NEEDED = {
  darwin: /^(llama-server|libllama-server-impl\.dylib|lib(ggml(-base|-cpu|-blas|-metal|-rpc)?|llama(-common)?|mtmd)\.1\.dylib)$/,
  linux: /^(llama-server|libllama-server-impl\.so|lib(ggml(-base)?|llama(-common)?|mtmd)\.so\.1|libggml-(cpu-.+|vulkan)\.so)$/,
  win32: /^(LICENSE-.+|llama-server\.exe|(llama(-server-impl|-common)?|mtmd|ggml(-base|-cpu-.+|-vulkan)?|libomp)\.dll)$/,
};
/** Of the system that builds: a new computer may not have them. */
const RUNTIME = {
  darwin: [],
  linux: ["/usr/lib/x86_64-linux-gnu/libgomp.so.1"],
  win32: ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"].map((name) => path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", name)),
};

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const engineDir = path.join(projectRoot, "src-tauri", "engine");
const program = process.platform === "win32" ? "llama-server.exe" : "llama-server";

if (process.env.CLAAKECODE_BUNDLE_PRIME === "1" || process.argv.includes("--force")) {
  await fs.rm(engineDir, { recursive: true, force: true });
  await Promise.all(targetTriples().map(prepare));
  const here = path.join(engineDir, process.arch === "arm64" ? "aarch64" : "x86_64", program);
  const { stdout, stderr } = await execFile(here, ["--version"]);
  console.log(`${stdout}${stderr}`.split("\n").find((line) => line.startsWith("version")));
} else {
  console.log("local AI engine skipped (set CLAAKECODE_BUNDLE_PRIME=1 to bundle it)");
}

async function prepare(triple) {
  const [name, sha256] = ARCHIVES[triple] ?? [];
  if (!name) return console.log(`no local AI engine for ${triple}`);
  const unpacked = await fs.mkdtemp(path.join(os.tmpdir(), "claakecode-engine-"));
  await downloadAndUnpack(`https://github.com/ggml-org/llama.cpp/releases/download/${BUILD}/llama-${BUILD}-bin-${name}`, sha256, unpacked);
  const from = name.endsWith(".zip") ? unpacked : path.join(unpacked, `llama-${BUILD}`);
  // Named as `std::env::consts::ARCH`.
  const to = path.join(engineDir, triple.split("-")[0]);
  await fs.mkdir(to, { recursive: true });
  const files = (await fs.readdir(from)).filter((file) => NEEDED[process.platform].test(file)).map((file) => path.join(from, file));
  files.push(...RUNTIME[process.platform], path.join(projectRoot, "scripts", "engine", "LICENSE"));
  // Copying follows the links: the bundlers do not all keep them.
  for (const file of files) await fs.copyFile(file, path.join(to, path.basename(file)));
  await fs.rm(unpacked, { recursive: true, force: true });
  console.log(`prepared ${path.relative(projectRoot, to)} (${files.length} files)`);
}

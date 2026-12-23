// Bundles the Python of the Taff commands: a pinned python-build-standalone release and the locked packages of
// scripts/python/requirements.txt, SHA-256 verified, in one archive that the app unpacks (bundled_python.rs).
// macOS: one tree for both processors.
//
// Opt-in, like the RLM engine: CLAAKECODE_BUNDLE_PRIME=1 (release CI) or --force.
import { execFile as execFileCallback } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, promises as fs } from "node:fs";
import os from "node:os";
import path from "node:path";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { constants, createZstdCompress } from "node:zlib";
import { TAR, downloadAndUnpack, ensureUv, outputPath, targetTriples } from "./prepare-prime-sidecar.mjs";

const execFile = promisify(execFileCallback);

const PYTHON = "3.13.18";
const RELEASE = "20261215";
const SHA256 = {
  "aarch64-apple-darwin": "d48c41b0e03bb060c3a87e18b00e4b1947671fb0286fa6c9066e1637f40c82c8",
  "x86_64-apple-darwin": "f42a1c210e73a27dcbecb5bafc0ef6733b5d9f2606c73fc714ecef3e3428cfc0",
  "x86_64-unknown-linux-gnu": "ff74eb4cbfedf13968cb04545b4626bbcd1c05bf976f7dbaa625cb5143ef44b7",
  "aarch64-unknown-linux-gnu": "6ba18019c976442543df14609e3c8d32943a85dff417900cea3fc9290a61748d",
  "x86_64-pc-windows-msvc": "8eeb270d51cc9cd544cb6c314719f170b251859b61016ec7915494d016ef5932",
};
/** The oldest system that the packages must support. */
const OLDEST = {
  "aarch64-apple-darwin": { env: { MACOSX_DEPLOYMENT_TARGET: "11.0" } },
  "x86_64-apple-darwin": { env: { MACOSX_DEPLOYMENT_TARGET: "10.15" } },
  "x86_64-unknown-linux-gnu": { platform: "x86_64-manylinux_2_28" },
  "aarch64-unknown-linux-gnu": { platform: "aarch64-manylinux_2_28" },
};
/** Windows and tkinter (no window opens from a command), the installer of packages, headers, and tests. */
const UNUSED = [
  /^(include|share|tcl|libs|Scripts)$/,
  /^bin\/(?!python3?$|python3\.\d+$)/,
  /^lib\/(pkgconfig|libpython[^/]*|(lib)?(tcl|tk|itcl|thread)[^/]*)$/,
  /^DLLs\/(tcl|tk|_tkinter)/,
  /^(Lib|lib\/python3\.\d+)\/(ensurepip|idlelib|pydoc_data|test|tkinter|turtle\.py|turtledemo|config-3.*|lib-dynload\/_tkinter.*)$/,
  /site-packages\/(bin|pip.*|matplotlib\/mpl-data\/sample_data)$/,
  /site-packages\/.*\/tests$/,
  /site-packages\/.*\.(pyi|h|c|pxd|pyx|lib|a)$/,
];
const CHECK = `
import io, sqlite3, ssl, docx, lxml.etree, matplotlib.pyplot, openpyxl, pandas, PIL.Image, pptx, pypdf, python_calamine
matplotlib.pyplot.figure().savefig(io.BytesIO())
`;

const scriptPath = fileURLToPath(import.meta.url);
const projectRoot = path.resolve(path.dirname(scriptPath), "..");
const requirements = path.join(projectRoot, "scripts", "python", "requirements.txt");
const pythonDir = path.join(projectRoot, "src-tauri", "python");

if (process.env.CLAAKECODE_BUNDLE_PRIME === "1" || process.argv.includes("--force")) {
  await preparePython();
} else {
  console.log("bundled Python skipped (set CLAAKECODE_BUNDLE_PRIME=1 to bundle it)");
}

async function preparePython() {
  // The app unpacks an archive with a new name: the name follows everything that decides the content.
  const id = createHash("sha256").update(await fs.readFile(scriptPath)).update(await fs.readFile(requirements)).digest("hex");
  const out = path.join(pythonDir, `python-${PYTHON}-${id.slice(0, 12)}.tar.zst`);
  if (await fs.stat(out).catch(() => null)) return console.log("bundled Python already present");
  const work = await fs.mkdtemp(path.join(os.tmpdir(), "claakecode-python-"));
  const host = targetTriples().find((target) => target.startsWith(process.arch === "arm64" ? "aarch64" : "x86_64"));
  await ensureUv(host);
  const install = outputPath("uv", host);
  const [tree, otherProcessor] = await Promise.all(targetTriples().map((triple) => assemble(triple, path.join(work, triple), install)));
  if (otherProcessor) await addProcessor(tree, otherProcessor);
  await execFile(path.join(tree, process.platform === "win32" ? "python.exe" : "bin/python3"), ["-IB", "-c", CHECK], {
    env: { ...process.env, MPLBACKEND: "Agg", MPLCONFIGDIR: path.join(work, "matplotlib") },
  });
  const tarball = path.join(work, "python.tar");
  await execFile(TAR, ["-cf", tarball, "-C", tree, "."], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
  await fs.rm(pythonDir, { recursive: true, force: true });
  await fs.mkdir(pythonDir, { recursive: true });
  const compress = createZstdCompress({
    params: {
      [constants.ZSTD_c_compressionLevel]: 19,
      [constants.ZSTD_c_windowLog]: 26,
      [constants.ZSTD_c_enableLongDistanceMatching]: 1,
    },
  });
  await pipeline(createReadStream(tarball), compress, createWriteStream(`${out}.partial`));
  await fs.rename(`${out}.partial`, out);
  await fs.rm(work, { recursive: true, force: true });
  console.log(`prepared ${path.relative(projectRoot, out)} (${Math.round((await fs.stat(out)).size / 1048576)} MB)`);
}

/** Interpreter and packages for one target, without what no command uses. `uv`: runs on this computer. */
async function assemble(triple, dir, uv) {
  await fs.mkdir(dir, { recursive: true });
  const name = `cpython-${PYTHON}+${RELEASE}-${triple}-install_only_stripped.tar.gz`;
  const url = `https://github.com/astral-sh/python-build-standalone/releases/download/${RELEASE}/${encodeURIComponent(name)}`;
  await downloadAndUnpack(url, SHA256[triple], dir);
  const tree = path.join(dir, "python");
  const minor = PYTHON.split(".").slice(0, 2).join(".");
  const packages = path.join(tree, triple.includes("windows") ? "Lib" : `lib/python${minor}`, "site-packages");
  await execFile(
    uv,
    ["pip", "install", "--quiet", "--require-hashes", "--only-binary", ":all:", "--python-version", minor,
      "--python-platform", OLDEST[triple]?.platform ?? triple, "--target", packages, "--requirements", requirements],
    { env: { ...process.env, ...OLDEST[triple]?.env } },
  );
  for (const entry of await fs.readdir(tree, { recursive: true })) {
    if (UNUSED.some((pattern) => pattern.test(entry.split(path.sep).join("/")))) {
      await fs.rm(path.join(tree, entry), { recursive: true, force: true });
    }
  }
  // As on the other systems. Without it, Windows opens its store on `python3`.
  if (triple.includes("windows")) await fs.copyFile(path.join(tree, "python.exe"), path.join(tree, "python3.exe"));
  return tree;
}

/** Joins the compiled files of two macOS trees; every other file is the same. */
async function addProcessor(tree, other) {
  for (const entry of await fs.readdir(tree, { recursive: true })) {
    const file = path.join(tree, entry);
    const stat = await fs.lstat(file);
    if (!stat.isFile() || !/^(cffaedfe|cafebabe)/.test((await fs.readFile(file)).subarray(0, 4).toString("hex"))) continue;
    const processors = async () => (await execFile("lipo", ["-archs", file])).stdout.trim().split(" ").length;
    if (await processors() === 1) await execFile("lipo", ["-create", file, path.join(other, entry), "-output", file]);
    if (await processors() !== 2) throw new Error(`${entry} does not run on both processors`);
    await fs.chmod(file, stat.mode);
  }
}

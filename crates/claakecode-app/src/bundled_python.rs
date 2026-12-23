//! The Python shipped with the app, for the commands of a Taff project. Most people have none, and on a new Mac
//! `python3` only offers to install developer tools.

use anyhow::{Context, Result};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// In the data directory of the app: one folder per version.
pub(crate) const FOLDER: &str = "python";
const ARCHIVE_SUFFIX: &str = ".tar.zst";

/// `python-<id>.tar.zst`, in the resources of the app: the id changes with the content. A development build has
/// none, and its commands use the Python of the computer.
static ARCHIVE: OnceLock<PathBuf> = OnceLock::new();
static INSTALLED: OnceLock<Option<BundledPython>> = OnceLock::new();

/// Loads every compiled library once, and makes matplotlib list the fonts of the computer.
const LOAD: &str = "import io, docx, lxml.etree, matplotlib.pyplot, openpyxl, pandas, PIL.Image, pptx\n\
    matplotlib.pyplot.figure().savefig(io.BytesIO())";

#[derive(Debug)]
pub struct BundledPython {
    home: PathBuf,
}

/// At startup.
pub fn set_resources(resources: &Path) {
    let files = std::fs::read_dir(resources.join("python")).into_iter().flatten().flatten().map(|entry| entry.path());
    if let Some(archive) = files.into_iter().find(|path| path.to_string_lossy().ends_with(ARCHIVE_SUFFIX)) {
        let _ = ARCHIVE.set(archive);
    }
}

/// Unpacks it after an installation or an update of the app, which takes a few seconds.
fn install() -> Option<&'static BundledPython> {
    let unpacked = || {
        let folder = crate::sensitive::real_data_dir()?.join(FOLDER);
        unpack(ARCHIVE.get()?, &folder)
            .map_err(|err| tracing::warn!(error = format!("{err:#}"), "the bundled Python could not be installed"))
            .ok()
    };
    INSTALLED.get_or_init(unpacked).as_ref()
}

/// Same, without installing it.
pub(crate) fn installed() -> Option<&'static BundledPython> {
    INSTALLED.get()?.as_ref()
}

/// Installs it and loads its libraries once. Started when Taff opens, to be over before the first command.
pub fn prepare() -> Option<&'static BundledPython> {
    static LOADED: OnceLock<()> = OnceLock::new();
    let python = install()?;
    LOADED.get_or_init(|| python.load_once());
    Some(python)
}

/// For a shell command of this workspace. `None` in Claake Code.
pub(crate) async fn for_shell(workspace: &Path) -> Option<&'static BundledPython> {
    in_taff(workspace, install).await
}

/// For Python code of this workspace, which has a time limit: the libraries are loaded before. `None` in Claake Code.
pub(crate) async fn for_code(workspace: &Path) -> Option<&'static BundledPython> {
    in_taff(workspace, prepare).await
}

async fn in_taff(
    workspace: &Path,
    find: fn() -> Option<&'static BundledPython>,
) -> Option<&'static BundledPython> {
    crate::space_policy::space_policy(workspace)?;
    tokio::task::spawn_blocking(find).await.ok().flatten()
}

fn unpack(archive: &Path, folder: &Path) -> Result<BundledPython> {
    let name = archive.file_name().context("the archive has no name")?.to_string_lossy();
    let home = folder.join(name.trim_end_matches(ARCHIVE_SUFFIX));
    if !home.is_dir() {
        // The folder gets its name at the end: after an interruption, the installation starts again.
        let partial = folder.join("unpacking");
        let older: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        for path in older {
            let _ = std::fs::remove_dir_all(path);
        }
        let file = std::io::BufReader::new(std::fs::File::open(archive)?);
        let content = ruzstd::decoding::StreamingDecoder::new(file).context("unreadable archive")?;
        tar::Archive::new(content).unpack(&partial)?;
        std::fs::rename(&partial, &home)?;
    }
    Ok(BundledPython { home })
}

impl BundledPython {
    pub(crate) fn program(&self) -> PathBuf {
        self.home.join(if cfg!(windows) { "python.exe" } else { "bin/python3" })
    }

    /// Empty values undo the settings of another Python of the computer.
    pub(crate) fn env(&self) -> Vec<(&'static str, OsString)> {
        vec![
            ("PYTHONHOME", "".into()),
            ("PYTHONPATH", "".into()),
            ("PYTHONNOUSERSITE", "1".into()),
            ("PYTHONDONTWRITEBYTECODE", "1".into()),
            ("PYTHONUTF8", "1".into()),
            ("MPLBACKEND", "Agg".into()),
            ("MPLCONFIGDIR", self.fonts().into()),
        ]
    }

    /// The shell command, with this Python first. Written inside the command, because a login shell puts the
    /// folders of the system back in front.
    pub(crate) fn first_in(&self, command: &str) -> String {
        let program = self.program();
        let folder = program.parent().unwrap_or(&self.home).display().to_string();
        #[cfg(windows)]
        return format!("$env:PATH = '{};' + $env:PATH\n{command}", folder.replace('\'', "''"));
        #[cfg(not(windows))]
        format!("export PATH='{}':\"$PATH\"\n{command}", folder.replace('\'', r"'\''"))
    }

    /// The list of fonts of matplotlib.
    fn fonts(&self) -> PathBuf {
        self.home.join("matplotlib")
    }

    /// matplotlib only reads its list of fonts from a folder it can write to, and takes seconds to make a new one.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(crate) fn copy_fonts(&self, to: &Path) {
        if to.exists() || std::fs::create_dir(to).is_err() {
            return;
        }
        for entry in std::fs::read_dir(self.fonts()).into_iter().flatten().flatten() {
            let _ = std::fs::copy(entry.path(), to.join(entry.file_name()));
        }
    }

    /// macOS checks each new program file the first time it runs: 50 seconds for these libraries on an Intel Mac,
    /// more than the time limit of a command.
    fn load_once(&self) {
        let loaded = self.home.join("loaded");
        if loaded.exists() {
            return;
        }
        let run = |args: &[&str]| {
            let mut command = Command::new(self.program());
            command.args(args).envs(self.env()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(crate::python::CREATE_NO_WINDOW);
            }
            command.status().is_ok_and(|status| status.success())
        };
        let compiled = run(&["-m", "compileall", "-q", "-j", "0", &self.home.display().to_string()]);
        if run(&["-c", LOAD]) && compiled {
            let _ = std::fs::write(loaded, "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("claakecode l'app {}", uuid::Uuid::new_v4()))
    }

    /// An archive whose `python3` only prints its version.
    fn archive(dir: &Path, version: &str) -> PathBuf {
        let mut content = tar::Builder::new(Vec::new());
        let script = format!("#!/bin/sh\necho {version}\n");
        let mut header = tar::Header::new_gnu();
        header.set_size(script.len() as u64);
        header.set_mode(0o755);
        content.append_data(&mut header, "bin/python3", script.as_bytes()).unwrap();
        let bytes = ruzstd::encoding::compress_to_vec(
            &content.into_inner().unwrap()[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        let path = dir.join(format!("python-{version}{ARCHIVE_SUFFIX}"));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn an_update_replaces_the_older_version_and_an_interrupted_one_starts_again() {
        let base = temp();
        let folder = base.join(FOLDER);
        std::fs::create_dir_all(folder.join("unpacking/bin")).unwrap();
        std::fs::write(folder.join("unpacking/bin/half"), "").unwrap();
        let first = archive(&base, "1");
        let python = unpack(&first, &folder).unwrap();
        assert_eq!(python.home, folder.join("python-1"));
        assert!(!python.home.join("bin/half").exists());

        // Once is enough: the archive is not read again.
        std::fs::remove_file(&first).unwrap();
        unpack(&first, &folder).unwrap();

        unpack(&archive(&base, "2"), &folder).unwrap();
        let names: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["python-2"]);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_login_shell_finds_the_shipped_python_before_the_one_of_the_system() {
        let base = temp();
        std::fs::create_dir_all(&base).unwrap();
        let python = unpack(&archive(&base, "shipped"), &base.join(FOLDER)).unwrap();
        let output = Command::new("/bin/bash").args(["-lc", &python.first_in("python3 --version")]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), "shipped\n");
        std::fs::remove_dir_all(base).unwrap();
    }

    /// The archive made by `node scripts/prepare-python.mjs --force`, with the real tools in a real project.
    #[tokio::test]
    #[ignore = "needs src-tauri/python"]
    async fn a_taff_project_works_with_the_shipped_python() {
        let base = std::env::temp_dir().canonicalize().unwrap().join(format!("claakecode-python-{}", uuid::Uuid::new_v4()));
        #[cfg(unix)]
        std::env::set_var("HOME", &base);
        set_resources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri"));
        let root = claakecode_taff::spaces::root_in(&crate::sensitive::real_home().unwrap());
        let space = claakecode_taff::spaces::create(&root, "Classe de 4e", "", 1).unwrap().path;

        let started = std::time::Instant::now();
        let python = tokio::task::spawn_blocking(prepare).await.unwrap().expect("the archive is missing");
        assert!(python.home.join("loaded").exists(), "a library does not load");
        eprintln!("prepared in {:?}", started.elapsed());

        let code = r#"
import sys, time, docx, matplotlib, matplotlib.pyplot as plt, pandas as pd, pptx, pypdf
started = time.time()
notes = pd.DataFrame({"élève": ["Léa", "Tom"], "note": [12, 15.5]})
notes.to_excel("Creations/notes.xlsx", index=False)
assert pd.read_excel("Creations/notes.xlsx", engine="calamine")["note"].mean() == 13.75
notes.plot.bar(x="élève", y="note")
plt.savefig("Creations/notes.png")
plt.savefig("Creations/notes.pdf")
assert len(pypdf.PdfReader("Creations/notes.pdf").pages) == 1
document = docx.Document()
document.add_picture("Creations/notes.png")
document.save("Creations/bilan.docx")
slides = pptx.Presentation()
slides.slides.add_slide(slides.slide_layouts[0]).shapes.title.text = "Bilan de la 4e"
slides.save("Creations/bilan.pptx")
print("élève", sys.prefix, matplotlib.get_cachedir(), round(time.time() - started, 1), "s")
"#;
        for _ in 0..2 {
            let result = crate::PythonTool::new(&space).run(serde_json::json!({ "code": code })).await;
            assert!(!result.is_error, "{}", result.content);
            assert!(result.content.contains("élève") && result.content.contains(FOLDER), "{}", result.content);
            eprintln!("{}", result.content);
        }
        let command = "python3 -c \"import sys; print(sys.prefix)\"";
        let result = crate::BashTool::new(&space).run(serde_json::json!({ "command": command })).await;
        assert!(result.content.contains("python-3."), "{}", result.content);

        std::fs::remove_dir_all(&space).unwrap();
        #[cfg(unix)]
        std::fs::remove_dir_all(&base).unwrap();
    }
}

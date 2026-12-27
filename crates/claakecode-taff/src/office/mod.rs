//! Reading and creating Word, Excel, PDF and CSV files without any other program installed.
//!
//! Reading works anywhere in the space. Writing only happens in `Creations/`, and never replaces
//! a file unless the request says so.

mod edit;
mod pdf;
mod read;
mod sheet_edit;
mod slides;
mod write;

pub use edit::{edit_document, EditRequest, Edited};
pub use read::pdf_texts;
pub(crate) use read::push_entity;

use std::fs;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;

use crate::spaces::{real_path, CREATIONS_DIR, DOCUMENTS_DIR};

/// Line of the Taff system prompt about these tools.
pub const PROMPT: &str = "For Word, Excel, PowerPoint, PDF and CSV files, use `read_document` to read them and `create_document` \
to make .docx, .xlsx, .pptx, .pdf and .csv files: prefer them to code. `edit_document` changes a file that exists and keeps \
its layout: use it to fill a template or to correct a document, rather than making a new one. A creation is replaced only when the user asked to \
change it (`replace`); otherwise pick a new name. Its earlier versions are kept: `restore_document` goes back to one.";

const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
/// Everything a zip file may unpack to. Protects against zip bombs.
const MAX_UNPACKED_BYTES: u64 = 100 * 1024 * 1024;
/// Most documents named to the model.
const MAX_NAMES: usize = 50;
/// Largest answer of `read_document`, in characters.
const MAX_OUTPUT_CHARS: usize = 20_000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadRequest {
    pub path: String,
    /// First page, sheet or slide to read (1-based).
    pub from: Option<usize>,
    /// Last page, sheet or slide to read (1-based).
    pub to: Option<usize>,
    /// First row (sheet, CSV) or line (page, slide) to read in the first page, sheet or slide read (1-based).
    pub first_row: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    /// File name in `Creations/` with its extension: .docx, .xlsx, .pptx, .pdf or .csv.
    pub path: String,
    #[serde(default)]
    pub replace: bool,
    pub title: Option<String>,
    /// Content of a Word or PDF document.
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// Content of an Excel workbook or CSV file (CSV keeps the first sheet).
    #[serde(default)]
    pub sheets: Vec<Sheet>,
    /// Content of a presentation. `title` and `subtitle` make its first slide.
    #[serde(default)]
    pub slides: Vec<Slide>,
    pub subtitle: Option<String>,
    /// Main colour of a presentation, such as `2F5D50`.
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    pub title: String,
    /// Under the title. A slide with only a title opens a part.
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// Second column.
    #[serde(default)]
    pub right: Vec<Block>,
    /// Picture of the project, next to the text or alone.
    pub image: Option<String>,
    /// What the speaker says.
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Block {
    Heading {
        text: String,
        #[serde(default = "first_level")]
        level: u8,
    },
    #[serde(alias = "text")]
    Paragraph {
        text: Text,
    },
    Bullets {
        items: Vec<Text>,
    },
    Numbered {
        items: Vec<Text>,
    },
    Table {
        #[serde(default)]
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    PageBreak,
}

fn first_level() -> u8 {
    1
}

/// Plain text, or pieces of text with their own bold and italic.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Text {
    Plain(String),
    Runs(Vec<Run>),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
}

/// In French a space goes before `: ; ! ?` and inside `« »`: it must not end a line.
fn tie_signs(text: &str) -> String {
    let mut tied = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let sign = matches!(chars.peek(), Some(':' | ';' | '!' | '?' | '»' | '€' | '%'));
        tied.push(if c == ' ' && (sign || tied.ends_with('«')) {
            '\u{a0}'
        } else {
            c
        });
    }
    tied
}

impl Text {
    fn runs(&self) -> Vec<Run> {
        match self {
            Text::Plain(text) => vec![Run {
                text: text.clone(),
                bold: false,
                italic: false,
            }],
            Text::Runs(runs) => runs
                .iter()
                .map(|run| Run {
                    text: run.text.clone(),
                    bold: run.bold,
                    italic: run.italic,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    pub name: String,
    #[serde(default)]
    pub header: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<Cell>>,
    /// Column widths in characters.
    #[serde(default)]
    pub widths: Vec<f64>,
    /// Number format of each column, for example `0.00`, `#,##0 €` or `dd/mm/yyyy`.
    #[serde(default)]
    pub formats: Vec<Option<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Empty(()),
    Bool(bool),
    Number(f64),
    Text(String),
    Formula(FormulaCell),
    Date(DateCell),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaCell {
    pub formula: String,
    /// Value you worked out, shown by viewers that do not calculate (Preview, phones).
    pub result: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateCell {
    /// ISO date, `2025-01-31`.
    pub date: String,
}

/// Text of a document, cut to a size the conversation can hold.
pub fn read_document(space: &Path, request: &ReadRequest) -> Result<String> {
    let space = real_path(space);
    let path = resolve_inside(&space, Path::new(&request.path))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let metadata = fs::metadata(&path).with_context(|| {
        format!("The file {name} was not found. Check the name in Documents or Creations.")
    })?;
    if !metadata.is_file() {
        bail!("{name} is a folder, not a document.");
    }
    if metadata.len() > MAX_FILE_BYTES {
        bail!(
            "{name} is too large to read ({} MB). Ask the user for a smaller file.",
            metadata.len() >> 20
        );
    }
    let bytes = fs::read(&path).with_context(|| format!("The file {name} cannot be opened."))?;
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let units = read::units(&name, &extension, &bytes)?;
    Ok(read::render(&name, units, request))
}

pub struct Created {
    /// Relative to the space, such as `Creations/Rapport.docx`.
    pub path: String,
    pub replaced: bool,
    /// Things the user's request asked for that the file could not do.
    pub notes: Vec<String>,
}

pub fn create_document(space: &Path, request: &CreateRequest) -> Result<Created> {
    let space = real_path(space);
    let target = creation_target(&space, &request.path)?;
    let relative = relative_to(&space, &target);
    let extension = target
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let existed = target.exists();
    if existed && !request.replace {
        bail!(
            "{relative} already exists. Choose another name, or ask the user before replacing it (replace: true)."
        );
    }
    let empty = request.blocks.is_empty() && request.sheets.is_empty() && request.slides.is_empty();
    if empty {
        bail!("There is nothing to write yet. Give the content too: `blocks` for Word and PDF, `sheets` for Excel and CSV, `slides` for PowerPoint.");
    }
    let (bytes, notes) = content(&space, request)?;
    if request.replace {
        let temporary = target.with_extension(format!("{extension}.part"));
        fs::write(&temporary, &bytes).context("The file cannot be written.")?;
        fs::rename(&temporary, &target).context("The file cannot be replaced.")?;
    } else {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .with_context(|| format!("{relative} already exists. Choose another name."))?;
        file.write_all(&bytes)
            .context("The file cannot be written.")?;
    }
    Ok(Created {
        path: relative,
        replaced: existed,
        notes,
    })
}

/// The file itself, and the things that the request asked for but the file could not do.
pub(crate) fn content(space: &Path, request: &CreateRequest) -> Result<(Vec<u8>, Vec<String>)> {
    let extension = Path::new(&request.path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    Ok(match extension.as_str() {
        "docx" => (write::docx(request)?, Vec::new()),
        "xlsx" => (write::xlsx(request)?, Vec::new()),
        "csv" => (write::csv(request)?, Vec::new()),
        "pdf" => pdf::pdf(request)?,
        "pptx" => (slides::pptx(space, request)?, Vec::new()),
        _ => bail!("Only .docx, .xlsx, .pptx, .pdf and .csv files can be created. Pick one of these extensions."),
    })
}

/// Path of a file in its space, such as `Creations/Rapport.docx`.
fn relative_to(space: &Path, file: &Path) -> String {
    let parts = file.strip_prefix(space).unwrap_or(file).components();
    parts
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Names of the documents of a project, such as `Documents/Rapport.docx, Documents/Notes.pdf`, or
/// `None` when these folders are empty.
fn names(space: &Path, folders: &[&str]) -> Option<String> {
    let files = folders.iter().flat_map(|folder| {
        let entries = fs::read_dir(space.join(folder)).into_iter().flatten().flatten();
        entries.map(move |entry| (folder, entry.file_name().to_string_lossy().replace(char::is_control, " ")))
    });
    let mut names: Vec<String> = files
        .filter(|(_, name)| !name.starts_with('.'))
        .map(|(folder, name)| format!("{folder}/{name}"))
        .collect();
    names.sort();
    let more = if names.len() > MAX_NAMES { ", and others" } else { "" };
    names.truncate(MAX_NAMES);
    (!names.is_empty()).then(|| names.join(", ") + more)
}

/// Section of the prompt that names what the user gave: without it, a small model asks which document
/// to read. The creations are left out: each one would make the model read the conversation again.
pub fn documents_section(space: &Path) -> Option<String> {
    let names = names(space, &[DOCUMENTS_DIR])?;
    Some(format!(
        "Documents of the project: {names}. When a request may be about one of them, read it before you answer: do not ask which one it is."
    ))
}

/// Small models guess the name of a file: this gives them the real ones.
fn not_found(space: &Path) -> anyhow::Error {
    match names(space, &[DOCUMENTS_DIR, CREATIONS_DIR]) {
        Some(names) => anyhow!("This file was not found. Try again with one of these: {names}."),
        None => anyhow!("This file was not found: the project has no document."),
    }
}

/// Canonical path of an existing file that stays inside the space.
fn resolve_inside(space: &Path, requested: &Path) -> Result<PathBuf> {
    let joined = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        space.join(requested)
    };
    let path = joined.canonicalize().map_err(|_| not_found(space))?;
    if !path.starts_with(space) {
        bail!("This file is outside the project. Only files of the project can be read.");
    }
    Ok(path)
}

/// Where a new file goes: always below `Creations/`, with no way out through `..` or links.
fn creation_target(space: &Path, requested: &str) -> Result<PathBuf> {
    let requested = Path::new(requested);
    let relative = requested.strip_prefix(CREATIONS_DIR).unwrap_or(requested);
    let clean = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !clean || relative.as_os_str().is_empty() {
        bail!("Give a file name such as Rapport.docx, with no path in front of it.");
    }
    let creations = space.join(CREATIONS_DIR);
    fs::create_dir_all(&creations).context("The Creations folder cannot be made.")?;
    let creations = creations.canonicalize()?;
    if !creations.starts_with(space) {
        bail!("The Creations folder is not inside the project.");
    }
    let target = creations.join(relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).context("The folder cannot be made.")?;
        if !parent.canonicalize()?.starts_with(&creations) {
            bail!("A file can only be created in Creations.");
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests;

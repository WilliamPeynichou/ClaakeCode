//! Text of Word, Excel, PowerPoint, PDF and CSV files, split in pages, sheets or slides.

use std::io::{self, Cursor, Read};

use anyhow::{anyhow, bail, Context, Result};
use calamine::{Data, Reader as _};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use zip::ZipArchive;

use super::{ReadRequest, MAX_OUTPUT_CHARS, MAX_UNPACKED_BYTES};

const PASSWORD_MESSAGE: &str =
    "This file is protected by a password. Ask the user to remove the password and add the file again.";
const COMPOUND_FILE_MAGIC: [u8; 4] = [0xD0, 0xCF, 0x11, 0xE0];

pub struct Units {
    kind: &'static str,
    items: Vec<Unit>,
}

#[derive(Default)]
struct Unit {
    name: String,
    rows: Vec<(usize, String)>,
}

impl Unit {
    fn push(&mut self, line: String) {
        let number = self.rows.len() + 1;
        self.rows.push((number, line));
    }
}

pub fn units(name: &str, extension: &str, bytes: &[u8]) -> Result<Units> {
    match extension {
        "docx" => Ok(Units {
            kind: "Page",
            items: docx_pages(&mut open_zip(name, bytes)?)?,
        }),
        "pptx" => Ok(Units {
            kind: "Slide",
            items: pptx_slides(&mut open_zip(name, bytes)?)?,
        }),
        "xlsx" | "xlsm" | "xls" | "ods" => Ok(Units {
            kind: "Sheet",
            items: sheets(name, extension, bytes)?,
        }),
        "pdf" => Ok(Units {
            kind: "Page",
            items: pdf_pages(name, bytes)?,
        }),
        "csv" => Ok(Units {
            kind: "Sheet",
            items: vec![csv_sheet(bytes)?],
        }),
        _ => bail!("{name} cannot be read. Readable files: Word, Excel, PowerPoint, PDF and CSV."),
    }
}

pub fn render(name: &str, units: Units, request: &ReadRequest) -> String {
    let total = units.items.len();
    let kind = units.kind;
    let lower = kind.to_lowercase();
    let from = request.from.unwrap_or(1).max(1);
    let to = request.to.unwrap_or(total).min(total);
    if from > to {
        return format!("{name} has {total} {lower}(s). Ask for a number between 1 and {total}.");
    }
    let mut out = format!("{name}: {total} {lower}(s)");
    let mut used = out.chars().count();
    let mut wrote_line = false;
    for number in from..=to {
        let unit = &units.items[number - 1];
        let label = if unit.name.is_empty() {
            format!("\n\n--- {kind} {number} of {total} ---")
        } else {
            format!("\n\n--- {kind} {number} of {total}: {} ---", unit.name)
        };
        used += label.chars().count();
        out.push_str(&label);
        let first_row = if number == from {
            request.first_row.unwrap_or(1)
        } else {
            1
        };
        for (row, line) in unit.rows.iter().filter(|(row, _)| *row >= first_row) {
            used += line.chars().count() + 1;
            if used > MAX_OUTPUT_CHARS && wrote_line {
                out.push_str(&format!(
                    "\n[The text is cut here because it is long. Read the rest with from={number}, first_row={row}.]"
                ));
                return out;
            }
            wrote_line = true;
            out.push('\n');
            out.push_str(line);
        }
    }
    if to < total {
        out.push_str(&format!(
            "\n\n[{} more {lower}(s). Read them with from={}.]",
            total - to,
            to + 1
        ));
    }
    out
}

/// Opens an Office file after checking that it unpacks to a reasonable size.
pub(super) fn open_zip<'a>(name: &str, bytes: &'a [u8]) -> Result<ZipArchive<Cursor<&'a [u8]>>> {
    if bytes.starts_with(&COMPOUND_FILE_MAGIC) {
        bail!("{PASSWORD_MESSAGE}");
    }
    let damaged =
        || anyhow!("{name} is damaged or is not a real document. Ask the user for another copy.");
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| damaged())?;
    let mut unpacked = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| damaged())?;
        let mut limited = entry.take(MAX_UNPACKED_BYTES - unpacked + 1);
        unpacked += io::copy(&mut limited, &mut io::sink()).map_err(|_| damaged())?;
        if unpacked > MAX_UNPACKED_BYTES {
            bail!("{name} is far too large once opened. Ask the user for a smaller file.");
        }
    }
    Ok(archive)
}

fn entry_bytes(archive: &mut ZipArchive<Cursor<&[u8]>>, path: &str) -> Result<Vec<u8>> {
    let mut entry = archive
        .by_name(path)
        .map_err(|_| anyhow!("This document has no readable content."))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

const DAMAGED: &str = "This file is damaged.";

fn docx_pages(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<Vec<Unit>> {
    let xml = entry_bytes(archive, "word/document.xml")?;
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut pages = vec![Unit::default()];
    let mut paragraph = String::new();
    let mut prefix = String::new();
    let mut cell: Vec<String> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut tables = 0usize;
    let mut table_count = 0;
    let mut in_text = false;
    let around = archive
        .file_names()
        .filter_map(|name| Some(name.ok()?.to_string()))
        .collect::<Vec<_>>();
    for (kind, label) in [("word/header", "[Header]"), ("word/footer", "[Footer]")] {
        for part in around
            .iter()
            .filter(|name| name.starts_with(kind) && name.ends_with(".xml"))
        {
            for text in plain_paragraphs(&entry_bytes(archive, part)?, &mut 0)? {
                pages[0].push(format!("{label} {text}"));
            }
        }
    }

    // Closes the paragraph being read, in the page or in the table cell.
    macro_rules! flush {
        () => {
            let text = paragraph.trim();
            if !text.is_empty() {
                let line = format!("{prefix}{text}");
                if tables > 0 {
                    cell.push(line);
                } else {
                    pages.last_mut().expect("one page").push(line);
                }
            }
            paragraph.clear();
        };
    }
    macro_rules! next_page {
        () => {
            flush!();
            if !pages.last().expect("one page").rows.is_empty() {
                pages.push(Unit::default());
            }
        };
    }
    loop {
        match reader.read_event().context("This Word file is damaged.")? {
            Event::Start(e) => match e.local_name().as_ref() {
                "p" => prefix.clear(),
                "t" => in_text = true,
                "tbl" => {
                    tables += 1;
                    if tables == 1 {
                        table_count += 1;
                        pages
                            .last_mut()
                            .expect("one page")
                            .push(format!("[Table {table_count}]"));
                    }
                }
                _ => docx_marker(&e, &mut paragraph, &mut prefix),
            },
            Event::Empty(e) => match e.local_name().as_ref() {
                "lastRenderedPageBreak" => {
                    next_page!();
                }
                "br" if attribute(&e, "type").as_deref() == Some("page") => {
                    next_page!();
                }
                _ => docx_marker(&e, &mut paragraph, &mut prefix),
            },
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" => {
                    flush!();
                }
                "tc" if tables > 0 => {
                    row.push(cell.join(" "));
                    cell.clear();
                }
                "tr" if tables == 1 => {
                    pages.last_mut().expect("one page").push(row.join(" | "));
                    row.clear();
                }
                "tbl" => tables = tables.saturating_sub(1),
                _ => {}
            },
            Event::Text(t) if in_text => paragraph.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if in_text => push_entity(&mut paragraph, &r),
            Event::Eof => break,
            _ => {}
        }
    }
    if pages.len() > 1 && pages.last().is_some_and(|page| page.rows.is_empty()) {
        pages.pop();
    }
    Ok(pages)
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)
        .map(|a| a.value.into_owned())
}

/// Tab, line break, heading style and list marker of a Word paragraph.
fn docx_marker(e: &BytesStart, paragraph: &mut String, prefix: &mut String) {
    match e.local_name().as_ref() {
        "tab" => paragraph.push('\t'),
        "br" | "cr" => paragraph.push('\n'),
        "numPr" => *prefix = "- ".into(),
        "pStyle" => {
            let style = attribute(e, "val").unwrap_or_default().to_lowercase();
            let level = style
                .strip_prefix("heading")
                .or_else(|| style.strip_prefix("titre"))
                .map(|rest| rest.parse::<usize>().unwrap_or(1).clamp(1, 6));
            if style == "title" || style == "titre" {
                *prefix = "# ".into();
            } else if let Some(level) = level {
                *prefix = format!("{} ", "#".repeat(level));
            } else if style.starts_with("list") && prefix.is_empty() {
                *prefix = "- ".into();
            }
        }
        _ => {}
    }
}

pub(crate) fn push_entity(text: &mut String, entity: &quick_xml::events::BytesRef) {
    if let Ok(Some(c)) = entity.resolve_char_ref() {
        text.push(c);
    } else if let Some(s) = quick_xml::escape::resolve_predefined_entity(&entity.xml10_content()) {
        text.push_str(s);
    }
}

fn pptx_slides(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Result<Vec<Unit>> {
    let relations = pptx_relations(archive, "ppt/presentation.xml")?;
    let paths = slide_paths(&entry_bytes(archive, "ppt/presentation.xml")?, &relations)?;
    let mut tables = 0;
    let mut slides = Vec::new();
    for path in paths {
        let mut slide = Unit::default();
        for text in plain_paragraphs(&entry_bytes(archive, &path)?, &mut tables)? {
            slide.push(text);
        }
        let relations = pptx_relations(archive, &path)?;
        if let Some(notes) = relations.iter().find(|r| r.kind.ends_with("/notesSlide")) {
            let texts = plain_paragraphs(&entry_bytes(archive, &notes.path)?, &mut 0)?;
            // The page of notes repeats the number of the slide.
            for text in texts.iter().filter(|text| text.parse::<usize>().is_err()) {
                slide.push(format!("[Notes] {text}"));
            }
        }
        slides.push(slide);
    }
    if slides.is_empty() {
        bail!("This presentation has no slides.");
    }
    Ok(slides)
}

/// The slides in the order of the presentation: the number in the name of a file is not their place once the user has
/// moved them.
pub(super) fn slide_paths(presentation: &[u8], relations: &[Relation]) -> Result<Vec<String>> {
    let mut reader = Reader::from_reader(presentation);
    let mut paths = Vec::new();
    loop {
        match reader.read_event().context(DAMAGED)? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "sldId" => {
                let mut attributes = e.attributes().flatten();
                let id = attributes
                    .find(|a| a.key.local_name().as_ref() == "id" && a.key.prefix().is_some());
                let id = id.map(|a| a.value.to_string());
                paths.extend(
                    relations
                        .iter()
                        .filter(|r| Some(&r.id) == id.as_ref())
                        .map(|r| r.path.clone()),
                );
            }
            Event::Eof => return Ok(paths),
            _ => {}
        }
    }
}

pub(super) struct Relation {
    pub id: String,
    pub kind: String,
    /// Full path in the file.
    pub path: String,
}

fn pptx_relations(archive: &mut ZipArchive<Cursor<&[u8]>>, part: &str) -> Result<Vec<Relation>> {
    let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
    match entry_bytes(archive, &format!("{folder}/_rels/{name}.rels")) {
        Ok(xml) => relations(folder, &xml),
        Err(_) => Ok(Vec::new()),
    }
}

/// Links of a part of this folder to the others.
pub(super) fn relations(folder: &str, xml: &[u8]) -> Result<Vec<Relation>> {
    let mut reader = Reader::from_reader(xml);
    let mut relations = Vec::new();
    loop {
        match reader.read_event().context(DAMAGED)? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "Relationship" => {
                let value = |key: &str| {
                    let found = e.attributes().flatten().find(|a| a.key.as_ref() == key);
                    found.map(|a| a.value.to_string()).unwrap_or_default()
                };
                let target = value("Target");
                // Targets start from the folder of the part, or from the top of the file with a `/`.
                let mut path: Vec<&str> = if target.starts_with('/') {
                    Vec::new()
                } else {
                    folder.split('/').collect()
                };
                for step in target.split('/').filter(|step| !step.is_empty()) {
                    if step == ".." {
                        path.pop();
                    } else {
                        path.push(step);
                    }
                }
                relations.push(Relation {
                    id: value("Id"),
                    kind: value("Type"),
                    path: path.join("/"),
                });
            }
            Event::Eof => return Ok(relations),
            _ => {}
        }
    }
}

/// Paragraphs of a slide, or of the top or the bottom of the pages in Word. The rows of a table are lines, under its number.
fn plain_paragraphs(xml: &[u8], tables: &mut usize) -> Result<Vec<String>> {
    let mut reader = Reader::from_reader(xml);
    let mut paragraphs = Vec::new();
    let mut paragraph = String::new();
    let mut row: Option<Vec<String>> = None;
    let mut cell: Vec<String> = Vec::new();
    let mut in_text = false;
    loop {
        match reader.read_event().context(DAMAGED)? {
            Event::Start(e) => match e.local_name().as_ref() {
                "t" => in_text = true,
                "tr" => row = Some(Vec::new()),
                "tbl" => {
                    *tables += 1;
                    paragraphs.push(format!("[Table {tables}]"));
                }
                _ => {}
            },
            Event::Empty(e) if matches!(e.local_name().as_ref(), "br" | "tab") => {
                paragraph.push(' ')
            }
            Event::End(e) => match (e.local_name().as_ref(), &mut row) {
                ("t", _) => in_text = false,
                ("p", _) => {
                    let text = paragraph.trim().to_string();
                    paragraph.clear();
                    if !text.is_empty() {
                        if row.is_some() {
                            cell.push(text)
                        } else {
                            paragraphs.push(text)
                        }
                    }
                }
                ("tc", Some(row)) => row.push(std::mem::take(&mut cell).join(" ")),
                ("tr", _) => paragraphs.extend(row.take().map(|row| row.join(" | "))),
                _ => {}
            },
            Event::Text(t) if in_text => paragraph.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if in_text => push_entity(&mut paragraph, &r),
            Event::Eof => return Ok(paragraphs),
            _ => {}
        }
    }
}

fn sheets(name: &str, extension: &str, bytes: &[u8]) -> Result<Vec<Unit>> {
    if extension != "xls" {
        open_zip(name, bytes)?;
    }
    let locked =
        || anyhow!("{name} cannot be opened. It may be protected by a password or damaged.");
    let mut book =
        calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| locked())?;
    let mut units = Vec::new();
    for sheet in book.sheet_names() {
        let range = book.worksheet_range(&sheet).map_err(|_| locked())?;
        let formulas = book.worksheet_formula(&sheet).ok();
        let mut unit = Unit {
            name: sheet,
            rows: Vec::new(),
        };
        let (first_row, first_col) = range.start().unwrap_or((0, 0));
        for (offset, cells) in range.rows().enumerate() {
            let row = first_row as usize + offset;
            let mut line: Vec<String> = cells
                .iter()
                .enumerate()
                .map(|(col, data)| {
                    let position = (row as u32, first_col + col as u32);
                    let formula = formulas.as_ref().and_then(|f| f.get_value(position));
                    cell_text(data, formula)
                })
                .collect();
            while line.last().is_some_and(String::is_empty) {
                line.pop();
            }
            if !line.is_empty() {
                let padding = "\t".repeat(first_col as usize);
                unit.rows.push((
                    row + 1,
                    format!("{}\t{padding}{}", row + 1, line.join("\t")),
                ));
            }
        }
        units.push(unit);
    }
    Ok(units)
}

fn cell_text(data: &Data, formula: Option<&String>) -> String {
    let value = match data {
        Data::Empty => String::new(),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => {
            s.replace(['\t', '\n', '\r'], " ")
        }
        Data::Float(f) => f.to_string(),
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(d) => d.as_datetime().map_or_else(String::new, |d| {
            let text = d.to_string();
            text.strip_suffix(" 00:00:00")
                .map_or(text.clone(), str::to_string)
        }),
        Data::Error(e) => format!("#{e:?}"),
    };
    match formula {
        Some(formula) if !formula.is_empty() => {
            if value.is_empty() || value == "0" {
                format!("={formula}")
            } else {
                format!("={formula} -> {value}")
            }
        }
        _ => value,
    }
}

/// Text of each page of a PDF.
pub fn pdf_texts(name: &str, bytes: &[u8]) -> Result<Vec<String>> {
    let pages = pdf_pages(name, bytes)?;
    Ok(pages
        .into_iter()
        .map(|page| {
            page.rows
                .into_iter()
                .map(|(_, line)| line)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect())
}

fn pdf_pages(name: &str, bytes: &[u8]) -> Result<Vec<Unit>> {
    if !bytes.starts_with(b"%PDF") {
        bail!("{name} is not a real PDF. Ask the user for another copy.");
    }
    let pages = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| {
            anyhow!("{name} cannot be read. It may be protected by a password or damaged.")
        })?;
    let units: Vec<Unit> = pages
        .iter()
        .map(|page| {
            let mut unit = Unit::default();
            for line in page.lines().map(str::trim).filter(|line| !line.is_empty()) {
                unit.push(line.to_string());
            }
            unit
        })
        .collect();
    if units.iter().all(|unit| unit.rows.is_empty()) {
        bail!("{name} has no text to read. It is probably a scan: tell the user you cannot read pictures of text.");
    }
    Ok(units)
}

fn csv_sheet(bytes: &[u8]) -> Result<Unit> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    // Excel in French saves CSV in Windows-1252, not UTF-8.
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    };
    let first_line = text.lines().next().unwrap_or_default();
    let delimiter = b";\t,"
        .iter()
        .copied()
        .max_by_key(|d| first_line.bytes().filter(|b| b == d).count())
        .unwrap_or(b',');
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut unit = Unit::default();
    for record in reader.records() {
        let record = record.context("This CSV file is damaged.")?;
        let fields: Vec<String> = record
            .iter()
            .map(|f| f.replace(['\t', '\n', '\r'], " "))
            .collect();
        unit.push(format!("{}\t{}", unit.rows.len() + 1, fields.join("\t")));
    }
    Ok(unit)
}

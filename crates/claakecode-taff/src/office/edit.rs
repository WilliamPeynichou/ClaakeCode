//! Changes in an existing Word, PowerPoint or Excel file. Only the XML around each change is rewritten: the styles, the
//! pictures, the headers, the charts and all that this app knows nothing about stay as they were.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use serde::Deserialize;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::read::{open_zip, push_entity, relations, slide_paths};
use super::{
    creation_target, relative_to, resolve_inside, sheet_edit, tie_signs, Cell, MAX_FILE_BYTES,
};
use crate::spaces::{real_path, CREATIONS_DIR};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditRequest {
    pub path: String,
    /// Name of the result in `Creations/`. Without it, a creation is changed in place and a document gets a copy.
    pub save_as: Option<String>,
    pub changes: Vec<Change>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Everywhere in the file, headers and footers included. The other lines of `by` become paragraphs
    /// after the first one.
    Replace {
        find: String,
        #[serde(alias = "text")]
        by: String,
    },
    /// New paragraphs, with the look of the paragraph `like`, or else of `after`.
    Insert {
        after: String,
        texts: Vec<String>,
        like: Option<String>,
    },
    /// The paragraph that holds this text.
    Remove { text: String },
    Cell {
        table: usize,
        row: usize,
        column: usize,
        text: String,
    },
    /// New rows in a table, with the look of the row `after`.
    Rows {
        table: usize,
        after: usize,
        rows: Vec<Vec<String>>,
    },
    /// Cells of a sheet, such as `B2`.
    Set {
        sheet: String,
        cells: BTreeMap<String, Cell>,
    },
    /// New rows under the last one of a sheet, with its look.
    Append { sheet: String, rows: Vec<Vec<Cell>> },
}

pub struct Edited {
    /// Relative to the space, such as `Creations/Courrier.docx`.
    pub path: String,
    /// What each change did.
    pub done: Vec<String>,
}

/// All the changes, or none when one of them cannot be made.
pub fn edit_document(space: &Path, request: &EditRequest) -> Result<Edited> {
    let space = real_path(space);
    let source = resolve_inside(&space, Path::new(&request.path))?;
    let name = source
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if fs::metadata(&source)?.len() > MAX_FILE_BYTES {
        bail!("{name} is too large to change.");
    }
    let in_place = request.save_as.is_none() && source.starts_with(space.join(CREATIONS_DIR));
    let target = if in_place {
        source.clone()
    } else {
        creation_target(&space, request.save_as.as_deref().unwrap_or(&name))?
    };
    let path = relative_to(&space, &target);
    if !in_place && target.exists() {
        bail!("{path} already exists. Change that file, or choose another name with save_as.");
    }
    let extension = |path: &Path| {
        path.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    };
    if extension(&source) != extension(&target) {
        bail!(
            "The result keeps the type of the file: .{}.",
            extension(&source)
        );
    }
    let mut file = Package::read(&name, &fs::read(&source)?)?;
    let mut done = Vec::new();
    for (index, change) in request.changes.iter().enumerate() {
        let result = match extension(&source).as_str() {
            "docx" | "docm" | "pptx" | "pptm" => change_text(&mut file, change),
            "xlsx" | "xlsm" => sheet_edit::change(&mut file, change),
            _ => {
                bail!("Only Word, PowerPoint and Excel files (.docx, .pptx, .xlsx) can be changed.")
            }
        };
        done.push(
            result.with_context(|| format!("Nothing was changed: change {} failed", index + 1))?,
        );
    }
    let temporary = target.with_extension(format!("{}.part", extension(&target)));
    fs::write(&temporary, file.write()?).context("The file cannot be written.")?;
    fs::rename(&temporary, &target).context("The file cannot be replaced.")?;
    Ok(Edited { path, done })
}

/// The parts of an Office file, in their order.
pub(super) struct Package {
    parts: Vec<(String, Vec<u8>)>,
}

impl Package {
    fn read(name: &str, bytes: &[u8]) -> Result<Package> {
        let mut archive = open_zip(name, bytes)?;
        let mut parts = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            if entry.is_dir() {
                continue;
            }
            let mut content = Vec::new();
            entry.read_to_end(&mut content)?;
            parts.push((entry.name()?.to_string(), content));
        }
        Ok(Package { parts })
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in &self.parts {
            zip.start_file(name.as_str(), SimpleFileOptions::default())?;
            zip.write_all(content)?;
        }
        Ok(zip.finish()?.into_inner())
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(|(name, _)| name.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.names().any(|part| part == name)
    }

    pub fn xml(&self, name: &str) -> Result<Xml> {
        let part = self.parts.iter().find(|(part, _)| part == name);
        Xml::read(
            &part
                .with_context(|| format!("the part {name} is missing"))?
                .1,
        )
    }

    pub fn put(&mut self, name: &str, xml: &Xml) -> Result<()> {
        let content = xml.write()?;
        if let Some(part) = self.parts.iter_mut().find(|(part, _)| part == name) {
            part.1 = content;
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.parts.retain(|(part, _)| part != name);
    }

    /// Links of a part to the others: id, kind and full path.
    pub fn relations(&self, part: &str) -> Result<Vec<super::read::Relation>> {
        let (folder, name) = part.rsplit_once('/').unwrap_or(("", part));
        let path = format!("{folder}/_rels/{name}.rels");
        let bytes = self.parts.iter().find(|(part, _)| *part == path);
        bytes.map_or_else(|| Ok(Vec::new()), |(_, bytes)| relations(folder, bytes))
    }
}

/// An XML part as the list of what it holds, written back as it was read. A text has one event only.
pub(super) struct Xml {
    pub events: Vec<Event<'static>>,
}

impl Xml {
    fn read(bytes: &[u8]) -> Result<Xml> {
        const DAMAGED: &str = "This file is damaged.";
        let mut reader = Reader::from_reader(bytes);
        let mut events = Vec::new();
        let mut text: Option<String> = None;
        loop {
            let event = reader.read_event().context(DAMAGED)?;
            match (&event, &mut text) {
                (Event::Eof, _) => return Ok(Xml { events }),
                (Event::Text(part), Some(text)) => text.push_str(&part.xml10_content()),
                (Event::GeneralRef(part), Some(text)) => push_entity(text, part),
                (Event::Start(e), None) if e.local_name().as_ref() == "t" => {
                    text = Some(String::new());
                    events.push(event.into_owned());
                }
                (Event::End(_), Some(joined)) => {
                    events.push(Event::Text(BytesText::new(joined).into_owned()));
                    text = None;
                    events.push(event.into_owned());
                }
                _ => events.push(event.into_owned()),
            }
        }
    }

    fn write(&self) -> Result<Vec<u8>> {
        let mut writer = Writer::new(Vec::new());
        for event in &self.events {
            writer.write_event(event.borrow())?;
        }
        Ok(writer.into_inner())
    }

    /// Event that closes the element opened at `start`.
    pub fn end_of(&self, start: usize) -> usize {
        let mut depth = 0;
        for (index, event) in self.events.iter().enumerate().skip(start) {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return index;
            }
        }
        self.events.len() - 1
    }

    /// Elements with this name between two events, those inside another one of the same name left out.
    pub fn elements(&self, name: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut index = from;
        while index < to {
            if opens(&self.events[index], name) {
                let end = self.end_of(index);
                found.push((index, end));
                index = end;
            }
            index += 1;
        }
        found
    }
}

/// True for `<x:name>` and `<x:name/>`.
pub(super) fn opens(event: &Event, name: &str) -> bool {
    matches!(event, Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == name)
}

pub(super) fn attribute(event: &Event, name: &str) -> Option<String> {
    match event {
        Event::Start(e) | Event::Empty(e) => e
            .attributes()
            .flatten()
            .find(|a| a.key.as_ref() == name)
            .map(|a| a.value.to_string()),
        _ => None,
    }
}

/// The same element with another value for one attribute, or without it.
pub(super) fn with_attribute(event: &Event, name: &str, value: Option<&str>) -> Event<'static> {
    let (Event::Start(e) | Event::Empty(e)) = event else {
        return event.clone().into_owned();
    };
    let mut new = BytesStart::new(e.name().as_ref().to_string());
    for attribute in e.attributes().flatten().filter(|a| a.key.as_ref() != name) {
        new.push_attribute(attribute);
    }
    if let Some(value) = value {
        new.push_attribute((name, value));
    }
    if matches!(event, Event::Start(_)) {
        Event::Start(new)
    } else {
        Event::Empty(new)
    }
}

/// A paragraph of Word or PowerPoint.
struct Paragraph {
    start: usize,
    end: usize,
    /// Each character of its text, with the event it comes from. A tab or a line break comes from none.
    chars: Vec<(char, Option<usize>)>,
}

/// What a person sees as the same character.
fn plain(c: char) -> char {
    match c {
        '\u{2019}' | '\u{2018}' => '\'',
        '\u{a0}' | '\u{202f}' => ' ',
        other => other,
    }
}

fn plain_text(text: &str) -> Vec<char> {
    text.chars().map(plain).collect()
}

impl Paragraph {
    /// Places of a text in this paragraph.
    fn places(&self, text: &str) -> Vec<usize> {
        let wanted = plain_text(text);
        let mut found = Vec::new();
        let mut at = 0;
        while at + wanted.len() <= self.chars.len() && !wanted.is_empty() {
            let here = &self.chars[at..at + wanted.len()];
            if here
                .iter()
                .zip(&wanted)
                .all(|((c, from), wanted)| from.is_some() && plain(*c) == *wanted)
            {
                found.push(at);
                at += wanted.len();
            } else {
                at += 1;
            }
        }
        found
    }
}

fn paragraphs(xml: &Xml, from: usize, to: usize) -> Vec<Paragraph> {
    let mut found: Vec<Paragraph> = Vec::new();
    // A text box is a paragraph inside a paragraph.
    let mut open: Vec<usize> = Vec::new();
    for index in from..to {
        let event = &xml.events[index];
        match event {
            Event::Start(e) if e.local_name().as_ref() == "p" => {
                open.push(found.len());
                found.push(Paragraph {
                    start: index,
                    end: xml.end_of(index),
                    chars: Vec::new(),
                });
            }
            Event::End(e) if e.local_name().as_ref() == "p" => {
                open.pop();
            }
            Event::Text(text) if index > 0 && opens(&xml.events[index - 1], "t") => {
                if let Some(last) = open.last() {
                    let text = quick_xml::escape::unescape(text)
                        .unwrap_or_default()
                        .into_owned();
                    found[*last]
                        .chars
                        .extend(text.chars().map(|c| (c, Some(index))));
                }
            }
            event if opens(event, "tab") || opens(event, "br") => {
                if let Some(last) = open.last() {
                    found[*last].chars.push(('\n', None));
                }
            }
            _ => {}
        }
    }
    found
}

/// Parts with text that a reader sees, in the order of `read_document`. The body comes first: "the paragraph that says…"
/// means one of its own.
fn text_parts(file: &Package) -> Result<Vec<String>> {
    const PRESENTATION: &str = "ppt/presentation.xml";
    let mut parts = match file.parts.iter().find(|(name, _)| name == PRESENTATION) {
        Some((_, presentation)) => slide_paths(presentation, &file.relations(PRESENTATION)?)?,
        None => vec!["word/document.xml".to_string()],
    };
    let around = [
        "word/header",
        "word/footer",
        "word/footnotes",
        "word/endnotes",
        "ppt/notesSlides/",
    ];
    let others = file.names().filter(|name| {
        name.ends_with(".xml") && around.iter().any(|start| name.starts_with(start))
    });
    parts.extend(others.map(String::from));
    Ok(parts)
}

/// The paragraphs of a text, without the empty ones: the look of a paragraph has its own space.
fn lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().filter(|line| !line.trim().is_empty()).map(tie_signs)
}

fn change_text(file: &mut Package, change: &Change) -> Result<String> {
    match change {
        Change::Replace { find, by } => {
            let mut by = lines(by);
            let first = by.next().unwrap_or_default();
            let others: Vec<String> = by.collect();
            let mut count = 0;
            for part in text_parts(file)? {
                let mut xml = file.xml(&part)?;
                let here = replace(&mut xml, find, &first, &others)?;
                if here > 0 {
                    file.put(&part, &xml)?;
                }
                count += here;
            }
            if count == 0 {
                bail!("\"{find}\" is not in the document. Read it again and copy the text as it is written.");
            }
            Ok(format!("\"{find}\" replaced {count} time(s)"))
        }
        Change::Insert { after, texts, like } => {
            let (part, mut xml, place) = paragraph_with(file, after)?;
            let model = match like {
                Some(like) => {
                    let (other, xml, model) = paragraph_with(file, like)?;
                    if other != part {
                        bail!("`like` and `after` must be in the same part of the document.");
                    }
                    copy_look(&xml, model.start, model.end)
                }
                None => copy_look(&xml, place.start, place.end),
            };
            let new: Vec<_> = texts.iter().flat_map(|text| lines(text)).map(|line| model.paragraph(&line)).collect();
            let count = new.len();
            xml.events.splice(place.end + 1..place.end + 1, new.concat());
            file.put(&part, &xml)?;
            Ok(format!("{count} paragraph(s) added after \"{after}\""))
        }
        Change::Remove { text } => {
            let (part, mut xml, place) = paragraph_with(file, text)?;
            let alone = matches!((&xml.events[place.start - 1], &xml.events[place.end + 1]),
                (before, Event::End(after)) if after.local_name().as_ref() != "body"
                    && !matches!(before, Event::End(e) if e.local_name().as_ref() == "p"));
            let ends_section = !xml.elements("sectPr", place.start, place.end).is_empty();
            // A cell needs a paragraph, and a section ends with one: it stays, empty.
            let left = if alone || ends_section {
                let look = xml
                    .elements("pPr", place.start, place.end)
                    .first()
                    .map(|(from, to)| xml.events[*from..=*to].to_vec());
                [
                    vec![xml.events[place.start].clone()],
                    look.unwrap_or_default(),
                    vec![xml.events[place.end].clone()],
                ]
                .concat()
            } else {
                Vec::new()
            };
            xml.events.splice(place.start..=place.end, left);
            file.put(&part, &xml)?;
            Ok(format!("the paragraph with \"{text}\" removed"))
        }
        Change::Cell {
            table,
            row,
            column,
            text,
        } => {
            let (part, mut xml, rows) = table_rows(file, *table)?;
            let (start, end) = *nth(&rows, *row, "row")?;
            let cells = xml.elements("tc", start, end);
            let cell = *nth(&cells, *column, "column")?;
            set_cell(&mut xml, cell, text);
            let (_, end) = xml.elements("tr", start, xml.events.len())[0];
            let shown = row_text(&xml, start, end);
            file.put(&part, &xml)?;
            Ok(format!("table {table}, row {row} is now: {shown}"))
        }
        Change::Rows {
            table,
            after,
            rows: texts,
        } => {
            let (part, mut xml, rows) = table_rows(file, *table)?;
            let (start, end) = *nth(&rows, *after, "row")?;
            let mut new = Vec::new();
            for texts in texts {
                let mut row = Xml {
                    events: clean_copy(&xml.events[start..=end]),
                };
                let count = row.elements("tc", 0, row.events.len()).len();
                if texts.len() > count {
                    bail!(
                        "a row of table {table} has {count} column(s), not {}.",
                        texts.len()
                    );
                }
                for column in (0..count).rev() {
                    let cell = row.elements("tc", 0, row.events.len())[column];
                    set_cell(&mut row, cell, texts.get(column).map_or("", String::as_str));
                }
                new.append(&mut row.events);
            }
            xml.events.splice(end + 1..end + 1, new);
            file.put(&part, &xml)?;
            Ok(format!(
                "{} row(s) added after row {after} of table {table}",
                texts.len()
            ))
        }
        Change::Set { .. } | Change::Append { .. } => {
            bail!("`set` and `append` are for Excel files.")
        }
    }
}

fn replace(xml: &mut Xml, find: &str, by: &str, others: &[String]) -> Result<usize> {
    let mut count = 0;
    let length = find.chars().count();
    let mut texts: BTreeMap<usize, String> = BTreeMap::new();
    let mut ends = Vec::new();
    for paragraph in paragraphs(xml, 0, xml.events.len()) {
        let places = paragraph.places(find);
        count += places.len();
        let Some(last) = places.last() else { continue };
        if !others.is_empty() {
            let after = &paragraph.chars[last + length..];
            if places.len() > 1 || after.iter().any(|(c, _)| !c.is_whitespace()) {
                bail!("a text goes on one line in the middle of a paragraph: use `insert` for new paragraphs.");
            }
            ends.push((paragraph.start, paragraph.end));
        }
        for (at, (c, from)) in paragraph.chars.iter().enumerate() {
            let Some(from) = from else { continue };
            let text = texts.entry(*from).or_default();
            // The new text takes the look of the first letter of the old one.
            if places.contains(&at) {
                text.push_str(by);
            }
            if !places
                .iter()
                .any(|place| (*place..place + length).contains(&at))
            {
                text.push(*c);
            }
        }
    }
    for (index, text) in texts {
        xml.events[index] = Event::Text(BytesText::new(&text).into_owned());
        keep_spaces(&mut xml.events[index - 1]);
    }
    // From the end, so that the places before stay right.
    ends.sort_unstable_by_key(|(_, end)| *end);
    for (start, end) in ends.into_iter().rev() {
        let look = copy_look(xml, start, end);
        let new: Vec<_> = others.iter().map(|line| look.paragraph(line)).collect();
        xml.events.splice(end + 1..end + 1, new.concat());
    }
    Ok(count)
}

/// Word forgets the spaces at both ends of a text without this.
fn keep_spaces(opening: &mut Event<'static>) {
    let is_word = matches!(opening, Event::Start(e) if e.name().as_ref() == "w:t");
    if is_word {
        *opening = with_attribute(opening, "xml:space", Some("preserve"));
    }
}

fn paragraph_with(file: &Package, text: &str) -> Result<(String, Xml, Paragraph)> {
    for part in text_parts(file)? {
        let xml = file.xml(&part)?;
        let found = paragraphs(&xml, 0, xml.events.len())
            .into_iter()
            .find(|paragraph| !paragraph.places(text).is_empty());
        if let Some(paragraph) = found {
            return Ok((part, xml, paragraph));
        }
    }
    bail!("no paragraph holds \"{text}\". Read the document again and copy a part of its text.")
}

/// Look of a paragraph and of its first letters.
struct Look {
    opening: Event<'static>,
    paragraph: Vec<Event<'static>>,
    letters: Vec<Event<'static>>,
    /// `w:` in Word, `a:` in PowerPoint.
    prefix: String,
}

fn copy_look(xml: &Xml, start: usize, end: usize) -> Look {
    let Event::Start(e) = &xml.events[start] else {
        unreachable!("a paragraph opens")
    };
    let prefix = e.name().as_ref().trim_end_matches('p').to_string();
    let own = xml.elements("pPr", start + 1, end).first().copied();
    let paragraph = own
        .map(|(from, to)| clean_copy(&xml.events[from..=to]))
        .unwrap_or_default();
    // Without letters, the look of the ones to come.
    let run = xml
        .elements("r", start + 1, end)
        .into_iter()
        .find(|(from, to)| (*from..*to).any(|index| opens(&xml.events[index], "t")));
    let in_run = run.and_then(|(from, to)| xml.elements("rPr", from, to).first().copied());
    let to_come = || {
        let mark = own.and_then(|(from, to)| xml.elements("rPr", from, to).first().copied());
        mark.or_else(|| xml.elements("endParaRPr", start + 1, end).first().copied())
    };
    let letters = if run.is_some() { in_run } else { to_come() };
    let letters = letters.map(|(from, to)| {
        xml.events[from..=to]
            .iter()
            .map(|event| renamed(event, "endParaRPr", "rPr"))
            .collect()
    });
    Look {
        opening: clean_copy(&xml.events[start..=start]).remove(0),
        paragraph,
        letters: letters.unwrap_or_default(),
        prefix,
    }
}

fn renamed(event: &Event, from: &str, to: &str) -> Event<'static> {
    let name = |name: &str| name.replace(from, to);
    match event {
        Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == from => {
            let mut new = BytesStart::new(name(e.name().as_ref()));
            new.extend_attributes(e.attributes().flatten());
            if matches!(event, Event::Start(_)) {
                Event::Start(new)
            } else {
                Event::Empty(new)
            }
        }
        Event::End(e) if e.local_name().as_ref() == from => {
            Event::End(BytesEnd::new(name(e.name().as_ref())))
        }
        other => other.clone().into_owned(),
    }
}

impl Look {
    fn paragraph(&self, text: &str) -> Vec<Event<'static>> {
        let open = |name: &str| Event::Start(BytesStart::new(format!("{}{name}", self.prefix)));
        let close = |name: &str| Event::End(BytesEnd::new(format!("{}{name}", self.prefix)));
        let mut events = vec![self.opening.clone()];
        events.extend(self.paragraph.iter().cloned());
        if !text.is_empty() {
            events.push(open("r"));
            events.extend(self.letters.iter().cloned());
            let mut opening = open("t");
            keep_spaces(&mut opening);
            events.extend([
                opening,
                Event::Text(BytesText::new(text).into_owned()),
                close("t"),
                close("r"),
            ]);
        }
        events.push(close("p"));
        events
    }
}

/// A copy may not repeat what must be unique, nor end a section or be the header of a table.
fn clean_copy(events: &[Event<'static>]) -> Vec<Event<'static>> {
    let source = Xml {
        events: events.to_vec(),
    };
    let mut copy = Vec::new();
    let mut index = 0;
    while index < events.len() {
        let event = &events[index];
        let unique = [
            "bookmarkStart",
            "bookmarkEnd",
            "commentRangeStart",
            "commentRangeEnd",
            "sectPr",
            "tblHeader",
            "extLst",
        ];
        if unique.iter().any(|name| opens(event, name)) {
            index = source.end_of(index) + 1;
            continue;
        }
        let event = with_attribute(event, "w14:paraId", None);
        copy.push(with_attribute(&event, "w14:textId", None));
        index += 1;
    }
    copy
}

/// The rows of a table of the document, counted from 1 in the order of `read_document`.
fn table_rows(file: &Package, table: usize) -> Result<(String, Xml, Vec<(usize, usize)>)> {
    let mut before = 0;
    for part in text_parts(file)? {
        let xml = file.xml(&part)?;
        let tables = xml.elements("tbl", 0, xml.events.len());
        if let Some((start, end)) = table
            .checked_sub(before + 1)
            .and_then(|index| tables.get(index))
        {
            let rows = xml.elements("tr", *start, *end);
            return Ok((part, xml, rows));
        }
        before += tables.len();
    }
    bail!("the document has {before} table(s), not {table}.")
}

fn nth<'a, T>(items: &'a [T], number: usize, what: &str) -> Result<&'a T> {
    let found = number.checked_sub(1).and_then(|index| items.get(index));
    found.with_context(|| {
        format!(
            "there is no {what} {number}: the last one is {}.",
            items.len()
        )
    })
}

/// Each line of the text is a paragraph with the look of the first one of the cell.
fn set_cell(xml: &mut Xml, (start, end): (usize, usize), text: &str) {
    let own: Vec<Paragraph> = paragraphs(xml, start, end);
    let (Some(first), Some(last)) = (own.first(), own.last()) else {
        return;
    };
    let look = copy_look(xml, first.start, first.end);
    let (from, to) = (
        first.start,
        own.iter()
            .map(|paragraph| paragraph.end)
            .max()
            .unwrap_or(last.end),
    );
    let new: Vec<Event> = tie_signs(text)
        .split('\n')
        .flat_map(|line| look.paragraph(line))
        .collect();
    xml.events.splice(from..=to, new);
}

fn row_text(xml: &Xml, start: usize, end: usize) -> String {
    let cell = |(from, to): (usize, usize)| {
        let texts = paragraphs(xml, from, to)
            .into_iter()
            .map(|p| p.chars.iter().map(|(c, _)| *c).collect::<String>());
        texts.collect::<Vec<_>>().join(" ")
    };
    xml.elements("tc", start, end)
        .into_iter()
        .map(cell)
        .collect::<Vec<_>>()
        .join(" | ")
}

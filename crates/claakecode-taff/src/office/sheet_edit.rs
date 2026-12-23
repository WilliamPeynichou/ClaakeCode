//! Changes in the cells of an Excel file. The styles, the charts and the other sheets stay as they were.

use anyhow::{bail, Context, Result};
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

use super::edit::{attribute, opens, with_attribute, Change, Package, Xml};
use super::write::contacts_an_address;
use super::Cell;

const WORKBOOK: &str = "xl/workbook.xml";
const LAST_ROW: u32 = 1_048_576;
const LAST_COLUMN: u32 = 16_384;

pub(super) fn change(file: &mut Package, change: &Change) -> Result<String> {
    let (sheet, message) = match change {
        Change::Set { sheet, cells } => {
            let part = sheet_part(file, sheet)?;
            let mut xml = file.xml(&part)?;
            for (name, value) in cells {
                let place = place(name)
                    .with_context(|| format!("\"{name}\" is not a cell: write it like B2."))?;
                let style = style_of(&xml, place)?;
                let new = cell(file, name, style, value)?;
                put(&mut xml, place, new)?;
            }
            file.put(&part, &xml)?;
            (sheet, format!("{} cell(s) written", cells.len()))
        }
        Change::Append { sheet, rows } => (sheet, append(file, sheet, rows)?),
        _ => bail!("Excel files take `set` and `append`."),
    };
    let formulas = calculate_when_opened(file)?;
    let note = if formulas {
        " The formulas calculate when the file opens in Excel; until then their results read as empty."
    } else {
        ""
    };
    Ok(format!("sheet \"{sheet}\": {message}.{note}"))
}

fn sheet_part(file: &Package, name: &str) -> Result<String> {
    let book = file.xml(WORKBOOK)?;
    let sheets: Vec<(String, String)> = book
        .events
        .iter()
        .filter(|event| opens(event, "sheet"))
        .filter_map(|event| Some((text_attribute(event, "name")?, attribute(event, "r:id")?)))
        .collect();
    let id = sheets
        .iter()
        .find(|(sheet, _)| sheet.to_lowercase() == name.trim().to_lowercase())
        .map(|(_, id)| id);
    let names = || {
        sheets
            .iter()
            .map(|(sheet, _)| sheet.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let id =
        id.with_context(|| format!("there is no sheet \"{name}\". The sheets are: {}.", names()))?;
    let relation = file
        .relations(WORKBOOK)?
        .into_iter()
        .find(|relation| relation.id == *id);
    Ok(relation
        .context("this sheet cannot be found in the file.")?
        .path)
}

fn text_attribute(event: &Event, name: &str) -> Option<String> {
    Some(
        quick_xml::escape::unescape(&attribute(event, name)?)
            .ok()?
            .into_owned(),
    )
}

/// Row and column, from 1, of a name such as `B2`.
fn place(name: &str) -> Option<(u32, u32)> {
    let name = name.replace('$', "").to_ascii_uppercase();
    let letters = name.find(|c: char| c.is_ascii_digit())?;
    let column = name[..letters].chars().try_fold(0u32, |column, c| {
        c.is_ascii_uppercase()
            .then(|| column * 26 + (c as u32 - 'A' as u32 + 1))
            .filter(|column| *column <= LAST_COLUMN)
    })?;
    let row = name[letters..].parse().ok()?;
    (column > 0 && (1..=LAST_ROW).contains(&row)).then_some((row, column))
}

fn name_of((row, mut column): (u32, u32)) -> String {
    let mut letters = String::new();
    while column > 0 {
        letters.insert(0, char::from(b'A' + ((column - 1) % 26) as u8));
        column = (column - 1) / 26;
    }
    format!("{letters}{row}")
}

/// Rows of the sheet: number, first and last event. A file may leave the numbers out.
fn rows(xml: &Xml) -> Vec<(u32, usize, usize)> {
    let Some((start, end)) = xml
        .elements("sheetData", 0, xml.events.len())
        .first()
        .copied()
    else {
        return Vec::new();
    };
    let mut last = 0;
    let numbered = |(from, to): (usize, usize)| {
        last = attribute(&xml.events[from], "r")
            .and_then(|row| row.parse().ok())
            .unwrap_or(last + 1);
        (last, from, to)
    };
    xml.elements("row", start + 1, end)
        .into_iter()
        .map(numbered)
        .collect()
}

fn cells(xml: &Xml, (_, start, end): (u32, usize, usize)) -> Vec<(u32, usize, usize)> {
    let mut last = 0;
    let numbered = |(from, to): (usize, usize)| {
        last = attribute(&xml.events[from], "r")
            .and_then(|name| place(&name))
            .map_or(last + 1, |(_, column)| column);
        (last, from, to)
    };
    xml.elements("c", start + 1, end)
        .into_iter()
        .map(numbered)
        .collect()
}

/// Style of a cell, or of the one above when it does not exist yet.
fn style_of(xml: &Xml, (row, column): (u32, u32)) -> Result<Option<String>> {
    let rows = rows(xml);
    let find = |number: u32| {
        let row = rows.iter().find(|(own, ..)| *own == number)?;
        cells(xml, *row)
            .into_iter()
            .find(|(own, ..)| *own == column)
    };
    if let Some((_, start, end)) = find(row) {
        let shared = xml.elements("f", start, end).iter().any(|(from, _)| {
            let formula = &xml.events[*from];
            attribute(formula, "ref").is_some()
                && attribute(formula, "t").is_some_and(|kind| kind != "normal")
        });
        if shared {
            bail!(
                "{} holds a formula that other cells use: it cannot be changed here.",
                name_of((row, column))
            );
        }
        return Ok(attribute(&xml.events[start], "s"));
    }
    Ok(row
        .checked_sub(1)
        .and_then(find)
        .and_then(|(_, start, _)| attribute(&xml.events[start], "s")))
}

fn open(name: &str, attributes: &[(&str, &str)]) -> Event<'static> {
    let mut element = BytesStart::new(name.to_string());
    for attribute in attributes {
        element.push_attribute(*attribute);
    }
    Event::Start(element)
}

fn close(name: &str) -> Event<'static> {
    Event::End(BytesEnd::new(name.to_string()))
}

fn text(value: &str) -> Event<'static> {
    Event::Text(BytesText::new(value).into_owned())
}

fn cell(
    file: &mut Package,
    name: &str,
    style: Option<String>,
    value: &Cell,
) -> Result<Vec<Event<'static>>> {
    let name = name_of(place(name).context("not a cell")?);
    let mut style = style;
    let mut kind = None;
    let content = match value {
        Cell::Empty(()) => Vec::new(),
        Cell::Bool(value) => {
            kind = Some("b");
            vec![
                open("v", &[]),
                text(if *value { "1" } else { "0" }),
                close("v"),
            ]
        }
        Cell::Number(value) => vec![open("v", &[]), text(&value.to_string()), close("v")],
        Cell::Date(date) => {
            let day =
                chrono::NaiveDate::parse_from_str(&date.date, "%Y-%m-%d").with_context(|| {
                    format!("\"{}\" is not a date: write it like 2025-01-31.", date.date)
                })?;
            // Excel counts the days from the end of 1899.
            let first = chrono::NaiveDate::from_ymd_opt(1899, 12, 30).context("a day of 1899")?;
            style = Some(date_style(file, style.as_deref())?);
            vec![
                open("v", &[]),
                text(&(day - first).num_days().to_string()),
                close("v"),
            ]
        }
        Cell::Formula(formula) => formula_events(&formula.formula)?,
        Cell::Text(value) if value.starts_with('=') && value.len() > 1 => formula_events(value)?,
        Cell::Text(value) => {
            kind = Some("inlineStr");
            // Excel forgets the spaces at both ends of a text without this.
            let space: &[(&str, &str)] = if value.trim() == value {
                &[]
            } else {
                &[("xml:space", "preserve")]
            };
            vec![
                open("is", &[]),
                open("t", space),
                text(value),
                close("t"),
                close("is"),
            ]
        }
    };
    let mut attributes = vec![("r", name.as_str())];
    attributes.extend(style.as_deref().map(|style| ("s", style)));
    attributes.extend(kind.map(|kind| ("t", kind)));
    Ok([vec![open("c", &attributes)], content, vec![close("c")]].concat())
}

fn formula_events(formula: &str) -> Result<Vec<Event<'static>>> {
    if contacts_an_address(formula) {
        bail!("{formula} would contact an address on the Internet when the file opens: it is not written.");
    }
    Ok(vec![
        open("f", &[]),
        text(formula.trim_start_matches('=')),
        close("f"),
    ])
}

/// A style that shows a number as a date, with the borders and the colours of the present one.
fn date_style(file: &mut Package, style: Option<&str>) -> Result<String> {
    const STYLES: &str = "xl/styles.xml";
    let mut xml = file.xml(STYLES)?;
    let (start, end) = *xml
        .elements("cellXfs", 0, xml.events.len())
        .first()
        .context("the styles are missing.")?;
    let styles = xml.elements("xf", start + 1, end);
    let own = style
        .and_then(|style| style.parse::<usize>().ok())
        .unwrap_or(0);
    let (from, to) = *styles
        .get(own)
        .context("the style of the cell is missing.")?;
    let format = attribute(&xml.events[from], "numFmtId").unwrap_or_default();
    let custom = xml.events.iter().find(|event| {
        opens(event, "numFmt") && attribute(event, "numFmtId").as_ref() == Some(&format)
    });
    let code = custom
        .and_then(|event| attribute(event, "formatCode"))
        .unwrap_or_default()
        .to_lowercase();
    if matches!(format.parse(), Ok(14..=22 | 45..=47)) || (code.contains('y') && code.contains('m'))
    {
        return Ok(own.to_string());
    }
    let mut copy = xml.events[from..=to].to_vec();
    copy[0] = with_attribute(
        &with_attribute(&copy[0], "numFmtId", Some("14")),
        "applyNumberFormat",
        Some("1"),
    );
    xml.events.splice(end..end, copy);
    xml.events[start] = with_attribute(
        &xml.events[start],
        "count",
        Some(&(styles.len() + 1).to_string()),
    );
    file.put(STYLES, &xml)?;
    Ok(styles.len().to_string())
}

/// Puts a cell in its place, instead of the one that is there.
fn put(xml: &mut Xml, (row, column): (u32, u32), new: Vec<Event<'static>>) -> Result<()> {
    let (data, end) = *xml
        .elements("sheetData", 0, xml.events.len())
        .first()
        .context("this sheet holds no cells.")?;
    if matches!(xml.events[data], Event::Empty(_)) {
        xml.events
            .splice(data..=end, [open("sheetData", &[]), close("sheetData")]);
    }
    let rows = rows(xml);
    let Some(own) = rows.iter().find(|(number, ..)| *number == row).copied() else {
        let (_, end) = xml.elements("sheetData", 0, xml.events.len())[0];
        let at = rows
            .iter()
            .find(|(number, ..)| *number > row)
            .map_or(end, |(_, start, _)| *start);
        let whole = [
            vec![open("row", &[("r", &row.to_string())])],
            new,
            vec![close("row")],
        ]
        .concat();
        xml.events.splice(at..at, whole);
        return Ok(());
    };
    let (_, start, end) = own;
    // `spans` says which columns the row uses.
    let opening = with_attribute(&xml.events[start], "spans", None);
    if let Event::Empty(element) = &opening {
        let element = element.clone().into_owned();
        xml.events.splice(
            start..=end,
            [vec![Event::Start(element)], new, vec![close("row")]].concat(),
        );
        return Ok(());
    }
    xml.events[start] = opening;
    let cells = cells(xml, own);
    if let Some((_, from, to)) = cells.iter().find(|(number, ..)| *number == column) {
        xml.events.splice(*from..=*to, new);
    } else {
        let at = cells
            .iter()
            .find(|(number, ..)| *number > column)
            .map_or(end, |(_, from, _)| *from);
        xml.events.splice(at..at, new);
    }
    Ok(())
}

/// New rows under the last one that holds something, with the style of its cells.
fn append(file: &mut Package, sheet: &str, new: &[Vec<Cell>]) -> Result<String> {
    let part = sheet_part(file, sheet)?;
    let mut xml = file.xml(&part)?;
    let filled = |row: &(u32, usize, usize)| {
        (row.1..row.2)
            .any(|index| opens(&xml.events[index], "v") || opens(&xml.events[index], "is"))
    };
    let last = rows(&xml).into_iter().rfind(filled);
    let styles: Vec<(u32, Option<String>)> = last
        .map(|row| {
            cells(&xml, row)
                .into_iter()
                .map(|(column, start, _)| (column, attribute(&xml.events[start], "s")))
                .collect()
        })
        .unwrap_or_default();
    let last = last.map_or(0, |(number, ..)| number);
    let first_column = styles.first().map_or(1, |(column, _)| *column);
    grow_tables(file, &part, last, new.len() as u32)?;
    for (index, values) in new.iter().enumerate() {
        for (offset, value) in values.iter().enumerate() {
            let place = (last + 1 + index as u32, first_column + offset as u32);
            let style = styles
                .iter()
                .find(|(column, _)| *column == place.1)
                .and_then(|(_, style)| style.clone());
            let events = cell(file, &name_of(place), style, value)?;
            put(&mut xml, place, events)?;
        }
    }
    file.put(&part, &xml)?;
    Ok(format!("{} row(s) added from row {}", new.len(), last + 1))
}

/// A table of Excel that ends on the last row takes the new ones in.
fn grow_tables(file: &mut Package, part: &str, last: u32, count: u32) -> Result<()> {
    for relation in file
        .relations(part)?
        .iter()
        .filter(|relation| relation.kind.ends_with("/table"))
    {
        let mut xml = file.xml(&relation.path)?;
        let mut changed = false;
        for index in 0..xml.events.len() {
            let event = &xml.events[index];
            if !opens(event, "table") && !opens(event, "autoFilter") {
                continue;
            }
            let area = attribute(event, "ref").unwrap_or_default();
            let Some((from, to)) = area
                .split_once(':')
                .and_then(|(from, to)| Some((from, place(to)?)))
            else {
                continue;
            };
            if to.0 != last {
                continue;
            }
            if attribute(event, "totalsRowCount").is_some_and(|count| count != "0") {
                bail!("the table of this sheet ends with a row of totals: write the new rows with `set`.");
            }
            let grown = format!("{from}:{}", name_of((last + count, to.1)));
            xml.events[index] = with_attribute(event, "ref", Some(&grown));
            changed = true;
        }
        if changed {
            file.put(&relation.path, &xml)?;
        }
    }
    Ok(())
}

/// The saved results of the formulas may be wrong now: they go, and Excel calculates when it opens the file. True when
/// there are formulas.
fn calculate_when_opened(file: &mut Package) -> Result<bool> {
    let sheets: Vec<String> = file
        .names()
        .filter(|name| name.starts_with("xl/worksheets/") && name.ends_with(".xml"))
        .map(String::from)
        .collect();
    let mut formulas = false;
    for part in sheets {
        let mut xml = file.xml(&part)?;
        let mut changed = false;
        for (start, end) in xml.elements("c", 0, xml.events.len()).into_iter().rev() {
            if xml.elements("f", start, end).is_empty() {
                continue;
            }
            formulas = true;
            if let Some((from, to)) = xml.elements("v", start, end).first().copied() {
                xml.events.drain(from..=to);
                xml.events[start] = with_attribute(&xml.events[start], "t", None);
                changed = true;
            }
        }
        if changed {
            file.put(&part, &xml)?;
        }
    }
    // The order of the calculations: Excel makes a new one, and says that the file is damaged when it is wrong.
    if file.has("xl/calcChain.xml") {
        file.remove("xl/calcChain.xml");
        for (part, name, target) in [
            ("[Content_Types].xml", "Override", "/xl/calcChain.xml"),
            (
                "xl/_rels/workbook.xml.rels",
                "Relationship",
                "calcChain.xml",
            ),
        ] {
            let mut xml = file.xml(part)?;
            let points_to_it = |start: usize| {
                ["PartName", "Target"].iter().any(|key| {
                    attribute(&xml.events[start], key).is_some_and(|value| value.ends_with(target))
                })
            };
            let found = xml
                .elements(name, 0, xml.events.len())
                .into_iter()
                .find(|(start, _)| points_to_it(*start));
            if let Some((start, end)) = found {
                xml.events.drain(start..=end);
                file.put(part, &xml)?;
            }
        }
    }
    if !formulas {
        return Ok(false);
    }
    let mut book = file.xml(WORKBOOK)?;
    if let Some(index) = book.events.iter().position(|event| opens(event, "calcPr")) {
        book.events[index] = with_attribute(&book.events[index], "fullCalcOnLoad", Some("1"));
    } else {
        // `calcPr` has its place after these.
        let before = [
            "sheets",
            "functionGroups",
            "externalReferences",
            "definedNames",
        ];
        let ends = before.iter().filter_map(|name| {
            book.elements(name, 0, book.events.len())
                .last()
                .map(|(_, end)| *end)
        });
        let at = ends.max().context("the sheets are missing.")? + 1;
        book.events.splice(
            at..at,
            [
                open("calcPr", &[("calcId", "0"), ("fullCalcOnLoad", "1")]),
                close("calcPr"),
            ],
        );
    }
    file.put(WORKBOOK, &book)?;
    Ok(true)
}

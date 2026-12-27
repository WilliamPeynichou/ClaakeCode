//! Agent tools `read_document`, `create_document`, `edit_document` and `restore_document`, offered in Taff spaces only.
//! The work is done by `claakecode_taff`; this file only describes and calls it.

use std::path::Path;

use anyhow::Context;
use claakecode_core::ToolDescriptor;
use claakecode_taff::office::{create_document, edit_document, read_document, CreateRequest, EditRequest, ReadRequest};
use claakecode_taff::{spaces, versions};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    tool_names,
    tool_run::{diff_snapshots, snapshot_workspace_paths, ToolRunResult},
};

pub fn descriptors() -> Vec<ToolDescriptor> {
    vec![read_descriptor(), create_descriptor(), edit_descriptor(), restore_descriptor()]
}

fn read_descriptor() -> ToolDescriptor {
    ToolDescriptor {
        name: tool_names::READ_DOCUMENT.into(),
        description: "Read a Word (.docx), Excel (.xlsx), PowerPoint (.pptx), PDF or CSV file of the project as text, \
with page, sheet or slide markers. Prefer it over Python for these formats. Long files are cut: \
the answer says how to read the rest with `from` and `first_row`."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File in Documents/ or Creations/." },
                "from": { "type": "integer", "minimum": 1, "description": "First page, sheet or slide to read." },
                "to": { "type": "integer", "minimum": 1, "description": "Last page, sheet or slide to read." },
                "first_row": { "type": "integer", "minimum": 1, "description": "First row or line to read in the first page, sheet or slide read." }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
    }
}

fn create_descriptor() -> ToolDescriptor {
    let runs = json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "text": { "type": "string" },
                "bold": { "type": "boolean" },
                "italic": { "type": "boolean" }
            },
            "required": ["text"]
        }
    });
    let block = json!({ "type": "object", "properties": { "type": { "type": "string" } }, "required": ["type"] });
    ToolDescriptor {
        name: tool_names::CREATE_DOCUMENT.into(),
        description: "Create a Word (.docx), Excel (.xlsx), PowerPoint (.pptx), PDF or CSV file in Creations/. Prefer it over Python for \
these formats. Word and PDF take `title` and `blocks`; Excel and CSV take `sheets`; PowerPoint takes `title`, `subtitle` and `slides`. It never overwrites: \
to replace a file the user asked to change, set `replace` to true."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File name with its extension, for example Rapport.docx. It is saved in Creations/." },
                "replace": { "type": "boolean", "description": "Replace the file if it exists. Default false." },
                "title": { "type": "string", "description": "Title at the top of a Word or PDF document, or on the first slide." },
                "blocks": {
                    "type": "array",
                    "description": "Word and PDF content, in order.",
                    "items": {
                        "type": "object",
                        "description": "type is one of: heading (text, level 1-3), paragraph (text), bullets (items), numbered (items), table (header, rows of text), page_break.",
                        "properties": {
                            "type": { "type": "string", "enum": ["heading", "paragraph", "bullets", "numbered", "table", "page_break"] },
                            "text": { "description": "Plain text, or a list of runs {text, bold, italic} to mix styles in one paragraph.", "anyOf": [{ "type": "string" }, runs.clone()] },
                            "level": { "type": "integer", "minimum": 1, "maximum": 3 },
                            "items": { "type": "array", "description": "Each item is text or a list of runs.", "items": { "anyOf": [{ "type": "string" }, runs] } },
                            "header": { "type": "array", "items": { "type": "string" } },
                            "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" } } }
                        },
                        "required": ["type"]
                    }
                },
                "sheets": {
                    "type": "array",
                    "description": "Excel sheets, or the one sheet of a CSV file (the first is used).",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string", "description": "At most 31 characters." },
                            "header": { "type": "array", "items": { "type": "string" }, "description": "Column titles, written in bold in the first row." },
                            "rows": {
                                "type": "array",
                                "description": "Cells are numbers, text, true/false, null (empty), {\"date\": \"2025-01-31\"} or {\"formula\": \"=SUM(B2:B9)\", \"result\": 42}. Give the result you worked out: viewers that do not calculate show it.",
                                "items": { "type": "array" }
                            },
                            "widths": { "type": "array", "items": { "type": "number" }, "description": "Column widths in characters. Missing ones fit the content." },
                            "formats": { "type": "array", "items": { "type": ["string", "null"] }, "description": "Number format of each column, for example 0.00, #,##0 €, dd/mm/yyyy." }
                        },
                        "required": ["name"]
                    }
                },
                "subtitle": { "type": "string", "description": "On the first slide, for example the class, the author or the date." },
                "slides": {
                    "type": "array",
                    "description": "PowerPoint slides, after the first one. One idea per slide, 3 to 5 short bullets: the details go in `notes`.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string", "description": "Short. A slide with only a title opens a new part." },
                            "blocks": { "type": "array", "items": block.clone(), "description": "The same blocks as for Word, except page_break." },
                            "right": { "type": "array", "items": block, "description": "Second column, to compare." },
                            "image": { "type": "string", "description": "PNG, JPEG or GIF of the project, such as Creations/graphique.png: beside the text, or alone." },
                            "notes": { "type": "string", "description": "What the speaker says. Not on the slide." }
                        },
                        "required": ["title"]
                    }
                },
                "color": { "type": "string", "description": "Main colour of the slides, such as 2F5D50. Only when the user cares." }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
    }
}

fn edit_descriptor() -> ToolDescriptor {
    ToolDescriptor {
        name: tool_names::EDIT_DOCUMENT.into(),
        description: "Change a Word, PowerPoint or Excel file that exists and keep its layout: fill a template, correct a text, update \
cells. Read the file first. A file of Documents/ never changes: the result is a copy in Creations/. The changes are all made, or none."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File in Documents/ or Creations/." },
                "save_as": { "type": "string", "description": "Name of the result in Creations/. Without it, a creation changes in place and a document keeps its name." },
                "changes": {
                    "type": "array",
                    "description": "Word and PowerPoint: replace (find, by) everywhere in the file, where `by` may have several paragraphs; insert (after, texts, like) paragraphs after the one that holds `after`, \
with the look of the one that holds `like`; remove (text) the paragraph that holds it; cell (table, row, column, text); rows (table, after: number of a row, rows of texts). \
Excel: set (sheet, cells); append (sheet, rows of cells) under the last row. Tables, rows and columns count from 1.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "type": { "type": "string", "enum": ["replace", "insert", "remove", "cell", "rows", "set", "append"] },
                            "find": { "type": "string", "description": "Text as it is written in the file." },
                            "by": { "type": "string" },
                            "after": { "type": ["string", "integer"] },
                            "texts": { "type": "array", "items": { "type": "string" } },
                            "like": { "type": "string" },
                            "text": { "type": "string" },
                            "table": { "type": "integer", "minimum": 1 },
                            "row": { "type": "integer", "minimum": 1 },
                            "column": { "type": "integer", "minimum": 1 },
                            "rows": { "type": "array", "items": { "type": "array" } },
                            "sheet": { "type": "string" },
                            "cells": { "type": "object", "description": "For example {\"B2\": 12.5, \"C2\": \"=B2*2\"}, with the same values as in create_document." }
                        },
                        "required": ["type"]
                    }
                }
            },
            "required": ["path", "changes"],
            "additionalProperties": false
        }),
    }
}

fn restore_descriptor() -> ToolDescriptor {
    ToolDescriptor {
        name: tool_names::RESTORE_DOCUMENT.into(),
        description: "Go back to an earlier version of a file of Creations/, when the user asks for it. Without `version`, \
lists them. The content that the file has now is kept too."
            .into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "File in Creations/." },
                "version": { "type": "integer", "minimum": 1, "description": "1 is the version just before the present one." }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
    }
}

pub fn is_office_tool(name: &str) -> bool {
    matches!(
        name,
        tool_names::READ_DOCUMENT | tool_names::CREATE_DOCUMENT | tool_names::EDIT_DOCUMENT | tool_names::RESTORE_DOCUMENT
    )
}

#[derive(Deserialize)]
struct RestoreRequest {
    path: String,
    version: Option<usize>,
}

fn restore(workspace: &Path, request: &RestoreRequest) -> anyhow::Result<String> {
    let home = crate::sensitive::real_home().context("home folder not found")?;
    let root = spaces::root_in(&home);
    let earlier = versions::list(&root, workspace, &request.path)?;
    let when = |version: &versions::Version| {
        let at = chrono::DateTime::from_timestamp_millis(version.at_ms as i64).unwrap_or_default();
        at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()
    };
    let Some(number) = request.version else {
        let lines = earlier.iter().enumerate().map(|(index, version)| format!("\n{}. {}", index + 1, when(version)));
        return Ok(format!("Earlier versions of {}:{}", request.path, lines.collect::<String>()));
    };
    let chosen = number.checked_sub(1).and_then(|index| earlier.get(index));
    let chosen = chosen.with_context(|| format!("{} has {} earlier versions.", request.path, earlier.len()))?;
    versions::restore(&root, workspace, &request.path, chosen.at_ms)?;
    Ok(format!("{} is back to its version of {}.", request.path, when(chosen)))
}

pub async fn run(workspace: &Path, name: &str, input: Value) -> ToolRunResult {
    let workspace = workspace.to_path_buf();
    let name = name.to_string();
    let work = tokio::task::spawn_blocking(move || run_blocking(&workspace, &name, input));
    work.await
        .unwrap_or_else(|_| ToolRunResult::err("The document could not be handled.", Vec::new()))
}

fn run_blocking(workspace: &Path, name: &str, input: Value) -> ToolRunResult {
    let failed = |error: anyhow::Error| ToolRunResult::err(format!("{error:#}"), Vec::new());
    let mixed_up = |error: serde_json::Error, example: &str| ToolRunResult::err(format!("{error}. For example: {example}"), Vec::new());
    if name == tool_names::READ_DOCUMENT {
        return match serde_json::from_value::<ReadRequest>(input) {
            Ok(request) => read_document(workspace, &request)
                .map(|text| ToolRunResult::ok(text, Vec::new()))
                .unwrap_or_else(failed),
            Err(error) => failed(error.into()),
        };
    }
    if name == tool_names::EDIT_DOCUMENT {
        let request = match serde_json::from_value::<EditRequest>(input) {
            Ok(request) => request,
            Err(error) => return mixed_up(error, r#"{"path": "Documents/Modèle.docx", "changes": [{"type": "replace", "find": "[NOM]", "by": "Mme Diallo"}]}"#),
        };
        let in_place = request.save_as.is_none() && request.path.starts_with("Creations/");
        let before = snapshot_workspace_paths(workspace, in_place.then_some(&request.path));
        return match edit_document(workspace, &request) {
            Ok(edited) => {
                let after = snapshot_workspace_paths(workspace, [&edited.path]);
                let message = format!("{}\n{}", edited.path, edited.done.join("\n"));
                ToolRunResult::ok(message, diff_snapshots(before, after))
            }
            Err(error) => failed(error),
        };
    }
    if name == tool_names::RESTORE_DOCUMENT {
        return match serde_json::from_value::<RestoreRequest>(input) {
            Ok(request) => restore(workspace, &request)
                .map(|text| ToolRunResult::ok(text, Vec::new()))
                .unwrap_or_else(failed),
            Err(error) => failed(error.into()),
        };
    }
    let request = match serde_json::from_value::<CreateRequest>(input) {
        Ok(request) => request,
        Err(error) => return mixed_up(error, r#"{"path": "Lettre.docx", "blocks": [{"type": "heading", "text": "Objet"}, {"type": "paragraph", "text": "Madame,"}]}"#),
    };
    let existing: Vec<String> = if request.replace {
        let name = request
            .path
            .strip_prefix("Creations/")
            .unwrap_or(&request.path);
        vec![format!("Creations/{name}")]
    } else {
        Vec::new()
    };
    let before = snapshot_workspace_paths(workspace, &existing);
    let created = match create_document(workspace, &request) {
        Ok(created) => created,
        Err(error) => return failed(error),
    };
    let after = snapshot_workspace_paths(workspace, [&created.path]);
    let mut message = format!(
        "{} {}.",
        if created.replaced {
            "Replaced"
        } else {
            "Created"
        },
        created.path
    );
    for note in &created.notes {
        message.push_str(&format!("\n{note}"));
    }
    ToolRunResult::ok(message, diff_snapshots(before, after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn created_documents_are_reported_as_changes_and_can_be_read() {
        let space =
            std::env::temp_dir().join(format!("claakecode-office-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&space).unwrap();
        let input = json!({ "path": "Liste.csv", "sheets": [{ "name": "a", "header": ["Nom"], "rows": [["Zoé"]] }] });

        let created = run(&space, tool_names::CREATE_DOCUMENT, input.clone()).await;
        assert!(!created.is_error, "{}", created.content);
        assert_eq!(created.file_changes.len(), 1);
        assert_eq!(created.file_changes[0].relative_path, "Creations/Liste.csv");

        let again = run(&space, tool_names::CREATE_DOCUMENT, input).await;
        assert!(again.is_error && again.content.contains("already exists"));

        let read = run(
            &space,
            tool_names::READ_DOCUMENT,
            json!({ "path": "Creations/Liste.csv" }),
        )
        .await;
        assert!(read.content.contains("Zoé"), "{}", read.content);

        let letter = json!({ "path": "Lettre.docx", "blocks": [{ "type": "paragraph", "text": "Chère Zoé" }] });
        assert!(!run(&space, tool_names::CREATE_DOCUMENT, letter).await.is_error);
        let change = json!({ "path": "Creations/Lettre.docx", "changes": [{ "type": "replace", "find": "Zoé", "by": "Léa" }] });
        let edited = run(&space, tool_names::EDIT_DOCUMENT, change).await;
        assert!(!edited.is_error, "{}", edited.content);
        assert_eq!(edited.file_changes[0].relative_path, "Creations/Lettre.docx");

        // Small models mix up the fields.
        let example = |refused: ToolRunResult| refused.content.split_once("For example: ").expect("an example").1.to_string();
        let mixed = json!({ "path": "Creations/Lettre.docx", "changes": [{ "type": "replace", "find": "Léa", "like": "Zoé" }] });
        serde_json::from_str::<EditRequest>(&example(run(&space, tool_names::EDIT_DOCUMENT, mixed).await)).unwrap();
        let mixed = json!({ "path": "Note.docx", "blocks": [{ "type": "paragraph", "header": ["Zoé"] }] });
        serde_json::from_str::<CreateRequest>(&example(run(&space, tool_names::CREATE_DOCUMENT, mixed).await)).unwrap();
        let _ = std::fs::remove_dir_all(&space);
    }
}

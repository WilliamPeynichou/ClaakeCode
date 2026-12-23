//! PowerPoint writer. The file has a real master and layouts, so it stays easy to change in PowerPoint.

use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use zip::{write::SimpleFileOptions, ZipWriter};

use super::pdf::{column_widths, line_count};
use super::{resolve_inside, tie_signs, Block, CreateRequest, Slide, Text, MAX_FILE_BYTES};

/// Lengths are in points, on a slide of 960 x 540. The file counts 12,700 units per point.
const MARGIN: f32 = 54.0;
const TEXT_WIDTH: f32 = 960.0 - 2.0 * MARGIN;
const COLUMN_GAP: f32 = 36.0;
const COLUMN_WIDTH: f32 = (TEXT_WIDTH - COLUMN_GAP) / 2.0;
const CONTENT_TOP: f32 = 136.0;
const CONTENT_HEIGHT: f32 = 364.0;
/// Between a text and a table.
const BLOCK_GAP: f32 = 14.0;
const CELL_PADDING: (f32, f32) = (7.0, 4.0);
/// The largest size that fits is used for the whole slide. Below the last one, a room cannot read it.
const TEXT_SIZES: [f32; 7] = [28.0, 24.0, 22.0, 20.0, 18.0, 16.0, 14.0];
const OPENING_SIZES: [f32; 3] = [44.0, 36.0, 30.0];
const SECTION_SIZES: [f32; 3] = [40.0, 34.0, 28.0];
const TITLE_SIZES: [f32; 3] = [34.0, 30.0, 26.0];
const DEFAULT_COLOR: &str = "2F5D50";

const NAMESPACES: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const GROUP: &str =
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
const SAME_COLORS: &str = "<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>";

/// Position in the master of the layouts that `layouts` writes.
#[derive(Clone, Copy)]
enum Layout {
    Opening = 1,
    Section,
    Content,
    Columns,
    TitleOnly,
}

#[derive(Clone, Copy, PartialEq)]
struct Area {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

const OPENING: Area = Area {
    x: MARGIN,
    y: 130.0,
    width: TEXT_WIDTH,
    height: 170.0,
};
const SUBTITLE: Area = Area {
    x: MARGIN,
    y: 334.0,
    width: TEXT_WIDTH,
    height: 90.0,
};
const SECTION: Area = Area {
    x: MARGIN,
    y: 150.0,
    width: TEXT_WIDTH,
    height: 150.0,
};
const TITLE: Area = Area {
    x: MARGIN,
    y: 30.0,
    width: TEXT_WIDTH,
    height: 76.0,
};
const CONTENT: Area = Area {
    x: MARGIN,
    y: CONTENT_TOP,
    width: TEXT_WIDTH,
    height: CONTENT_HEIGHT,
};
const LEFT: Area = Area {
    width: COLUMN_WIDTH,
    ..CONTENT
};
const RIGHT: Area = Area {
    x: MARGIN + COLUMN_WIDTH + COLUMN_GAP,
    ..LEFT
};

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    Bullet,
    Number,
}

/// One paragraph of a slide.
struct Line {
    runs: Vec<super::Run>,
    mark: Mark,
    heading: bool,
}

/// What is stacked in a column: the texts between two tables share one text box.
enum Part<'a> {
    Lines(Vec<Line>),
    Table {
        header: &'a [String],
        rows: &'a [Vec<String>],
    },
}

pub fn pptx(space: &Path, request: &CreateRequest) -> Result<Vec<u8>> {
    if request.slides.is_empty() {
        bail!("Give the slides of the presentation.");
    }
    let mut deck = Deck::default();
    if let Some(title) = &request.title {
        deck.opening(title, request.subtitle.as_deref())?;
    }
    for slide in &request.slides {
        deck.slide(space, slide)
            .with_context(|| format!("The slide \"{}\"", slide.title))?;
    }
    deck.finish(
        request.title.as_deref(),
        &main_color(request.color.as_deref())?,
    )
}

#[derive(Default)]
struct Deck {
    /// XML of the slides, and the relations of each one.
    slides: Vec<(String, Vec<Relation>)>,
    /// Number of the slide and what the speaker says.
    notes: Vec<(usize, String)>,
    pictures: Vec<(String, Vec<u8>)>,
}

/// Kind and target of a link from a part of the file to another.
type Relation = (&'static str, String);

/// The shapes of one slide.
struct Shapes {
    xml: String,
    count: usize,
}

impl Deck {
    fn opening(&mut self, title: &str, subtitle: Option<&str>) -> Result<()> {
        let mut shapes = Shapes::new();
        shapes.placeholder(
            "Title",
            r#"type="ctrTitle""#,
            None,
            &[title_text(title, OPENING_SIZES, OPENING)?],
        );
        if let Some(subtitle) = subtitle {
            let text = format!("<a:p>{}</a:p>", run(subtitle, None, "", ""));
            shapes.placeholder("Subtitle", r#"type="subTitle" idx="1""#, None, &[text]);
        }
        self.push(shapes, Layout::Opening, None, Vec::new());
        Ok(())
    }

    fn slide(&mut self, space: &Path, slide: &Slide) -> Result<()> {
        let mut shapes = Shapes::new();
        let mut relations = Vec::new();
        let left = parts(&slide.blocks)?;
        let right = parts(&slide.right)?;
        if slide.image.is_some() && !right.is_empty() {
            bail!("has two columns and a picture: keep one of them, or make two slides.");
        }
        let alone = left.is_empty() && right.is_empty();
        let halves = !right.is_empty() || (slide.image.is_some() && !alone);
        let layout = match (alone, halves) {
            (true, _) if slide.image.is_none() => Layout::Section,
            (true, _) => Layout::TitleOnly,
            (false, true) => Layout::Columns,
            (false, false) => Layout::Content,
        };
        let title = match layout {
            Layout::Section => title_text(&slide.title, SECTION_SIZES, SECTION)?,
            _ => title_text(&slide.title, TITLE_SIZES, TITLE)?,
        };
        shapes.placeholder("Title", r#"type="title""#, None, &[title]);

        let first = if halves { LEFT } else { CONTENT };
        let size = TEXT_SIZES
            .into_iter()
            .find(|size| {
                [&left, &right]
                    .iter()
                    .all(|parts| height(parts, *size, first.width) <= CONTENT_HEIGHT)
            })
            .ok_or_else(|| {
                anyhow!("holds too much to be read by a room: move a part of it to another slide.")
            })?;
        for (area, parts, index) in [(first, &left, 1), (RIGHT, &right, 2)] {
            shapes.column(parts, area, size, index);
        }
        if let Some(image) = &slide.image {
            let (extension, bytes, picture) = picture(space, image)?;
            let name = format!("image{}.{extension}", self.pictures.len() + 1);
            relations.push(("image", format!("../media/{name}")));
            self.pictures.push((name, bytes));
            let area = if alone { CONTENT } else { RIGHT };
            // The layout is the first relation of a slide.
            shapes.picture(image, &picture, area, relations.len() + 1);
        }
        if !matches!(layout, Layout::Section) {
            shapes.number(self.slides.len() + 1);
        }
        self.push(shapes, layout, slide.notes.as_deref(), relations);
        Ok(())
    }

    fn push(
        &mut self,
        shapes: Shapes,
        layout: Layout,
        notes: Option<&str>,
        mut relations: Vec<Relation>,
    ) {
        relations.insert(
            0,
            (
                "slideLayout",
                format!("../slideLayouts/slideLayout{}.xml", layout as u8),
            ),
        );
        let number = self.slides.len() + 1;
        if let Some(notes) = notes.filter(|notes| !notes.trim().is_empty()) {
            self.notes.push((number, notes.to_string()));
            relations.push((
                "notesSlide",
                format!("../notesSlides/notesSlide{number}.xml"),
            ));
        }
        let xml = format!(
            "<p:sld {NAMESPACES}><p:cSld><p:spTree>{GROUP}{}</p:spTree></p:cSld>{SAME_COLORS}</p:sld>",
            shapes.xml
        );
        self.slides.push((xml, relations));
    }

    fn finish(self, title: Option<&str>, color: &str) -> Result<Vec<u8>> {
        let mut file = Package::new();
        let slides = self.slides.len();
        let has_notes = !self.notes.is_empty();
        let mut relations: Vec<Relation> =
            vec![("slideMaster", "slideMasters/slideMaster1.xml".into())];
        relations.extend((1..=slides).map(|number| ("slide", format!("slides/slide{number}.xml"))));
        let mut notes_master = String::new();
        if has_notes {
            relations.push(("notesMaster", "notesMasters/notesMaster1.xml".into()));
            notes_master = format!(
                r#"<p:notesMasterIdLst><p:notesMasterId r:id="rId{}"/></p:notesMasterIdLst>"#,
                relations.len()
            );
        }
        let ids: String = (0..slides)
            .map(|index| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 256 + index, 2 + index))
            .collect();
        let presentation = format!(
            r#"<p:presentation {NAMESPACES}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>{notes_master}<p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle>{}</p:defaultTextStyle></p:presentation>"#,
            other_text()
        );
        file.part(
            "ppt/presentation.xml",
            "presentation.main",
            &presentation,
            &relations,
        )?;

        let layouts = layouts();
        let mut relations: Vec<Relation> = (1..=layouts.len())
            .map(|number| {
                (
                    "slideLayout",
                    format!("../slideLayouts/slideLayout{number}.xml"),
                )
            })
            .collect();
        relations.push(("theme", "../theme/theme1.xml".into()));
        file.part(
            "ppt/slideMasters/slideMaster1.xml",
            "slideMaster",
            &master(layouts.len()),
            &relations,
        )?;
        for (index, layout) in layouts.iter().enumerate() {
            let master = [(
                "slideMaster",
                "../slideMasters/slideMaster1.xml".to_string(),
            )];
            file.part(
                &format!("ppt/slideLayouts/slideLayout{}.xml", index + 1),
                "slideLayout",
                layout,
                &master,
            )?;
        }
        file.theme(1, color)?;

        for (index, (xml, relations)) in self.slides.iter().enumerate() {
            file.part(
                &format!("ppt/slides/slide{}.xml", index + 1),
                "slide",
                xml,
                relations,
            )?;
        }
        if has_notes {
            let theme = [("theme", "../theme/theme2.xml".to_string())];
            file.part(
                "ppt/notesMasters/notesMaster1.xml",
                "notesMaster",
                &notes_page("notesMaster", None),
                &theme,
            )?;
            file.theme(2, color)?;
        }
        for (number, text) in &self.notes {
            let relations = [
                (
                    "notesMaster",
                    "../notesMasters/notesMaster1.xml".to_string(),
                ),
                ("slide", format!("../slides/slide{number}.xml")),
            ];
            let page = notes_page("notes", Some(text));
            file.part(
                &format!("ppt/notesSlides/notesSlide{number}.xml"),
                "notesSlide",
                &page,
                &relations,
            )?;
        }
        for (name, bytes) in &self.pictures {
            file.add(&format!("ppt/media/{name}"), bytes)?;
        }
        file.finish(title)
    }
}

impl Shapes {
    fn new() -> Shapes {
        Shapes {
            xml: String::new(),
            count: 1,
        }
    }

    /// Identity of a new shape.
    fn identity(&mut self, name: &str, description: &str) -> String {
        self.count += 1;
        format!(
            r#"<p:cNvPr id="{0}" name="{name} {0}"{description}/>"#,
            self.count
        )
    }

    /// A text in the place that the layout gives, or in another `area`.
    fn placeholder(&mut self, name: &str, kind: &str, area: Option<Area>, paragraphs: &[String]) {
        let identity = self.identity(name, "");
        self.xml += &format!(
            r#"<p:sp><p:nvSpPr>{identity}<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr>{}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp>"#,
            area.map_or_else(String::new, |area| format!(
                "<a:xfrm>{}</a:xfrm>",
                frame(area)
            )),
            paragraphs.concat()
        );
    }

    fn text_box(&mut self, area: Area, paragraphs: &[String]) {
        let identity = self.identity("Text", "");
        self.xml += &format!(
            r#"<p:sp><p:nvSpPr>{identity}<p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0"/><a:lstStyle/>{}</p:txBody></p:sp>"#,
            frame(area),
            paragraphs.concat()
        );
    }

    fn column(&mut self, parts: &[Part], area: Area, size: f32, index: usize) {
        let mut y = area.y;
        let mut placed = false;
        for part in parts {
            let height = part_height(part, size, area.width);
            let place = Area { y, height, ..area };
            match part {
                Part::Lines(lines) => {
                    let paragraphs: Vec<String> =
                        lines.iter().map(|line| paragraph(line, size)).collect();
                    // The first text takes the place of the layout: PowerPoint shows it in its outline.
                    if placed {
                        self.text_box(place, &paragraphs);
                    } else {
                        let place = (parts.len() > 1).then_some(place);
                        self.placeholder(
                            "Content",
                            &format!(r#"idx="{index}""#),
                            place,
                            &paragraphs,
                        );
                    }
                    placed = true;
                }
                Part::Table { header, rows } => self.table(header, rows, place, size),
            }
            y += height + BLOCK_GAP;
        }
    }

    fn table(&mut self, header: &[String], rows: &[Vec<String>], area: Area, size: f32) {
        let widths = column_widths(header, rows, area.width);
        let size = table_size(header, rows, &widths, size);
        let grid: String = widths
            .iter()
            .map(|width| format!(r#"<a:gridCol w="{}"/>"#, units(*width)))
            .collect();
        let row = |texts: &[String], head: bool| {
            let cells: String = (0..widths.len())
                .map(|column| cell(texts.get(column).map_or("", String::as_str), head, size))
                .collect();
            format!(
                r#"<a:tr h="{}">{cells}</a:tr>"#,
                units(row_height(texts, head, size, &widths))
            )
        };
        let head = if header.is_empty() {
            String::new()
        } else {
            row(header, true)
        };
        let lines: String = rows.iter().map(|texts| row(texts, false)).collect();
        let identity = self.identity("Table", "");
        self.xml += &format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr>{identity}<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm>{}</p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="{}"/><a:tblGrid>{grid}</a:tblGrid>{head}{lines}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
            frame(area),
            u8::from(!header.is_empty())
        );
    }

    /// As large as the area allows, in its middle.
    fn picture(&mut self, path: &str, picture: &Picture, area: Area, relation: usize) {
        let (shown_width, shown_height) = if picture.turn % 180 == 0 {
            (picture.width, picture.height)
        } else {
            (picture.height, picture.width)
        };
        let scale = (area.width / shown_width).min(area.height / shown_height);
        let (width, height) = (picture.width * scale, picture.height * scale);
        // A picture turns around its middle.
        let place = Area {
            x: area.x + (area.width - width) / 2.0,
            y: area.y + (area.height - height) / 2.0,
            width,
            height,
        };
        let name = Path::new(path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let identity = self.identity("Picture", &format!(r#" descr="{}""#, escape(&name)));
        self.xml += &format!(
            r#"<p:pic><p:nvPicPr>{identity}<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId{relation}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm rot="{}">{}</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
            picture.turn * 60_000,
            frame(place)
        );
    }

    fn number(&mut self, number: usize) {
        self.placeholder(
            "Number",
            SLIDE_NUMBER,
            None,
            &[number_field(&number.to_string())],
        );
    }
}

const SLIDE_NUMBER: &str = r#"type="sldNum" sz="quarter" idx="12""#;

fn number_field(shown: &str) -> String {
    format!(
        r#"<a:p><a:fld id="{{5C1F0D1E-7A44-4A51-9C0B-2F6D3B8A9E10}}" type="slidenum"><a:rPr/><a:t>{shown}</a:t></a:fld></a:p>"#
    )
}

fn parts(blocks: &[Block]) -> Result<Vec<Part<'_>>> {
    let mut parts: Vec<Part> = Vec::new();
    for block in blocks {
        let line = |text: &Text, mark| Line {
            runs: text.runs(),
            mark,
            heading: false,
        };
        let mut lines = match block {
            Block::Heading { text, .. } => {
                vec![Line {
                    heading: true,
                    ..line(&Text::Plain(text.clone()), Mark::None)
                }]
            }
            Block::Paragraph { text } => vec![line(text, Mark::None)],
            Block::Bullets { items } => items.iter().map(|item| line(item, Mark::Bullet)).collect(),
            Block::Numbered { items } => {
                items.iter().map(|item| line(item, Mark::Number)).collect()
            }
            Block::Table { header, rows } => {
                if !header.is_empty() || rows.iter().any(|row| !row.is_empty()) {
                    parts.push(Part::Table { header, rows });
                }
                continue;
            }
            Block::PageBreak => bail!("has a page break: start another slide instead."),
        };
        match parts.last_mut() {
            _ if lines.is_empty() => {}
            Some(Part::Lines(last)) => last.append(&mut lines),
            _ => parts.push(Part::Lines(lines)),
        }
    }
    Ok(parts)
}

fn height(parts: &[Part], size: f32, width: f32) -> f32 {
    parts
        .iter()
        .map(|part| part_height(part, size, width) + BLOCK_GAP)
        .sum::<f32>()
        - BLOCK_GAP
}

fn part_height(part: &Part, size: f32, width: f32) -> f32 {
    match part {
        Part::Lines(lines) => lines
            .iter()
            .map(|line| {
                let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                let bold = line.heading || line.runs.iter().any(|run| run.bold);
                text_height(&text, bold, size, width - indent(line.mark, size)) + space_before(size)
            })
            .sum(),
        Part::Table { header, rows } => {
            let widths = column_widths(header, rows, width);
            let size = table_size(header, rows, &widths, size);
            let head = if header.is_empty() {
                0.0
            } else {
                row_height(header, true, size, &widths)
            };
            head + rows
                .iter()
                .map(|row| row_height(row, false, size, &widths))
                .sum::<f32>()
        }
    }
}

/// A little smaller than the text, and smaller again when it avoids a few cells on two lines.
fn table_size(header: &[String], rows: &[Vec<String>], widths: &[f32], size: f32) -> f32 {
    let largest = (size - 4.0).clamp(11.0, 20.0);
    let on_one_line = |size: &f32| {
        let one = row_height(&[], false, *size, widths);
        row_height(header, true, *size, widths) == one
            && rows
                .iter()
                .all(|row| row_height(row, false, *size, widths) == one)
    };
    let smaller = (0..6)
        .map(|less| largest - less as f32)
        .filter(|size| *size >= 14.0);
    smaller.into_iter().find(on_one_line).unwrap_or(largest)
}

fn row_height(texts: &[String], head: bool, size: f32, widths: &[f32]) -> f32 {
    let cells = widths
        .iter()
        .zip(texts)
        .map(|(width, text)| text_height(text, head, size, width - 2.0 * CELL_PADDING.0));
    cells.fold(text_height("", head, size, 1.0), f32::max) + 2.0 * CELL_PADDING.1
}

/// In Calibri, which is narrower than the font that `line_count` knows.
fn text_height(text: &str, bold: bool, size: f32, width: f32) -> f32 {
    line_count(text, bold, size * 0.94, width) as f32 * size * 1.22
}

fn indent(mark: Mark, size: f32) -> f32 {
    match mark {
        Mark::None => 0.0,
        Mark::Bullet => size,
        Mark::Number => size * 1.4,
    }
}

fn space_before(size: f32) -> f32 {
    size * 0.4
}

fn units(points: f32) -> i64 {
    (points * 12_700.0).round() as i64
}

fn frame(area: Area) -> String {
    let [x, y, width, height] = [area.x, area.y, area.width, area.height].map(units);
    format!(r#"<a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/>"#)
}

/// Text ready for the file. XML has no control characters.
fn escape(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    quick_xml::escape::escape(&clean).into_owned()
}

fn fill(color: &str) -> String {
    format!(r#"<a:solidFill><a:schemeClr val="{color}"/></a:solidFill>"#)
}

/// `size` only when it differs from the layout.
fn run(text: &str, size: Option<f32>, style: &str, color: &str) -> String {
    let size = size.map_or_else(String::new, |size| {
        format!(r#" sz="{}""#, (size * 100.0) as u32)
    });
    let color = if color.is_empty() {
        String::new()
    } else {
        fill(color)
    };
    let lines: Vec<String> = tie_signs(text)
        .split('\n')
        .map(|line| {
            format!(
                "<a:r><a:rPr{size}{style}>{color}</a:rPr><a:t>{}</a:t></a:r>",
                escape(line)
            )
        })
        .collect();
    lines.join("<a:br/>")
}

fn title_text(text: &str, sizes: [f32; 3], area: Area) -> Result<String> {
    let size = sizes
        .into_iter()
        .find(|size| text_height(text, true, *size, area.width) <= area.height)
        .ok_or_else(|| anyhow!("has a title that is too long: two lines at most."))?;
    Ok(format!(
        "<a:p>{}</a:p>",
        run(text, (size < sizes[0]).then_some(size), "", "")
    ))
}

fn paragraph(line: &Line, size: f32) -> String {
    let mark = match line.mark {
        Mark::None => "<a:buNone/>",
        Mark::Bullet => {
            r#"<a:buClr><a:schemeClr val="accent1"/></a:buClr><a:buFont typeface="Arial"/><a:buChar char="•"/>"#
        }
        Mark::Number => {
            r#"<a:buClr><a:schemeClr val="accent1"/></a:buClr><a:buFont typeface="+mj-lt"/><a:buAutoNum type="arabicPeriod"/>"#
        }
    };
    let color = if line.heading { "accent1" } else { "" };
    let runs: String = line
        .runs
        .iter()
        .map(|piece| {
            let bold = if piece.bold || line.heading {
                r#" b="1""#
            } else {
                ""
            };
            let italic = if piece.italic { r#" i="1""# } else { "" };
            run(&piece.text, Some(size), &format!("{bold}{italic}"), color)
        })
        .collect();
    let indent = units(indent(line.mark, size));
    format!(
        r#"<a:p><a:pPr marL="{indent}" indent="{}"><a:spcBef><a:spcPts val="{}"/></a:spcBef>{mark}</a:pPr>{runs}</a:p>"#,
        -indent,
        (space_before(size) * 100.0) as u32
    )
}

fn cell(text: &str, head: bool, size: f32) -> String {
    let (style, color, back) = if head {
        (r#" b="1""#, "bg1", fill("accent1"))
    } else {
        ("", "", "<a:noFill/>".into())
    };
    let text = run(text, Some(size), style, color);
    let sides: String = ["lnL", "lnR", "lnT"]
        .iter()
        .map(|side| format!(r#"<a:{side} w="0"><a:noFill/></a:{side}>"#))
        .collect();
    let (x, y) = (units(CELL_PADDING.0), units(CELL_PADDING.1));
    format!(
        r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p>{text}</a:p></a:txBody><a:tcPr marL="{x}" marR="{x}" marT="{y}" marB="{y}" anchor="ctr">{sides}<a:lnB w="9525"><a:solidFill><a:srgbClr val="D9D9D9"/></a:solidFill></a:lnB>{back}</a:tcPr></a:tc>"#
    )
}

struct Picture {
    width: f32,
    height: f32,
    /// Degrees, clockwise: a phone saves its photos lying down and says how to turn them, PowerPoint does not look.
    turn: u32,
}

fn picture(space: &Path, path: &str) -> Result<(&'static str, Vec<u8>, Picture)> {
    let file = resolve_inside(space, Path::new(path))?;
    if fs::metadata(&file)?.len() > MAX_FILE_BYTES {
        bail!("uses a picture that is too large.");
    }
    let bytes = fs::read(&file).context("uses a picture that cannot be opened.")?;
    let extension = match imagesize::image_type(&bytes) {
        Ok(imagesize::ImageType::Png) => "png",
        Ok(imagesize::ImageType::Jpeg) => "jpeg",
        Ok(imagesize::ImageType::Gif) => "gif",
        _ => bail!("uses a picture that is not PNG, JPEG or GIF."),
    };
    let size = imagesize::blob_size(&bytes).context("uses a damaged picture.")?;
    let orientation = exif::Reader::new()
        .read_from_container(&mut Cursor::new(&bytes))
        .ok()
        .and_then(|exif| {
            exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
                .value
                .get_uint(0)
        });
    let turn = match orientation {
        Some(3) => 180,
        Some(6) => 90,
        Some(8) => 270,
        _ => 0,
    };
    Ok((
        extension,
        bytes,
        Picture {
            width: size.width as f32,
            height: size.height as f32,
            turn,
        },
    ))
}

/// The colour asked for, dark enough for white text.
fn main_color(asked: Option<&str>) -> Result<String> {
    let asked = asked.unwrap_or(DEFAULT_COLOR).trim_start_matches('#');
    let value = u32::from_str_radix(asked, 16)
        .ok()
        .filter(|_| asked.len() == 6)
        .with_context(|| format!("\"{asked}\" is not a colour. Write it like 2F5D50."))?;
    let mut parts = [value >> 16, value >> 8, value].map(|part| (part & 0xFF) as f32 / 255.0);
    while contrast_with_white(parts) < 4.5 {
        parts = parts.map(|part| part * 0.95);
    }
    Ok(hex(parts))
}

fn hex(parts: [f32; 3]) -> String {
    parts
        .iter()
        .map(|part| format!("{:02X}", (part * 255.0).round() as u8))
        .collect()
}

fn contrast_with_white(parts: [f32; 3]) -> f32 {
    let [red, green, blue] = parts.map(|part| {
        if part <= 0.040_45 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    1.05 / (0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05)
}

/// The same colour, almost white.
fn tint(color: &str) -> String {
    let value = u32::from_str_radix(color, 16).unwrap_or_default();
    hex([value >> 16, value >> 8, value]
        .map(|part| 1.0 - (1.0 - (part & 0xFF) as f32 / 255.0) * 0.1))
}

/// A short line in the main colour, near the title.
fn accent_line(y: f32, color: &str) -> String {
    let place = Area {
        x: MARGIN,
        y,
        width: 48.0,
        height: 4.0,
    };
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="20" name="Line"/><p:cNvSpPr/><p:nvPr userDrawn="1"/></p:nvSpPr><p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{}<a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>"#,
        frame(place),
        fill(color)
    )
}

/// A place for a text in the master or a layout.
fn place(
    id: u8,
    name: &str,
    kind: &str,
    area: Area,
    body: &str,
    style: &str,
    text: &str,
) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr lIns="0" tIns="0" rIns="0" bIns="0"{body}/><a:lstStyle>{style}</a:lstStyle>{text}</p:txBody></p:sp>"#,
        frame(area)
    )
}

const SAMPLE: &str = "<a:p><a:r><a:rPr/><a:t>…</a:t></a:r></a:p>";

fn number_place() -> String {
    let area = Area {
        x: MARGIN + TEXT_WIDTH - 60.0,
        y: 508.0,
        width: 60.0,
        height: 16.0,
    };
    let style = r#"<a:lvl1pPr algn="r"><a:defRPr sz="1100"><a:solidFill><a:srgbClr val="8A8A8A"/></a:solidFill></a:defRPr></a:lvl1pPr>"#;
    place(
        4,
        "Number",
        SLIDE_NUMBER,
        area,
        "",
        style,
        &number_field("‹#›"),
    )
}

fn master(layouts: usize) -> String {
    let title = place(
        2,
        "Title",
        r#"type="title""#,
        TITLE,
        r#" anchor="b""#,
        "",
        SAMPLE,
    );
    let body = place(
        3,
        "Content",
        r#"type="body" idx="1""#,
        CONTENT,
        "",
        "",
        SAMPLE,
    );
    let ids: String = (1..=layouts)
        .map(|number| {
            format!(
                r#"<p:sldLayoutId id="{}" r:id="rId{number}"/>"#,
                2_147_483_648_u32 + number as u32
            )
        })
        .collect();
    let levels: String = (1..=5)
        .map(|level| {
            let indent = units(24.0);
            format!(
                r#"<a:lvl{level}pPr marL="{}" indent="-{indent}" algn="l"><a:spcBef><a:spcPts val="{}"/></a:spcBef><a:buClr><a:schemeClr val="accent1"/></a:buClr><a:buFont typeface="Arial"/><a:buChar char="•"/><a:defRPr sz="{}" kern="1200">{}<a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{level}pPr>"#,
                indent * level,
                1000 - 100 * level,
                2600 - 200 * level,
                fill("tx1")
            )
        })
        .collect();
    format!(
        r#"<p:sldMaster {NAMESPACES}><p:cSld><p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}{}{title}{body}{}</p:spTree></p:cSld>{COLORS}<p:sldLayoutIdLst>{ids}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn="l"><a:lnSpc><a:spcPct val="95000"/></a:lnSpc><a:buNone/><a:defRPr sz="3400" b="1" kern="1200">{}<a:latin typeface="+mj-lt"/><a:ea typeface="+mj-ea"/><a:cs typeface="+mj-cs"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{levels}</p:bodyStyle><p:otherStyle>{}</p:otherStyle></p:txStyles></p:sldMaster>"#,
        fill("bg1"),
        accent_line(114.0, "accent1"),
        number_place(),
        fill("tx1"),
        other_text(),
    )
}

/// Texts outside of the places of the layouts: tables, and what the user adds.
fn other_text() -> String {
    format!(
        r#"<a:lvl1pPr algn="l"><a:defRPr sz="1800" kern="1200">{}<a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr>"#,
        fill("tx1")
    )
}

const COLORS: &str = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;

/// In the order of `Layout`.
fn layouts() -> Vec<String> {
    let big = |size: f32, color: &str| {
        let size = (size * 100.0) as u32;
        format!(
            r#"<a:lvl1pPr marL="0" indent="0" algn="l"><a:buNone/><a:defRPr sz="{size}">{}</a:defRPr></a:lvl1pPr>"#,
            fill(color)
        )
    };
    let title = |area, size, color| {
        place(
            2,
            "Title",
            r#"type="title""#,
            area,
            r#" anchor="b""#,
            &big(size, color),
            SAMPLE,
        )
    };
    let content = |id: u8, area| {
        place(
            id + 10,
            "Content",
            &format!(r#"idx="{id}""#),
            area,
            "",
            "",
            SAMPLE,
        )
    };
    let plain_title = || title(TITLE, TITLE_SIZES[0], "tx1");
    let layout = |name: &str, kind: &str, color: Option<&str>, shapes: String| {
        let (own, back) = color.map_or(("", String::new()), |color| {
            (
                r#" showMasterSp="0""#,
                format!(
                    "<p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg>",
                    fill(color)
                ),
            )
        });
        format!(
            r#"<p:sldLayout {NAMESPACES}{own} type="{kind}" preserve="1"><p:cSld name="{name}">{back}<p:spTree>{GROUP}{shapes}</p:spTree></p:cSld>{SAME_COLORS}</p:sldLayout>"#
        )
    };
    let opening = [
        accent_line(314.0, "bg2"),
        place(
            2,
            "Title",
            r#"type="ctrTitle""#,
            OPENING,
            r#" anchor="b""#,
            &big(OPENING_SIZES[0], "bg1"),
            SAMPLE,
        ),
        place(
            3,
            "Subtitle",
            r#"type="subTitle" idx="1""#,
            SUBTITLE,
            "",
            &big(22.0, "bg2"),
            SAMPLE,
        ),
    ];
    let section = [
        accent_line(314.0, "accent1"),
        title(SECTION, SECTION_SIZES[0], "accent1"),
    ];
    vec![
        layout("Title Slide", "title", Some("accent1"), opening.concat()),
        layout("Section", "titleOnly", Some("bg2"), section.concat()),
        layout(
            "Title and Content",
            "obj",
            None,
            [plain_title(), content(1, CONTENT), number_place()].concat(),
        ),
        layout(
            "Two Content",
            "twoObj",
            None,
            [
                plain_title(),
                content(1, LEFT),
                content(2, RIGHT),
                number_place(),
            ]
            .concat(),
        ),
        layout(
            "Title Only",
            "titleOnly",
            None,
            [plain_title(), number_place()].concat(),
        ),
    ]
}

/// The page that holds what the speaker says, under a small view of the slide. Without `text`, its master.
fn notes_page(kind: &str, text: Option<&str>) -> String {
    let view = Area {
        x: 90.0,
        y: 54.0,
        width: 360.0,
        height: 202.5,
    };
    let body = Area {
        x: 54.0,
        y: 288.0,
        width: 432.0,
        height: 378.0,
    };
    let paragraphs: String = text
        .unwrap_or("…")
        .split('\n')
        .map(|line| format!("<a:p>{}</a:p>", run(line, None, "", "")))
        .collect();
    let end = if text.is_some() { SAME_COLORS } else { COLORS };
    format!(
        r#"<p:{kind} {NAMESPACES}><p:cSld><p:spTree>{GROUP}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:sp>{}</p:spTree></p:cSld>{end}</p:{kind}>"#,
        frame(view),
        place(
            3,
            "Notes",
            r#"type="body" idx="1""#,
            body,
            "",
            "",
            &paragraphs
        )
    )
}

/// The file being written: a zip of XML parts, with the list of their types.
struct Package {
    zip: ZipWriter<Cursor<Vec<u8>>>,
    types: String,
}

impl Package {
    fn new() -> Package {
        Package {
            zip: ZipWriter::new(Cursor::new(Vec::new())),
            types: String::new(),
        }
    }

    fn add(&mut self, path: &str, bytes: &[u8]) -> Result<()> {
        self.zip.start_file(path, SimpleFileOptions::default())?;
        self.zip.write_all(bytes)?;
        Ok(())
    }

    fn xml(&mut self, path: &str, xml: &str) -> Result<()> {
        self.add(
            path,
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{xml}")
                .as_bytes(),
        )
    }

    /// A part of the presentation and its relations, `rId1` first.
    fn part(&mut self, path: &str, kind: &str, xml: &str, relations: &[Relation]) -> Result<()> {
        self.types += &format!(
            r#"<Override PartName="/{path}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.{kind}+xml"/>"#
        );
        self.xml(path, xml)?;
        let (folder, name) = path.rsplit_once('/').context("every part is in a folder")?;
        self.relations(&format!("{folder}/_rels/{name}.rels"), relations)
    }

    fn relations(&mut self, path: &str, relations: &[Relation]) -> Result<()> {
        let links: String = relations
            .iter()
            .enumerate()
            .map(|(index, (kind, target))| {
                format!(
                    r#"<Relationship Id="rId{}" Type="{RELATIONS}/{kind}" Target="{target}"/>"#,
                    index + 1
                )
            })
            .collect();
        self.xml(
            path,
            &format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{links}</Relationships>"#),
        )
    }

    fn theme(&mut self, number: u8, color: &str) -> Result<()> {
        let path = format!("ppt/theme/theme{number}.xml");
        self.types += &format!(
            r#"<Override PartName="/{path}" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#
        );
        let light = tint(color);
        let colors: String = [
            ("dk1", "262626"),
            ("lt1", "FFFFFF"),
            ("dk2", color),
            ("lt2", light.as_str()),
            ("accent1", color),
            ("accent2", "D98E4A"),
            ("accent3", "5B8DB8"),
            ("accent4", "C1554E"),
            ("accent5", "8A7BB5"),
            ("accent6", "7F8C8D"),
            ("hlink", color),
            ("folHlink", "7F8C8D"),
        ]
        .iter()
        .map(|(name, value)| format!(r#"<a:{name}><a:srgbClr val="{value}"/></a:{name}>"#))
        .collect();
        let font = r#"<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>"#;
        let plain = fill("phClr");
        let line = format!(r#"<a:ln w="9525">{plain}</a:ln>"#);
        let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
        self.xml(
            &path,
            &format!(
                r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Claake"><a:themeElements><a:clrScheme name="Claake">{colors}</a:clrScheme><a:fontScheme name="Claake"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="Claake"><a:fillStyleLst>{}</a:fillStyleLst><a:lnStyleLst>{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
                plain.repeat(3),
                line.repeat(3),
                effect.repeat(3),
                plain.repeat(3)
            ),
        )
    }

    fn finish(mut self, title: Option<&str>) -> Result<Vec<u8>> {
        self.xml(
            "docProps/core.xml",
            &format!(
                r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
                escape(title.unwrap_or_default())
            ),
        )?;
        self.xml(
            "_rels/.rels",
            &format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELATIONS}/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
            ),
        )?;
        let types = format!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/>{}<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#,
            self.types
        );
        self.xml("[Content_Types].xml", &types)?;
        Ok(self.zip.finish()?.into_inner())
    }
}

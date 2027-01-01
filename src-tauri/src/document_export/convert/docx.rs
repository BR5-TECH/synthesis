//! The `docx` writer of an export, built on `docx-rs` (DXP-FR-CPPT).
//!
//! It writes the block model as Word paragraphs and tables. A top-level
//! alignment is the paragraph alignment of a text block and the table
//! alignment of a box (DXP-FR-ERZY). A spacer is an empty paragraph of exact
//! height (DXP-FR-YVIV).
//!
//! The document names Arial for the body and Courier New for code
//! (DXP-FR-OSRE). The sizes and the spaces come from `super::typography`
//! (DXP-FR-ODVI, DXP-FR-RBAQ). A picture fits its page, and a wide diagram
//! goes on a landscape page (`super::docx_page`, DXP-FR-HKFT, DXP-FR-LQWZ).

use docx_rs::{
    AlignmentType, BorderType, Docx, Hyperlink, HyperlinkType, LineSpacing, LineSpacingType,
    Paragraph, ParagraphBorder, ParagraphBorderPosition, ParagraphBorders, ParagraphChild, Pic,
    Run, RunFonts, Shading, Style, StyleType, Table, TableAlignmentType, TableBorder,
    TableBorderPosition, TableCell, TableCellMargins, TableRow, WidthType,
};

use super::docx_page::{self as page, Orientation, PageBox, PageSetup};
use super::model::{plain_text, Align, Block, Document, Inline, ListItem};
use super::typography as ty;
use super::{Assets, Picture};

/// DXP-FR-OSRE: the body font and the code font.
pub(super) const BODY_FONT: &str = "Arial";
pub(super) const MONO: &str = "Courier New";
/// The colour of the light lines: table borders, the quote bar, and a rule.
const LINE_COLOR: &str = "D0D0D0";
/// The colour of quoted text.
const MUTED_COLOR: &str = "666666";
/// The fill of a code block, a code span, and a table header.
const SUNKEN_FILL: &str = "F3F3F3";
pub(super) const INDENT_TWIPS: i32 = 360;

/// The body text size, in half-points.
fn body_half_points() -> usize {
    ty::half_points(ty::BODY_PT)
}

/// DXP-FR-YVIV: one body line height, in twentieths of a point.
fn body_line_twips() -> i32 {
    (ty::BODY_PT * ty::BODY_LINE_HEIGHT * 20.0).round() as i32
}

/// The spacing of a paragraph: the space before and after it, in points, and
/// its line height as a multiple of the font size.
fn spacing(before_pt: f32, after_pt: f32, line: f32) -> LineSpacing {
    LineSpacing::new()
        .line_rule(LineSpacingType::Auto)
        .line(ty::auto_line(line))
        .before(ty::twips(before_pt))
        .after(ty::twips(after_pt))
}

/// An empty paragraph of exact height, with no space before or after it.
fn gap(height_twips: i32) -> Paragraph {
    let spacing =
        LineSpacing::new().line_rule(LineSpacingType::Exact).line(height_twips).before(0).after(0);
    Paragraph::new().line_spacing(spacing)
}

fn fonts(name: &str) -> RunFonts {
    RunFonts::new().ascii(name).hi_ansi(name).cs(name).east_asia(name)
}

/// A run of body text. Each run names its font and size, because some
/// readers of `.docx` files ignore the document defaults.
fn body_run(text: &str) -> Run {
    Run::new().add_text(text).fonts(fonts(BODY_FONT)).size(body_half_points())
}

/// A paragraph of body text, with its spacing stated on the paragraph.
fn body_paragraph() -> Paragraph {
    Paragraph::new().line_spacing(spacing(0.0, ty::PARAGRAPH_AFTER_PT, ty::BODY_LINE_HEIGHT))
}

/// What the writer of one document needs: its local images and the setup
/// of its pages.
struct Cx<'a> {
    assets: &'a Assets,
    setup: &'a PageSetup,
}

impl Cx<'_> {
    /// DXP-FR-PGMR: the text width of the portrait page, in twentieths of a
    /// point.
    fn text_width_twips(&self) -> usize {
        self.setup.text_width_twips(Orientation::Portrait) as usize
    }
}

/// The widths of the columns of a table at the text width, in twentieths of a
/// point, in proportion to `shares`.
fn grid(shares: &[usize], width: usize) -> Vec<usize> {
    let total: usize = shares.iter().sum::<usize>().max(1);
    shares.iter().map(|share| width * share / total).collect()
}

/// DXP-FR-IJOH: a table at the text width, with light borders and padded
/// cells, as the editor shows it. `columns` is its grid (`grid`); each reader
/// of the file sizes the columns from it.
fn boxed(table: Table, columns: Vec<usize>, width: usize) -> Table {
    let positions = [
        TableBorderPosition::Top,
        TableBorderPosition::Left,
        TableBorderPosition::Bottom,
        TableBorderPosition::Right,
        TableBorderPosition::InsideH,
        TableBorderPosition::InsideV,
    ];
    let table = positions.into_iter().fold(table, |t, position| {
        t.set_border(TableBorder::new(position).color(LINE_COLOR).size(4))
    });
    table
        .width(width, WidthType::Dxa)
        .set_grid(columns)
        .margins(TableCellMargins::new().margin(60, 120, 60, 120))
}

/// A border set that holds `border` alone. `docx-rs` starts a paragraph's
/// borders as a box on all four sides, so the set starts empty.
fn only(border: ParagraphBorder) -> ParagraphBorders {
    ParagraphBorders::with_empty().set(border)
}

/// A quoted paragraph: grey italic text behind a light bar, as in the editor.
fn quoted(mut p: Paragraph) -> Paragraph {
    p.children = std::mem::take(&mut p.children)
        .into_iter()
        .map(|child| match child {
            ParagraphChild::Run(run) => {
                ParagraphChild::Run(Box::new(run.italic().color(MUTED_COLOR)))
            }
            other => other,
        })
        .collect();
    let bar = ParagraphBorder::new(ParagraphBorderPosition::Left)
        .val(BorderType::Single)
        .size(12)
        .space(8)
        .color(LINE_COLOR);
    p.property = std::mem::take(&mut p.property).set_borders(only(bar));
    p
}

/// DXP-FR-OSRE / DXP-FR-ODVI: the document defaults. Every paragraph is set
/// in Arial at the body size, with the body line height and the space after a
/// paragraph, unless it states its own spacing.
fn new_document() -> Docx {
    let docx = Docx::new()
        .default_fonts(fonts(BODY_FONT))
        .default_size(body_half_points())
        .default_line_spacing(spacing(0.0, ty::PARAGRAPH_AFTER_PT, ty::BODY_LINE_HEIGHT));
    (1..=6u8).fold(docx, |docx, level| docx.add_style(heading_style(level)))
}

/// DXP-FR-YXBY: the id of the Word heading style of `level`.
fn heading_style_id(level: u8) -> String {
    format!("Heading{}", level.clamp(1, 6))
}

/// DXP-FR-YXBY: the outline level of a heading of `level`, from 0 for H1.
fn outline_level(level: u8) -> usize {
    usize::from(level.clamp(1, 6)) - 1
}

/// DXP-FR-YXBY: the Word heading style of `level`, with the look of its
/// level (DXP-FR-ODVI) and its outline level, so Word lists the heading in
/// its navigation pane and in a table of contents.
fn heading_style(level: u8) -> Style {
    let look = ty::heading(level);
    Style::new(heading_style_id(level), StyleType::Paragraph)
        .name(format!("heading {level}"))
        .based_on("Normal")
        .next("Normal")
        .q_format(true)
        .fonts(fonts(BODY_FONT))
        .size(ty::half_points(look.size_pt))
        .bold()
        .line_spacing(spacing(look.before_pt, look.after_pt, ty::HEADING_LINE_HEIGHT))
        .outline_lvl(outline_level(level))
}

/// DXP-FR-CPPT: the bytes of the `.docx` file of `doc`, with the pages of
/// `setup` (DXP-FR-PGMR, DXP-FR-LQWZ).
pub fn write(doc: &Document, images: &Assets, setup: &PageSetup) -> Result<Vec<u8>, String> {
    let cx = &Cx { assets: images, setup };
    let mut parts = Vec::new();
    for top in &doc.blocks {
        for part in block_parts(&top.block, top.align, 0, cx) {
            match part {
                // DXP-FR-RBAQ: a table has no space after it of its own, so
                // an empty paragraph of that height follows it.
                Part::Table(t) => {
                    parts.push(Part::Table(t));
                    parts.push(para(gap(ty::twips(ty::BLOCK_AFTER_PT) as i32)));
                }
                other => parts.push(other),
            }
        }
    }
    let (body, last) = sections(parts, setup);
    let mut docx = body.into_iter().fold(new_document(), |docx, part| match part {
        Part::Table(t) => docx.add_table(*t),
        Part::Paragraph(p) | Part::Landscape(p) | Part::PageBreak(p) => docx.add_paragraph(*p),
    });
    // DXP-FR-PGMR, DXP-FR-LQWZ: the body section is the last section of the
    // document.
    docx.document.section_property = setup.section(last);
    let mut out = std::io::Cursor::new(Vec::new());
    docx.build().pack(&mut out).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

enum Part {
    Paragraph(Box<Paragraph>),
    Table(Box<Table>),
    /// DXP-FR-LQWZ: the paragraph of a diagram on a landscape page.
    Landscape(Box<Paragraph>),
    /// DXP-FR-SEDX: the paragraph of a page break.
    PageBreak(Box<Paragraph>),
}

/// DXP-FR-LQWZ: put each run of landscape diagrams in a landscape section of
/// its own. Returns the parts, each section ended by the section properties
/// on its last paragraph, and the orientation of the last section, which the
/// body carries.
///
/// A section break starts a new page, so a page break next to one is dropped:
/// it would add a page with nothing on it (DXP-FR-RWWA).
fn sections(parts: Vec<Part>, setup: &PageSetup) -> (Vec<Part>, Orientation) {
    let mut out: Vec<Part> = Vec::new();
    let mut current = Orientation::Portrait;
    for part in parts {
        match part {
            Part::Landscape(p) => {
                if current == Orientation::Portrait {
                    end_section(&mut out, setup, Orientation::Portrait);
                    current = Orientation::Landscape;
                }
                out.push(Part::Paragraph(p));
            }
            Part::PageBreak(p) => {
                if current == Orientation::Landscape {
                    end_section(&mut out, setup, Orientation::Landscape);
                    current = Orientation::Portrait;
                } else {
                    out.push(Part::PageBreak(p));
                }
            }
            other => {
                if current == Orientation::Landscape {
                    end_section(&mut out, setup, Orientation::Landscape);
                    current = Orientation::Portrait;
                }
                out.push(other);
            }
        }
    }
    (out, current)
}

/// DXP-FR-LQWZ: end the section of `orientation` at the last part of `out`.
/// With nothing before, there is no section to end, so a landscape diagram
/// that is the first block opens no portrait page. A paragraph that ends a
/// section already leaves no content to end, so two landscape sections can
/// follow each other. A page break before the section end becomes the section
/// end itself.
fn end_section(out: &mut Vec<Part>, setup: &PageSetup, orientation: Orientation) {
    let section = setup.section(orientation);
    match out.last_mut() {
        None => {}
        Some(Part::Paragraph(p)) if p.property.section_property.is_some() => {}
        Some(Part::PageBreak(_)) => {
            out.pop();
            out.push(para(gap(20).section_property(section)));
        }
        Some(Part::Paragraph(p)) | Some(Part::Landscape(p)) => {
            p.property = std::mem::take(&mut p.property).section_property(section);
        }
        Some(Part::Table(_)) => out.push(para(gap(20).section_property(section))),
    }
}

fn para(p: Paragraph) -> Part {
    Part::Paragraph(Box::new(p))
}

fn paragraph_align(align: Align) -> Option<AlignmentType> {
    match align {
        Align::Left => None,
        Align::Center => Some(AlignmentType::Center),
        Align::Right => Some(AlignmentType::Right),
    }
}

fn aligned(p: Paragraph, align: Align) -> Paragraph {
    match paragraph_align(align) {
        Some(a) => p.align(a),
        None => p,
    }
}

fn block_parts(block: &Block, align: Align, depth: i32, cx: &Cx<'_>) -> Vec<Part> {
    let indent = |p: Paragraph| {
        if depth > 0 {
            p.indent(Some(depth * INDENT_TWIPS), None, None, None)
        } else {
            p
        }
    };
    match block {
        Block::Heading { level, inlines } => {
            let look = ty::heading(*level);
            let size = ty::half_points(look.size_pt);
            let style = RunStyle { bold: true, size: Some(size), ..RunStyle::default() };
            // DXP-FR-YXBY: the paragraph is a Word heading. Its runs also
            // carry the look, for readers that ignore styles.
            let p = Paragraph::new()
                .style(&heading_style_id(*level))
                .outline_lvl(outline_level(*level))
                .keep_next(true)
                .line_spacing(spacing(look.before_pt, look.after_pt, ty::HEADING_LINE_HEIGHT));
            let p = add_inlines(p, inlines, style, cx);
            vec![para(indent(aligned(p, align)))]
        }
        Block::Paragraph(inlines) => {
            let p = add_inlines(body_paragraph(), inlines, RunStyle::default(), cx);
            vec![para(indent(aligned(p, align)))]
        }
        Block::Code { text, .. } => vec![code_box(text, align, cx)],
        Block::Diagram { source, image, .. } => match image {
            Some(picture) if super::diagrams::png_size(&picture.png).is_some() => {
                // DXP-FR-HKFT, DXP-FR-LQWZ: the diagram fits the page it
                // goes on, less the indent of its paragraph. Its paragraph
                // has a single line, so the line of the picture is as tall as
                // the picture.
                let indent_twips = (depth.max(0) * INDENT_TWIPS) as u32;
                let orientation = cx.setup.diagram_orientation(picture, indent_twips);
                let frame = cx.setup.page_box(orientation).indented(indent_twips);
                let run = Run::new().add_image(pic(picture, frame));
                let p = Paragraph::new().line_spacing(spacing(0.0, ty::PARAGRAPH_AFTER_PT, 1.0));
                let p = Box::new(indent(aligned(p.add_run(run), align)));
                match orientation {
                    Orientation::Portrait => vec![Part::Paragraph(p)],
                    Orientation::Landscape => vec![Part::Landscape(p)],
                }
            }
            _ => vec![code_box(source, align, cx)],
        },
        Block::List { start, items } => {
            list_parts(*start, items, align, depth, list_end_space(depth), cx)
        }
        Block::Quote(inner) => inner
            .iter()
            .flat_map(|b| block_parts(b, align, depth + 1, cx))
            .map(|part| match part {
                Part::Paragraph(p) => para(quoted(*p)),
                Part::Landscape(p) => Part::Landscape(Box::new(quoted(*p))),
                other => other,
            })
            .collect(),
        Block::Table { aligns, header, rows } => {
            vec![Part::Table(Box::new(table(aligns, header, rows, align, cx)))]
        }
        Block::Rule => {
            // A thematic break is a light line across the text width, as in
            // the editor: the bottom border of an empty paragraph.
            let line = ParagraphBorder::new(ParagraphBorderPosition::Bottom)
                .val(BorderType::Single)
                .size(6)
                .space(1)
                .color(LINE_COLOR);
            let space = LineSpacing::new()
                .line_rule(LineSpacingType::Exact)
                .line(20)
                .before(ty::twips(ty::RULE_SPACE_PT))
                .after(ty::twips(ty::RULE_SPACE_PT));
            let mut p = Paragraph::new().line_spacing(space);
            p.property = std::mem::take(&mut p.property).set_borders(only(line));
            vec![para(p)]
        }
        Block::Spacer { lines } => vec![para(gap(body_line_twips() * (*lines as i32)))],
        // DXP-FR-SEDX: the block after a V1 break starts on a new page.
        Block::PageBreak => {
            let p = Paragraph::new().add_run(Run::new().add_break(docx_rs::BreakType::Page));
            vec![Part::PageBreak(Box::new(p))]
        }
        Block::Html(text) => text
            .lines()
            .map(|line| {
                let run = mono(Run::new().add_text(line)).size(ty::half_points(ty::CODE_PT));
                let p = Paragraph::new().add_run(run).line_spacing(spacing(
                    0.0,
                    0.0,
                    ty::CODE_LINE_HEIGHT,
                ));
                para(indent(aligned(p, align)))
            })
            .collect(),
        Block::Metadata(rows) => vec![Part::Table(Box::new(metadata_table(rows, cx)))],
    }
}

/// DXP-FR-RBAQ: the space after the last item of a list. A list at the top
/// level ends with the space after a block. A nested list continues its parent
/// list, so it ends with the gap between items.
fn list_end_space(depth: i32) -> f32 {
    if depth == 0 {
        ty::BLOCK_AFTER_PT
    } else {
        ty::LIST_ITEM_GAP_PT
    }
}

/// The paragraphs of a list. Each item paragraph has the gap between items
/// after it, and the last one `end_after` (DXP-FR-RBAQ). Other blocks of an
/// item keep their own spacing.
fn list_parts(
    start: Option<u64>,
    items: &[ListItem],
    align: Align,
    depth: i32,
    end_after: f32,
    cx: &Cx<'_>,
) -> Vec<Part> {
    let mut parts = Vec::new();
    let item_spacing = |after: f32| spacing(0.0, after, ty::BODY_LINE_HEIGHT);
    let indent = Some((depth + 1) * INDENT_TWIPS);
    for (i, item) in items.iter().enumerate() {
        let marker = match (item.task, start) {
            (Some(true), _) => "☑ ".to_string(),
            (Some(false), _) => "☐ ".to_string(),
            (None, Some(n)) => format!("{}. ", n + i as u64),
            (None, None) => "• ".to_string(),
        };
        let last_item = i + 1 == items.len();
        for (b, block) in item.blocks.iter().enumerate() {
            let last_block = last_item && b + 1 == item.blocks.len();
            let after = if last_block { end_after } else { ty::LIST_ITEM_GAP_PT };
            match block {
                Block::Paragraph(inlines) if b == 0 => {
                    let p = Paragraph::new().add_run(body_run(&marker));
                    let p = add_inlines(p, inlines, RunStyle::default(), cx)
                        .indent(indent, None, None, None)
                        .line_spacing(item_spacing(after));
                    parts.push(para(aligned(p, align)));
                }
                Block::List { start, items } => {
                    let end = if last_block { end_after } else { ty::LIST_ITEM_GAP_PT };
                    parts.extend(list_parts(*start, items, align, depth + 1, end, cx));
                }
                other => parts.extend(block_parts(other, align, depth + 1, cx)),
            }
        }
        if item.blocks.is_empty() {
            let after = if last_item { end_after } else { ty::LIST_ITEM_GAP_PT };
            let p = Paragraph::new()
                .add_run(body_run(&marker))
                .indent(indent, None, None, None)
                .line_spacing(item_spacing(after));
            parts.push(para(p));
        }
    }
    parts
}

/// DXP-FR-ERZY: a code block is a box, so an alignment moves the box and the
/// code text stays left-aligned.
fn code_box(text: &str, align: Align, cx: &Cx<'_>) -> Part {
    let mut cell = TableCell::new()
        .shading(Shading::new().fill(SUNKEN_FILL))
        .width(cx.text_width_twips(), WidthType::Dxa);
    for line in text.split('\n') {
        let run = mono(Run::new().add_text(line)).size(ty::half_points(ty::CODE_PT));
        let p = Paragraph::new().add_run(run).line_spacing(cell_spacing(ty::CODE_LINE_HEIGHT));
        cell = cell.add_paragraph(p);
    }
    let width = cx.text_width_twips();
    let table = boxed(Table::new(vec![TableRow::new(vec![cell])]), grid(&[1], width), width);
    Part::Table(Box::new(table_align(table, align)))
}

fn table_align(table: Table, align: Align) -> Table {
    match align {
        Align::Left => table,
        Align::Center => table.align(TableAlignmentType::Center),
        Align::Right => table.align(TableAlignmentType::Right),
    }
}

fn table(
    aligns: &[Align],
    header: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    align: Align,
    cx: &Cx<'_>,
) -> Table {
    let count = header.len().max(rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
    let columns = grid(&vec![1; count], cx.text_width_twips());
    let cell = |inlines: &[Inline], col: usize, bold: bool| {
        let style = RunStyle { bold, ..RunStyle::default() };
        let p = Paragraph::new().line_spacing(cell_spacing(ty::BODY_LINE_HEIGHT));
        let p = add_inlines(p, inlines, style, cx);
        let p = aligned(p, aligns.get(col).copied().unwrap_or(Align::Left));
        let width = columns.get(col).copied().unwrap_or(columns[0]);
        let cell = TableCell::new().add_paragraph(p).width(width, WidthType::Dxa);
        if bold {
            cell.shading(Shading::new().fill(SUNKEN_FILL))
        } else {
            cell
        }
    };
    let mut table_rows =
        vec![TableRow::new(header.iter().enumerate().map(|(i, c)| cell(c, i, true)).collect())];
    for row in rows {
        table_rows
            .push(TableRow::new(row.iter().enumerate().map(|(i, c)| cell(c, i, false)).collect()));
    }
    table_align(boxed(Table::new(table_rows), columns.clone(), cx.text_width_twips()), align)
}

/// DXP-FR-RPPW: the key in bold and the value in normal weight.
fn metadata_table(rows: &[(String, String)], cx: &Cx<'_>) -> Table {
    let columns = grid(&[3, 7], cx.text_width_twips());
    let rows = rows
        .iter()
        .map(|(key, value)| {
            let cell_paragraph =
                || Paragraph::new().line_spacing(cell_spacing(ty::BODY_LINE_HEIGHT));
            let key_cell = TableCell::new()
                .width(columns[0], WidthType::Dxa)
                .shading(Shading::new().fill(SUNKEN_FILL))
                .add_paragraph(cell_paragraph().add_run(body_run(key).bold()));
            let mut value_cell = TableCell::new().width(columns[1], WidthType::Dxa);
            for line in value.split('\n') {
                value_cell = value_cell.add_paragraph(cell_paragraph().add_run(body_run(line)));
            }
            TableRow::new(vec![key_cell, value_cell])
        })
        .collect();
    boxed(Table::new(rows), columns, cx.text_width_twips())
}

#[derive(Clone, Copy, Default)]
struct RunStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    size: Option<usize>,
}

/// The spacing of a paragraph in a table cell: no space before or after it,
/// so a cell holds its lines and the cell padding alone.
fn cell_spacing(line: f32) -> LineSpacing {
    spacing(0.0, 0.0, line)
}

fn styled(text: &str, style: RunStyle) -> Run {
    // DXP-FR-RBAQ: inline code has the size of the text around it.
    let size = style.size.unwrap_or_else(body_half_points);
    let mut run = Run::new().add_text(text).fonts(fonts(BODY_FONT)).size(size);
    if style.bold {
        run = run.bold();
    }
    if style.italic {
        run = run.italic();
    }
    if style.strike {
        run = run.strike();
    }
    if style.code {
        run = mono(run).shading(Shading::new().fill(SUNKEN_FILL));
    }
    run
}

/// DXP-FR-OSRE: code text is set in Courier New, for every script.
fn mono(run: Run) -> Run {
    run.fonts(fonts(MONO))
}

fn add_inlines(mut p: Paragraph, inlines: &[Inline], style: RunStyle, cx: &Cx<'_>) -> Paragraph {
    for inline in inlines {
        p = match inline {
            Inline::Text(t) => p.add_run(styled(t, style)),
            Inline::Code(t) => p.add_run(styled(t, RunStyle { code: true, ..style })),
            Inline::Emphasis(c) => add_inlines(p, c, RunStyle { italic: true, ..style }, cx),
            Inline::Strong(c) => add_inlines(p, c, RunStyle { bold: true, ..style }, cx),
            Inline::Strike(c) => add_inlines(p, c, RunStyle { strike: true, ..style }, cx),
            Inline::Link { url, children } => {
                let run = styled(&plain_text(children), style).color("0563C1").underline("single");
                p.add_hyperlink(Hyperlink::new(url.as_str(), HyperlinkType::External).add_run(run))
            }
            Inline::Image { url, alt } => match cx.assets.images.get(url) {
                Some(picture) => p.add_run(
                    Run::new().add_image(pic(picture, cx.setup.page_box(Orientation::Portrait))),
                ),
                None => p.add_run(styled(&format!("[{alt}]"), RunStyle { italic: true, ..style })),
            },
            Inline::SoftBreak => p.add_run(styled(" ", style)),
            Inline::HardBreak => p.add_run(Run::new().add_break(docx_rs::BreakType::TextWrapping)),
        };
    }
    p
}

/// DXP-FR-HKFT: a picture at its natural size, scaled down to fit `frame`.
fn pic(picture: &Picture, frame: PageBox) -> Pic {
    let (w, h) = page::fit(picture, frame);
    Pic::new_with_dimensions(picture.png.clone(), picture.width.max(1), picture.height.max(1))
        .size(w, h)
}

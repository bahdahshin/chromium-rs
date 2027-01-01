// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_ink_text.{h,cc}`: the text of text annotations, and the
//! conversion of the text that Blink lays out into PDF text objects.
//!
//! The types of `pdf/mojom/pdf.mojom` that the conversion reads
//! (`InkTextRun`, `InkTypefaceRun`, `InkGlyphInfo`) are not in
//! `chromium-mojom`, so they are defined here with the same fields. The text
//! of a run is UTF-16, as `std::u16string` is, and is kept as `Vec<u16>`.
//!
//! The C++ CHECKs on the data of a message are answered with `None`, so that
//! the caller can reject the message. The C++ closes the pipe in that case.

use std::collections::BTreeMap;

use ui_gfx_s1::geometry::Vector2dF;
use ui_gfx_s2::geometry::RectF;
use ui_webui_s1::page_orientation::PageOrientation;
use ui_webui_s1::pdf_ink_ids::{FontId, InkLoadedTextId};

#[cfg(test)]
mod tests;

/// A color in the `0xAARRGGBB` form of `SkColor`.
pub type SkColor = u32;

/// The typeface of a text annotation. The values are saved in PDFs, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTypeface {
    SansSerif = 0,
    Serif = 1,
    Monospace = 2,
}

impl TextTypeface {
    pub const MIN_VALUE: TextTypeface = TextTypeface::SansSerif;
    pub const MAX_VALUE: TextTypeface = TextTypeface::Monospace;
}

/// The alignment of a text annotation. The values are saved in PDFs, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlignment {
    Left = 0,
    Center = 1,
    Right = 2,
}

impl TextAlignment {
    pub const MIN_VALUE: TextAlignment = TextAlignment::Left;
    pub const MAX_VALUE: TextAlignment = TextAlignment::Right;
}

/// The name of a typeface, as the frontend uses it.
pub fn text_typeface_to_string(typeface: TextTypeface) -> String {
    match typeface {
        TextTypeface::SansSerif => "sans-serif",
        TextTypeface::Serif => "serif",
        TextTypeface::Monospace => "monospace",
    }
    .to_string()
}

/// The name of an alignment, as the frontend uses it.
pub fn text_alignment_to_string(alignment: TextAlignment) -> String {
    match alignment {
        TextAlignment::Left => "left",
        TextAlignment::Center => "center",
        TextAlignment::Right => "right",
    }
    .to_string()
}

/// The styles of the text of a text annotation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextStyles {
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_strikethrough: bool,
    pub is_underline: bool,
}

/// The attributes of a text box of a text annotation.
#[derive(Clone, Debug, PartialEq)]
pub struct InkTextBoxAttributes {
    /// In CSS screen coordinates.
    pub rect: RectF,
    pub color: SkColor,
    pub css_font_size: f32,
    pub typeface: TextTypeface,
    pub alignment: TextAlignment,
    /// The orientation of the text box relative to the PDF page, in numbers of
    /// 90 degree clockwise rotations, from 0 to 3.
    pub orientation: i32,
    /// The orientation of the viewport, in 90 degree clockwise rotations, when
    /// the text annotation was committed.
    pub viewport_orientation: PageOrientation,
    pub styles: TextStyles,
    /// The text that the user typed, which is UTF-8.
    pub text: String,
}

/// A text box read from the marked page streams, with its text.
#[derive(Clone, Debug, PartialEq)]
pub struct InkTextBox {
    /// The unique text box identifier that is read from the marked content
    /// parameter `TextboxId`, which binds the text object fragments together.
    pub id: i32,
    /// The ID generated when the text was loaded. It is unique.
    pub ink_loaded_text_id: InkLoadedTextId,
    pub attributes: InkTextBoxAttributes,
}

impl InkTextBox {
    /// A text box with `id` and `attributes`. Its loaded text ID is the
    /// default.
    pub fn new(id: i32, attributes: InkTextBoxAttributes) -> Self {
        Self {
            id,
            ink_loaded_text_id: InkLoadedTextId::default(),
            attributes,
        }
    }
}

/// The text boxes of each page. The key is the 0-based page index.
pub type DocumentInkTextBoxesMap = BTreeMap<i32, Vec<InkTextBox>>;

/// One PDF text object: a run of glyphs in one typeface, on one line.
#[derive(Clone, Debug, PartialEq)]
pub struct InkTextInfo {
    pub font_id: FontId,
    pub glyphs: Vec<u32>,
    /// The position of each glyph, relative to the origin of `location`, in
    /// CSS pixels. It is on the x-axis if `is_horizontal`, and on the y-axis
    /// otherwise. It has as many entries as `glyphs`.
    pub glyph_positions: Vec<f32>,
    /// In CSS pixels, based on the top left of the screen origin.
    pub location: RectF,
    pub is_horizontal: bool,
    pub is_synthetic_bold: bool,
    pub is_synthetic_italic: bool,
    /// The UTF-16 text that the glyphs represent. Its length is not the number
    /// of glyphs in general, so a substring of it cannot be taken by glyph.
    pub text: Vec<u16>,
    /// If true, `text` is empty, and this text object is joined with the
    /// previous one for the purposes of the /ActualText span.
    ///
    /// PDFiumEngine::DrawText() sometimes ignores this when the text that
    /// this object was to join with was all ASCII. Then no /ActualText is
    /// inserted.
    pub join_prev_actualtext: bool,
}

impl InkTextInfo {
    /// A text object that is not synthetic and is not joined to the previous
    /// one.
    pub fn new(
        font_id: FontId,
        glyphs: Vec<u32>,
        glyph_positions: Vec<f32>,
        location: RectF,
        is_horizontal: bool,
        text: Vec<u16>,
    ) -> Self {
        Self {
            font_id,
            glyphs,
            glyph_positions,
            location,
            is_horizontal,
            is_synthetic_bold: false,
            is_synthetic_italic: false,
            text,
            join_prev_actualtext: false,
        }
    }

    /// A text object with the synthetic bold and italic flags and the
    /// `join_prev_actualtext` flag set as given.
    #[allow(clippy::too_many_arguments)]
    pub fn with_flags(
        font_id: FontId,
        glyphs: Vec<u32>,
        glyph_positions: Vec<f32>,
        location: RectF,
        is_horizontal: bool,
        is_synthetic_bold: bool,
        is_synthetic_italic: bool,
        text: Vec<u16>,
        join_prev_actualtext: bool,
    ) -> Self {
        Self {
            font_id,
            glyphs,
            glyph_positions,
            location,
            is_horizontal,
            is_synthetic_bold,
            is_synthetic_italic,
            text,
            join_prev_actualtext,
        }
    }
}

/// One line of text of an annotation: one or more text objects, for example
/// when the line has several typefaces.
#[derive(Clone, Debug, PartialEq)]
pub struct InkTextLine {
    /// In CSS pixels, based on the top left of the screen origin.
    pub location: RectF,
    pub text_info: Vec<InkTextInfo>,
}

impl InkTextLine {
    /// A line with `location` and the text objects `text_info`.
    pub fn new(location: RectF, text_info: Vec<InkTextInfo>) -> Self {
        Self {
            location,
            text_info,
        }
    }

    /// A line with one text object. The line has the location of the object.
    pub fn from_single(single_text_info: InkTextInfo) -> Self {
        Self {
            location: single_text_info.location,
            text_info: vec![single_text_info],
        }
    }
}

/// A glyph of a typeface run, as `pdf::mojom::InkGlyphInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkGlyphInfo {
    /// The glyph ID in the typeface.
    pub glyph: u16,
    /// The offset of the glyph from Harfbuzz.
    pub offset: Vector2dF,
    /// The cumulative advance of the glyph, from Harfbuzz.
    pub total_advance: f32,
    /// The Harfbuzz glyph cluster index of the glyph. It is an index of the
    /// UTF-16 code units of the text of the parent run.
    pub character_index: u32,
}

/// A run of glyphs in one typeface, as `pdf::mojom::InkTypefaceRun`.
#[derive(Clone, Debug, PartialEq)]
pub struct InkTypefaceRun {
    /// The ID from `SkTypeface::uniqueId()`.
    pub typeface_id: u32,
    pub glyphs: Vec<InkGlyphInfo>,
    /// True if the text is horizontal, false if it is vertical.
    pub is_horizontal: bool,
    /// Whether the text needs to be made bold or italic artificially.
    pub is_synthetic_bold: bool,
    pub is_synthetic_italic: bool,
}

/// A run of text on one line, as `pdf::mojom::InkTextRun`. It may have
/// several typefaces.
#[derive(Clone, Debug, PartialEq)]
pub struct InkTextRun {
    pub typeface_runs: Vec<InkTypefaceRun>,
    /// The location of the run, in physical pixels.
    pub location: RectF,
    pub text: Vec<u16>,
}

/// The glyph data that the conversion keeps alongside each glyph.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ExtraGlyphInfo {
    offset: f32,
    character_index: u32,
}

/// `std::u16string::substr(start, count)`: the code units from `start`, at most
/// `count` of them. `None` if `start` is past the end.
fn substr(text: &[u16], start: usize, count: usize) -> Option<Vec<u16>> {
    if start > text.len() {
        return None;
    }
    let end = start.saturating_add(count).min(text.len());
    Some(text.get(start..end)?.to_vec())
}

/// Makes a text object of the glyphs `start..end` of `input`, with the
/// `location` cut so that it covers only those glyphs. `glyph_info` has one
/// entry per glyph of `input`.
///
/// The text is taken by the character indices of the glyphs. Normally `start`
/// and `end` are glyph cluster boundaries, where the character index changes,
/// so that the text keeps its alignment with the glyphs.
///
/// When `start` and `end` are in the same glyph cluster, the result has empty
/// text and `join_prev_actualtext` set. The sequence of such pieces ends with
/// a piece whose `end` is a cluster boundary. That piece holds the whole text
/// of the cluster, and [`process_join_prev_actualtext`] moves it to the first
/// piece of the sequence.
///
/// `glyph_info` must have ascending character indices, from its first glyph to
/// its last. Right-to-left text is therefore in logical order.
fn make_substr_text_info(
    input: &InkTextInfo,
    y_offset: f32,
    glyph_info: &[ExtraGlyphInfo],
    start: usize,
    end: usize,
) -> Option<InkTextInfo> {
    let glyph_count = input.glyphs.len();
    if start >= glyph_count || end > glyph_count || start >= end {
        return None;
    }
    if glyph_count != input.glyph_positions.len() || glyph_count != glyph_info.len() {
        return None;
    }
    if glyph_info.first()?.character_index > glyph_info.last()?.character_index {
        return None;
    }

    let left = *input.glyph_positions.get(start)?;
    let right = if end < input.glyph_positions.len() {
        *input.glyph_positions.get(end)?
    } else {
        input.location.width()
    };
    let glyphs = input.glyphs.get(start..end)?.to_vec();
    let glyph_positions = input
        .glyph_positions
        .get(start..end)?
        .iter()
        .map(|&pos| pos - left)
        .collect();
    let location = RectF::from_xywh(
        input.location.x() + left,
        input.location.y() + y_offset,
        right - left,
        input.location.height(),
    );

    let start_char = glyph_info.get(start)?.character_index as usize;
    let end_char = if end == glyph_info.len() {
        input.text.len()
    } else {
        glyph_info.get(end)?.character_index as usize
    };
    let num_chars = end_char.wrapping_sub(start_char);

    // This is true when the new text object is a split inside a glyph cluster
    // that does not end the string. All but the last piece of such a run have
    // empty text and this flag. The last piece has the whole text and no flag.
    //
    // The emptiness check is for inputs where the text was not filled in.
    let join_prev_actualtext = !input.text.is_empty() && num_chars == 0;
    Some(InkTextInfo {
        font_id: input.font_id,
        glyphs,
        glyph_positions,
        location,
        is_horizontal: input.is_horizontal,
        is_synthetic_bold: input.is_synthetic_bold,
        is_synthetic_italic: input.is_synthetic_italic,
        text: substr(&input.text, start_char, num_chars)?,
        join_prev_actualtext,
    })
}

/// True if the two glyphs are in the same glyph cluster.
fn is_same_glyph_cluster(lhs: &ExtraGlyphInfo, rhs: &ExtraGlyphInfo) -> bool {
    lhs.character_index == rhs.character_index
}

/// True if the glyph cluster that starts `glyph_info` has glyphs at different
/// y offsets. `None` if `glyph_info` is empty.
fn glyph_cluster_has_2d_offset(glyph_info: &[ExtraGlyphInfo]) -> Option<bool> {
    let start_glyph = glyph_info.first()?;
    for g in glyph_info.iter().skip(1) {
        if !is_same_glyph_cluster(g, start_glyph) {
            // End of the cluster.
            break;
        }
        if g.offset != start_glyph.offset {
            return Some(true);
        }
    }
    Some(false)
}

/// Splits a run of text on one line into text objects, each on one y position.
/// PDF text objects have only 1D glyph positions, so a run with 2D offsets
/// from Harfbuzz must be split. The y offsets are applied to the `location`
/// of each piece.
///
/// If all offsets are zero this is not needed, and `input` can be used as it
/// is.
///
/// Returns `None` if `glyph_info` does not have one entry per glyph of
/// `input`, or if it is empty.
fn split_2d_offsets(
    input: &InkTextInfo,
    glyph_info: &[ExtraGlyphInfo],
) -> Option<Vec<InkTextInfo>> {
    if glyph_info.is_empty()
        || glyph_info.len() != input.glyphs.len()
        || glyph_info.len() != input.glyph_positions.len()
    {
        return None;
    }

    let mut results = Vec::new();
    let mut current_cluster_has_offset = glyph_cluster_has_2d_offset(glyph_info)?;
    let mut run_start = 0;
    for i in 1..=glyph_info.len() {
        let curr_glyph = glyph_info.get(i - 1)?;
        let mut is_boundary = false;
        if i == glyph_info.len() {
            // The end of the string is always a glyph cluster boundary.
            is_boundary = true;
        } else {
            let next_glyph = glyph_info.get(i)?;
            if curr_glyph.offset != next_glyph.offset {
                // This may not be a glyph cluster boundary. The condition
                // below makes sure that when `i` is not one, `run_start` and
                // `i` have the same character index.
                is_boundary = true;
            }
            if !is_same_glyph_cluster(curr_glyph, next_glyph) {
                let next_cluster_has_offset = glyph_cluster_has_2d_offset(glyph_info.get(i..)?)?;
                if current_cluster_has_offset || next_cluster_has_offset {
                    // `i` is a cluster boundary here. `run_start` may not be
                    // one, if it came from a run of 2D offsets that split a
                    // glyph cluster.
                    is_boundary = true;
                }
                // Keep the result, so that it is computed once.
                current_cluster_has_offset = next_cluster_has_offset;
            }
        }
        if !is_boundary {
            continue;
        }
        results.push(make_substr_text_info(
            input,
            curr_glyph.offset,
            glyph_info,
            run_start,
            i,
        )?);
        run_start = i;
    }
    Some(results)
}

/// PDFium requires the first glyph position to be 0. This moves a non-zero
/// first position into the `location` rectangle, and shifts the other
/// positions by the same amount.
///
/// Returns `None` if there are no glyph positions.
fn maybe_correct_non_zero_first_offset(input: &mut InkTextInfo) -> Option<()> {
    let first_position = *input.glyph_positions.first()?;
    if first_position == 0.0 {
        return Some(());
    }
    input.location.set_x(first_position + input.location.x());
    for position in &mut input.glyph_positions {
        *position -= first_position;
    }
    Some(())
}

/// Reverses the order of the runs that have `join_prev_actualtext`. The
/// greedy algorithm over the Harfbuzz clusters produces the pieces of a
/// cluster in the wrong order for the PDF stream. For example
/// `{"", true}, {"", true}, {"", true}, {"abcd", false}` becomes
/// `{"abcd", false}, {"", true}, {"", true}, {"", true}`.
fn process_join_prev_actualtext(lines: &mut [InkTextLine]) {
    for line in lines.iter_mut() {
        let results = &mut line.text_info;
        let mut found_run = false;
        let mut run_start = 0;
        for i in 0..results.len() {
            if found_run {
                if !results[i].join_prev_actualtext {
                    found_run = false;
                    let text = std::mem::take(&mut results[i].text);
                    results[run_start].text = text;
                    results[run_start].join_prev_actualtext = false;
                    results[i].join_prev_actualtext = true;
                }
            } else if results[i].join_prev_actualtext {
                run_start = i;
                found_run = true;
            }
        }
    }
}

impl InkTextLine {
    /// Converts the text of a `<textarea>` (the metrics of
    /// `blink::WebFormControlElement::GetTextInfo()`) into lines. Each line has
    /// one or more text objects, one for each glyph run of a typeface. Runs
    /// without glyphs are skipped.
    ///
    /// All input numbers are physical pixels. All output numbers are CSS
    /// pixels, and `effective_zoom` is the ratio between them.
    ///
    /// PDFium requires the glyphs in the right order, one typeface per text
    /// object, 1D glyph positions, and a first glyph position of 0.
    ///
    /// Returns `None` if the runs are not usable: a typeface run has no glyphs
    /// or is vertical, or the character indices are not ascending within a
    /// run.
    pub fn blink_text_info_to_pdf_text_lines(
        text_runs: &[InkTextRun],
        effective_zoom: f32,
    ) -> Option<Vec<InkTextLine>> {
        let mut results = Vec::with_capacity(text_runs.len());
        for text_run in text_runs {
            let typeface_runs = &text_run.typeface_runs;
            if typeface_runs.is_empty() {
                continue;
            }

            // The font_id, the synthetic flags and is_horizontal of this text
            // object are placeholders, set later for each typeface run.
            let mut text_run_info = InkTextInfo::new(
                FontId::new(0),
                Vec::new(),
                Vec::new(),
                text_run.location,
                true,
                text_run.text.clone(),
            );
            text_run_info.location.scale(1.0 / effective_zoom);

            let glyphs_count: usize = typeface_runs.iter().map(|run| run.glyphs.len()).sum();
            text_run_info.glyphs.reserve(glyphs_count);
            text_run_info.glyph_positions.reserve(glyphs_count);
            let mut extra_glyph_info = Vec::with_capacity(glyphs_count);

            // Flatten the typeface runs into one list of glyphs for the run.
            for typeface_run in typeface_runs {
                if typeface_run.glyphs.is_empty() || !typeface_run.is_horizontal {
                    return None;
                }
                for glyph in &typeface_run.glyphs {
                    text_run_info.glyphs.push(u32::from(glyph.glyph));
                    text_run_info
                        .glyph_positions
                        .push((glyph.total_advance + glyph.offset.x()) / effective_zoom);
                    extra_glyph_info.push(ExtraGlyphInfo {
                        offset: glyph.offset.y() / effective_zoom,
                        character_index: glyph.character_index,
                    });
                }
            }

            // Blink reverses right-to-left text into presentation order, but a
            // PDF takes it in logical order, so the rightmost glyph comes
            // first. Blink splits bidi runs, so a run is entirely LTR or RTL.
            let is_rtl = match (extra_glyph_info.first(), extra_glyph_info.last()) {
                (Some(front), Some(back)) => back.character_index < front.character_index,
                _ => return None,
            };
            if is_rtl {
                extra_glyph_info.reverse();
                text_run_info.glyphs.reverse();
                text_run_info.glyph_positions.reverse();
            }

            // Process the run into one text object for each typeface run.
            let mut line_text_infos = Vec::new();
            let mut run_start = 0;
            for typeface_run in typeface_runs {
                let run_end = run_start + typeface_run.glyphs.len();
                if text_run_info.is_horizontal != typeface_run.is_horizontal {
                    return None;
                }
                // `run_start` and `run_end` are glyph cluster boundaries,
                // because a change of typeface cannot happen inside a cluster.
                let mut typeface_run_info = make_substr_text_info(
                    &text_run_info,
                    0.0,
                    &extra_glyph_info,
                    run_start,
                    run_end,
                )?;
                typeface_run_info.font_id = FontId::new(typeface_run.typeface_id as i32);
                typeface_run_info.is_synthetic_bold = typeface_run.is_synthetic_bold;
                typeface_run_info.is_synthetic_italic = typeface_run.is_synthetic_italic;
                maybe_correct_non_zero_first_offset(&mut typeface_run_info)?;

                let run_glyph_info = extra_glyph_info.get(run_start..run_end)?;
                let all_zero = run_glyph_info.iter().all(|info| info.offset == 0.0);
                if all_zero {
                    line_text_infos.push(typeface_run_info);
                } else {
                    // The character indices become indices into the text of
                    // `typeface_run_info`, which starts at the first of them.
                    let first_character_index = run_glyph_info.first()?.character_index;
                    for info in extra_glyph_info.get_mut(run_start..run_end)? {
                        info.character_index =
                            info.character_index.wrapping_sub(first_character_index);
                    }
                    let split_glyph_info = extra_glyph_info.get(run_start..run_end)?;
                    line_text_infos.extend(split_2d_offsets(&typeface_run_info, split_glyph_info)?);
                }
                run_start = run_end;
            }

            if !line_text_infos.is_empty() {
                results.push(InkTextLine::new(text_run_info.location, line_text_infos));
            }
        }

        process_join_prev_actualtext(&mut results);
        Some(results)
    }
}

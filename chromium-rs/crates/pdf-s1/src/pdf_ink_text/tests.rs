// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_ink_text_unittest.cc`. The C++ matchers `InkTextInfoEq` and
//! `InkTextInfoWithTextEq` are `assert_info` here: positions and locations
//! compare within 0.01, and the other fields exactly.

use ui_gfx_s1::geometry::Vector2dF;
use ui_gfx_s2::geometry::RectF;
use ui_webui_s1::pdf_ink_ids::FontId;

use super::*;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn glyph(glyph: u16, total_advance: f32, offset: (f32, f32), character_index: u32) -> InkGlyphInfo {
    InkGlyphInfo {
        glyph,
        offset: Vector2dF::new(offset.0, offset.1),
        total_advance,
        character_index,
    }
}

/// Builds a text run like the C++ `MakeTextRunWithText`. Glyph IDs are 1, 2, 3...
/// in the first typeface run, 101, 102... in the second, and so on. Without
/// `offsets` every offset is zero. Without `character_index` every glyph has
/// index 0.
fn make_text_run_with_text(
    location: RectF,
    typeface_run_total_advance: Vec<Vec<f32>>,
    typeface_run_glyph_offset: Vec<Vec<(f32, f32)>>,
    text: &str,
    character_index: Vec<u32>,
) -> InkTextRun {
    let mut text_run = InkTextRun {
        typeface_runs: Vec::new(),
        location,
        text: u16s(text),
    };
    let mut glyph_idx = 0;
    for (i, glyph_total_advance) in typeface_run_total_advance.iter().enumerate() {
        let glyph_offset = typeface_run_glyph_offset.get(i);
        let mut typeface_run = InkTypefaceRun {
            typeface_id: 0,
            glyphs: Vec::new(),
            is_horizontal: true,
            is_synthetic_bold: false,
            is_synthetic_italic: false,
        };
        for (j, advance) in glyph_total_advance.iter().enumerate() {
            let id = (j + 1 + 100 * i) as u16;
            let offset = glyph_offset.and_then(|offsets| offsets.get(j)).copied();
            let index = if character_index.is_empty() {
                0
            } else {
                let value = character_index[glyph_idx];
                glyph_idx += 1;
                value
            };
            typeface_run
                .glyphs
                .push(glyph(id, *advance, offset.unwrap_or((0.0, 0.0)), index));
        }
        text_run.typeface_runs.push(typeface_run);
    }
    text_run
}

fn make_text_run(
    location: RectF,
    typeface_run_total_advance: Vec<Vec<f32>>,
    typeface_run_glyph_offset: Vec<Vec<(f32, f32)>>,
) -> InkTextRun {
    make_text_run_with_text(
        location,
        typeface_run_total_advance,
        typeface_run_glyph_offset,
        "",
        Vec::new(),
    )
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectF {
    RectF::from_xywh(x, y, w, h)
}

fn convert(text_runs: &[InkTextRun], zoom: f32) -> Vec<InkTextLine> {
    InkTextLine::blink_text_info_to_pdf_text_lines(text_runs, zoom).expect("test runs are valid")
}

/// The C++ `InkTextInfoWithTextEq`. Positions and the location compare within
/// 0.01, and the rest exactly.
fn assert_info(
    actual: &InkTextInfo,
    font_id: i32,
    glyphs: &[u32],
    glyph_positions: &[f32],
    location: RectF,
    text: &str,
    join_prev_actualtext: bool,
) {
    assert!(actual.is_horizontal, "is_horizontal");
    assert_eq!(FontId::new(font_id), actual.font_id, "font_id");
    assert_eq!(glyphs, actual.glyphs.as_slice(), "glyphs");
    assert_eq!(
        glyph_positions.len(),
        actual.glyph_positions.len(),
        "positions length"
    );
    for (expected, got) in glyph_positions.iter().zip(&actual.glyph_positions) {
        assert!(
            (expected - got).abs() <= 0.01,
            "position {expected} vs {got}"
        );
    }
    let (a, b) = (actual.location, location);
    assert!(
        (a.x() - b.x()).abs() <= 0.01
            && (a.y() - b.y()).abs() <= 0.01
            && (a.width() - b.width()).abs() <= 0.01
            && (a.height() - b.height()).abs() <= 0.01,
        "location {a:?} vs {b:?}"
    );
    assert_eq!(u16s(text), actual.text, "text");
    assert_eq!(
        join_prev_actualtext, actual.join_prev_actualtext,
        "join_prev_actualtext"
    );
}

#[test]
fn typeface_and_alignment_names() {
    assert_eq!(
        "sans-serif",
        text_typeface_to_string(TextTypeface::SansSerif)
    );
    assert_eq!("serif", text_typeface_to_string(TextTypeface::Serif));
    assert_eq!(
        "monospace",
        text_typeface_to_string(TextTypeface::Monospace)
    );
    assert_eq!("left", text_alignment_to_string(TextAlignment::Left));
    assert_eq!("center", text_alignment_to_string(TextAlignment::Center));
    assert_eq!("right", text_alignment_to_string(TextAlignment::Right));
    assert_eq!(TextTypeface::SansSerif, TextTypeface::MIN_VALUE);
    assert_eq!(TextTypeface::Monospace, TextTypeface::MAX_VALUE);
    assert_eq!(TextAlignment::Left, TextAlignment::MIN_VALUE);
    assert_eq!(TextAlignment::Right, TextAlignment::MAX_VALUE);
}

#[test]
fn no_offset() {
    let text_runs = vec![
        make_text_run(
            rect(100.0, 100.0, 70.0, 20.0),
            vec![vec![0.0, 10.0, 20.0, 30.0, 40.0], vec![50.0, 60.0]],
            vec![],
        ),
        make_text_run(
            rect(100.0, 200.0, 50.0, 20.0),
            vec![vec![0.0, 10.0, 20.0], vec![30.0, 40.0]],
            vec![],
        ),
        make_text_run(
            rect(100.0, 200.0, 40.0, 20.0),
            vec![vec![0.0, 10.0, 20.0]],
            vec![],
        ),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(3, ink_lines.len());
    assert_eq!(rect(10.0, 10.0, 7.0, 2.0), ink_lines[0].location);
    assert_eq!(2, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1, 2, 3, 4, 5],
        &[0.0, 1.0, 2.0, 3.0, 4.0],
        rect(10.0, 10.0, 5.0, 2.0),
        "",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[101, 102],
        &[0.0, 1.0],
        rect(15.0, 10.0, 2.0, 2.0),
        "",
        false,
    );

    assert_eq!(rect(10.0, 20.0, 5.0, 2.0), ink_lines[1].location);
    assert_eq!(2, ink_lines[1].text_info.len());
    assert_info(
        &ink_lines[1].text_info[0],
        0,
        &[1, 2, 3],
        &[0.0, 1.0, 2.0],
        rect(10.0, 20.0, 3.0, 2.0),
        "",
        false,
    );
    assert_info(
        &ink_lines[1].text_info[1],
        0,
        &[101, 102],
        &[0.0, 1.0],
        rect(13.0, 20.0, 2.0, 2.0),
        "",
        false,
    );

    assert_eq!(rect(10.0, 20.0, 4.0, 2.0), ink_lines[2].location);
    assert_eq!(1, ink_lines[2].text_info.len());
    assert_info(
        &ink_lines[2].text_info[0],
        0,
        &[1, 2, 3],
        &[0.0, 1.0, 2.0],
        rect(10.0, 20.0, 4.0, 2.0),
        "",
        false,
    );
}

#[test]
fn horizontal_offset() {
    let text_runs = vec![
        make_text_run(
            rect(100.0, 200.0, 50.0, 20.0),
            vec![vec![0.0, 10.0, 20.0], vec![30.0, 40.0]],
            vec![
                vec![(0.0, 0.0), (5.0, 0.0), (-4.0, 0.0)],
                vec![(5.0, 0.0), (-2.0, 0.0)],
            ],
        ),
        make_text_run(
            rect(100.0, 200.0, 40.0, 20.0),
            vec![vec![0.0, 10.0, 20.0]],
            vec![vec![(-4.0, 0.0), (5.0, 0.0), (3.0, 0.0)]],
        ),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(2, ink_lines.len());
    assert_eq!(2, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1, 2, 3],
        &[0.0, 1.5, 1.6],
        rect(10.0, 20.0, 3.5, 2.0),
        "",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[101, 102],
        &[0.0, 0.3],
        rect(13.5, 20.0, 1.5, 2.0),
        "",
        false,
    );
    assert_eq!(1, ink_lines[1].text_info.len());
    assert_info(
        &ink_lines[1].text_info[0],
        0,
        &[1, 2, 3],
        &[0.0, 1.9, 2.7],
        rect(9.6, 20.0, 4.4, 2.0),
        "",
        false,
    );
}

#[test]
fn two_d_offset() {
    let text_runs = vec![
        make_text_run(
            rect(100.0, 200.0, 50.0, 20.0),
            vec![vec![0.0, 10.0, 20.0], vec![30.0, 40.0]],
            vec![
                vec![(0.0, 5.0), (4.0, 0.0), (-1.0, 0.0)],
                vec![(5.0, 0.0), (-2.0, 0.0)],
            ],
        ),
        make_text_run(
            rect(100.0, 200.0, 40.0, 20.0),
            vec![vec![0.0, 10.0, 20.0]],
            vec![vec![(-4.0, 0.0), (5.0, 0.0), (3.0, 5.0)]],
        ),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(2, ink_lines.len());
    assert_eq!(3, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.5, 1.4, 2.0),
        "",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2, 3],
        &[0.0, 0.5],
        rect(11.4, 20.0, 2.1, 2.0),
        "",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[101, 102],
        &[0.0, 0.3],
        rect(13.5, 20.0, 1.5, 2.0),
        "",
        false,
    );
    assert_eq!(2, ink_lines[1].text_info.len());
    assert_info(
        &ink_lines[1].text_info[0],
        0,
        &[1, 2],
        &[0.0, 1.9],
        rect(9.6, 20.0, 2.7, 2.0),
        "",
        false,
    );
    assert_info(
        &ink_lines[1].text_info[1],
        0,
        &[3],
        &[0.0],
        rect(12.3, 20.5, 1.7, 2.0),
        "",
        false,
    );
}

#[test]
fn split_text() {
    let text_runs = vec![
        make_text_run_with_text(
            rect(100.0, 200.0, 50.0, 20.0),
            vec![vec![0.0, 10.0, 20.0], vec![30.0, 40.0]],
            vec![
                vec![(0.0, 5.0), (4.0, 0.0), (-1.0, 0.0)],
                vec![(5.0, 0.0), (-2.0, 0.0)],
            ],
            "12345",
            vec![0, 1, 1, 2, 4],
        ),
        make_text_run_with_text(
            rect(100.0, 200.0, 40.0, 20.0),
            vec![vec![0.0, 10.0, 20.0]],
            vec![vec![(-4.0, 0.0), (5.0, 0.0), (3.0, 5.0)]],
            "678",
            vec![0, 1, 2],
        ),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(2, ink_lines.len());
    assert_eq!(3, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.5, 1.4, 2.0),
        "1",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2, 3],
        &[0.0, 0.5],
        rect(11.4, 20.0, 2.1, 2.0),
        "2",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[101, 102],
        &[0.0, 0.3],
        rect(13.5, 20.0, 1.5, 2.0),
        "345",
        false,
    );
    assert_eq!(2, ink_lines[1].text_info.len());
    assert_info(
        &ink_lines[1].text_info[0],
        0,
        &[1, 2],
        &[0.0, 1.9],
        rect(9.6, 20.0, 2.7, 2.0),
        "67",
        false,
    );
    assert_info(
        &ink_lines[1].text_info[1],
        0,
        &[3],
        &[0.0],
        rect(12.3, 20.5, 1.7, 2.0),
        "8",
        false,
    );
}

#[test]
fn split_text_2d() {
    let text_runs = vec![
        make_text_run_with_text(
            rect(100.0, 200.0, 50.0, 20.0),
            vec![vec![0.0, 10.0, 20.0], vec![30.0, 40.0]],
            vec![
                vec![(0.0, 5.0), (4.0, 0.0), (-1.0, 5.0)],
                vec![(5.0, 0.0), (-2.0, 0.0)],
            ],
            "12345",
            vec![0, 1, 1, 2, 4],
        ),
        make_text_run_with_text(
            rect(100.0, 200.0, 40.0, 20.0),
            vec![vec![0.0, 10.0, 20.0]],
            vec![vec![(-4.0, 0.0), (5.0, 0.0), (3.0, 5.0)]],
            "678",
            vec![0, 1, 2],
        ),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(2, ink_lines.len());
    assert_eq!(4, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.5, 1.4, 2.0),
        "1",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(11.4, 20.0, 0.5, 2.0),
        "2",
        false,
    );
    // Glyphs 2,3 map to the text "2", but glyph 3 has a y offset, so it is
    // joined with glyph 2 in the /ActualText output.
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[3],
        &[0.0],
        rect(11.9, 20.5, 1.6, 2.0),
        "",
        true,
    );
    assert_info(
        &ink_lines[0].text_info[3],
        0,
        &[101, 102],
        &[0.0, 0.3],
        rect(13.5, 20.0, 1.5, 2.0),
        "345",
        false,
    );
    assert_eq!(2, ink_lines[1].text_info.len());
    assert_info(
        &ink_lines[1].text_info[0],
        0,
        &[1, 2],
        &[0.0, 1.9],
        rect(9.6, 20.0, 2.7, 2.0),
        "67",
        false,
    );
    assert_info(
        &ink_lines[1].text_info[1],
        0,
        &[3],
        &[0.0],
        rect(12.3, 20.5, 1.7, 2.0),
        "8",
        false,
    );
}

/// Glyph 1 is baseline text (character "1") with y offset 0.0. Glyphs 2 and 3
/// belong to the same cluster (character "2"), where glyph 2 has y offset 0.0
/// and glyph 3 has y offset 5.0.
#[test]
fn split_text_2d_cluster_preceded_by_baseline() {
    let text_runs = vec![make_text_run_with_text(
        rect(100.0, 200.0, 30.0, 20.0),
        vec![vec![0.0, 10.0, 20.0]],
        vec![vec![(0.0, 0.0), (4.0, 0.0), (-1.0, 5.0)]],
        "12",
        vec![0, 1, 1],
    )];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(3, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.0, 1.4, 2.0),
        "1",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(11.4, 20.0, 0.5, 2.0),
        "2",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[3],
        &[0.0],
        rect(11.9, 20.5, 1.1, 2.0),
        "",
        true,
    );
}

/// Glyphs 1 and 2 belong to the same cluster (character "1"): glyph 1 is a mark
/// with y offset 5.0, and glyph 2 is a base with y offset 0.0. Glyph 3 is
/// baseline text (character "2") with y offset 0.0.
#[test]
fn split_text_2d_cluster_followed_by_baseline() {
    let text_runs = vec![make_text_run_with_text(
        rect(100.0, 200.0, 30.0, 20.0),
        vec![vec![0.0, 10.0, 20.0]],
        vec![vec![(0.0, 5.0), (4.0, 0.0), (0.0, 0.0)]],
        "12",
        vec![0, 0, 1],
    )];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(3, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.5, 1.4, 2.0),
        "1",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(11.4, 20.0, 0.6, 2.0),
        "",
        true,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[3],
        &[0.0],
        rect(12.0, 20.0, 1.0, 2.0),
        "2",
        false,
    );
}

/// Adjacent characters both have diacritics at y offset 5.0.
/// Cluster 0: base glyph 1 (y = 0.0), mark glyph 2 (y = 5.0).
/// Cluster 1: mark glyph 3 (y = 5.0), base glyph 4 (y = 0.0).
#[test]
fn split_text_2d_consecutive_split_clusters_sharing_offset() {
    let text_runs = vec![make_text_run_with_text(
        rect(100.0, 200.0, 40.0, 20.0),
        vec![vec![0.0, 10.0, 20.0, 30.0]],
        vec![vec![(0.0, 0.0), (4.0, 5.0), (0.0, 5.0), (4.0, 0.0)]],
        "12",
        vec![0, 0, 1, 1],
    )];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(4, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.0, 1.4, 2.0),
        "1",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(11.4, 20.5, 0.6, 2.0),
        "",
        true,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[3],
        &[0.0],
        rect(12.0, 20.5, 1.4, 2.0),
        "2",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[3],
        0,
        &[4],
        &[0.0],
        rect(13.4, 20.0, 0.6, 2.0),
        "",
        true,
    );
}

/// A single cluster has marks at distinct vertical positions: base glyph 1
/// (y = 0.0), mark above glyph 2 (y = 5.0), mark below glyph 3 (y = -5.0).
#[test]
fn split_text_2d_three_slices() {
    let text_runs = vec![make_text_run_with_text(
        rect(100.0, 200.0, 30.0, 20.0),
        vec![vec![0.0, 10.0, 20.0]],
        vec![vec![(0.0, 0.0), (0.0, 5.0), (0.0, -5.0)]],
        "1",
        vec![0, 0, 0],
    )];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(3, ink_lines[0].text_info.len());
    // Glyphs 1, 2 and 3 belong to cluster "1" and are joined across all three
    // slices under /ActualText "1".
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.0, 1.0, 2.0),
        "1",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(11.0, 20.5, 1.0, 2.0),
        "",
        true,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[3],
        &[0.0],
        rect(12.0, 19.5, 1.0, 2.0),
        "",
        true,
    );
}

#[test]
fn synthetic_bold_italic() {
    let text_run = InkTextRun {
        typeface_runs: vec![InkTypefaceRun {
            typeface_id: 0,
            glyphs: vec![glyph(1, 0.0, (0.0, 0.0), 0)],
            is_horizontal: true,
            is_synthetic_bold: true,
            is_synthetic_italic: true,
        }],
        location: rect(100.0, 100.0, 70.0, 20.0),
        text: u16s("X"),
    };
    let ink_lines = convert(&[text_run], 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(1, ink_lines[0].text_info.len());
    assert!(ink_lines[0].text_info[0].is_synthetic_bold);
    assert!(ink_lines[0].text_info[0].is_synthetic_italic);
    assert_eq!(u16s("X"), ink_lines[0].text_info[0].text);
}

#[test]
fn empty_run_skipped() {
    let text_runs = vec![
        make_text_run(
            rect(100.0, 100.0, 70.0, 20.0),
            vec![vec![0.0, 10.0]],
            vec![],
        ),
        make_text_run(rect(100.0, 200.0, 50.0, 20.0), vec![], vec![]),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(rect(10.0, 10.0, 7.0, 2.0), ink_lines[0].location);
    assert_eq!(1, ink_lines[0].text_info.len());
}

/// In visual presentation order, baseline glyph 1 (character U+062A, index 2)
/// with y offset 0.0 is followed by a cluster for "U+0628 U+064E" (index 0),
/// made of base glyph 2 (y offset 0.0) and mark glyph 3 (y offset 5.0).
#[test]
fn rtl_split_text_2d_cluster_preceded_by_baseline() {
    let text_runs = vec![make_text_run_with_text(
        rect(100.0, 200.0, 30.0, 20.0),
        vec![vec![0.0, 10.0, 20.0]],
        vec![vec![(0.0, 0.0), (0.0, 0.0), (0.0, 5.0)]],
        "\u{0628}\u{064E}\u{062A}",
        vec![2, 0, 0],
    )];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(rect(10.0, 20.0, 3.0, 2.0), ink_lines[0].location);
    assert_eq!(3, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[3],
        &[0.0],
        rect(12.0, 20.5, 0.0, 2.0),
        "\u{0628}\u{064E}",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(11.0, 20.0, 0.0, 2.0),
        "",
        true,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.0, 3.0, 2.0),
        "\u{062A}",
        false,
    );
}

/// In visual presentation order, a split cluster for "U+0628 U+064E" (index 1)
/// made of base glyph 1 (y offset 0.0) and mark glyph 2 (y offset 5.0) is
/// followed by baseline glyph 3 (character U+062A, index 0) with y offset 0.0.
#[test]
fn rtl_split_text_2d_cluster_followed_by_baseline() {
    let text_runs = vec![make_text_run_with_text(
        rect(100.0, 200.0, 20.0, 20.0),
        vec![vec![0.0, 0.0, 10.0]],
        vec![vec![(0.0, 0.0), (0.0, 5.0), (0.0, 0.0)]],
        "\u{062A}\u{0628}\u{064E}",
        vec![1, 1, 0],
    )];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(1, ink_lines.len());
    assert_eq!(rect(10.0, 20.0, 2.0, 2.0), ink_lines[0].location);
    assert_eq!(3, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[3],
        &[0.0],
        rect(11.0, 20.0, 0.0, 2.0),
        "\u{062A}",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[1],
        0,
        &[2],
        &[0.0],
        rect(10.0, 20.5, 0.0, 2.0),
        "\u{0628}\u{064E}",
        false,
    );
    assert_info(
        &ink_lines[0].text_info[2],
        0,
        &[1],
        &[0.0],
        rect(10.0, 20.0, 2.0, 2.0),
        "",
        true,
    );
}

#[test]
fn rtl_and_ltr_runs() {
    let text_runs = vec![
        make_text_run_with_text(
            rect(100.0, 100.0, 40.0, 20.0),
            vec![vec![0.0, 10.0, 20.0, 30.0]],
            vec![],
            "\u{05E9}\u{05DC}\u{05D5}\u{05DD}",
            vec![3, 2, 1, 0],
        ),
        make_text_run_with_text(
            rect(100.0, 200.0, 50.0, 20.0),
            vec![vec![0.0, 10.0, 20.0, 30.0, 40.0]],
            vec![],
            "Hello",
            vec![0, 1, 2, 3, 4],
        ),
    ];
    let ink_lines = convert(&text_runs, 10.0);
    assert_eq!(2, ink_lines.len());
    assert_eq!(rect(10.0, 10.0, 4.0, 2.0), ink_lines[0].location);
    assert_eq!(1, ink_lines[0].text_info.len());
    assert_info(
        &ink_lines[0].text_info[0],
        0,
        &[4, 3, 2, 1],
        &[0.0, -1.0, -2.0, -3.0],
        rect(13.0, 10.0, 1.0, 2.0),
        "\u{05E9}\u{05DC}\u{05D5}\u{05DD}",
        false,
    );
    assert_eq!(rect(10.0, 20.0, 5.0, 2.0), ink_lines[1].location);
    assert_eq!(1, ink_lines[1].text_info.len());
    assert_info(
        &ink_lines[1].text_info[0],
        0,
        &[1, 2, 3, 4, 5],
        &[0.0, 1.0, 2.0, 3.0, 4.0],
        rect(10.0, 20.0, 5.0, 2.0),
        "Hello",
        false,
    );
}

#[test]
fn run_without_glyphs_is_rejected() {
    let text_runs = vec![InkTextRun {
        typeface_runs: vec![InkTypefaceRun {
            typeface_id: 0,
            glyphs: Vec::new(),
            is_horizontal: true,
            is_synthetic_bold: false,
            is_synthetic_italic: false,
        }],
        location: rect(0.0, 0.0, 1.0, 1.0),
        text: Vec::new(),
    }];
    assert_eq!(
        None,
        InkTextLine::blink_text_info_to_pdf_text_lines(&text_runs, 1.0)
    );
}

#[test]
fn vertical_run_is_rejected() {
    let text_runs = vec![InkTextRun {
        typeface_runs: vec![InkTypefaceRun {
            typeface_id: 0,
            glyphs: vec![glyph(1, 0.0, (0.0, 0.0), 0)],
            is_horizontal: false,
            is_synthetic_bold: false,
            is_synthetic_italic: false,
        }],
        location: rect(0.0, 0.0, 1.0, 1.0),
        text: u16s("a"),
    }];
    assert_eq!(
        None,
        InkTextLine::blink_text_info_to_pdf_text_lines(&text_runs, 1.0)
    );
}

#[test]
fn typeface_id_is_the_font_id() {
    let text_runs = vec![InkTextRun {
        typeface_runs: vec![InkTypefaceRun {
            typeface_id: 7,
            glyphs: vec![glyph(9, 0.0, (0.0, 0.0), 0)],
            is_horizontal: true,
            is_synthetic_bold: false,
            is_synthetic_italic: false,
        }],
        location: rect(0.0, 0.0, 5.0, 2.0),
        text: Vec::new(),
    }];
    let ink_lines = convert(&text_runs, 1.0);
    assert_eq!(FontId::new(7), ink_lines[0].text_info[0].font_id);
    assert_eq!(vec![9], ink_lines[0].text_info[0].glyphs);
}

#[test]
fn text_info_with_flags_keeps_every_field() {
    let info = InkTextInfo::with_flags(
        FontId::new(3),
        vec![4, 5],
        vec![0.0, 1.5],
        rect(1.0, 2.0, 3.0, 4.0),
        false,
        true,
        true,
        u16s("ab"),
        true,
    );
    assert_eq!(FontId::new(3), info.font_id);
    assert_eq!(vec![4, 5], info.glyphs);
    assert_eq!(vec![0.0, 1.5], info.glyph_positions);
    assert_eq!(rect(1.0, 2.0, 3.0, 4.0), info.location);
    assert!(!info.is_horizontal);
    assert!(info.is_synthetic_bold);
    assert!(info.is_synthetic_italic);
    assert_eq!(u16s("ab"), info.text);
    assert!(info.join_prev_actualtext);
}

#[test]
fn text_box_attributes_compare_by_value() {
    let attributes = InkTextBoxAttributes {
        rect: rect(1.0, 2.0, 3.0, 4.0),
        color: 0xFF00_0000,
        css_font_size: 12.0,
        typeface: TextTypeface::Serif,
        alignment: TextAlignment::Center,
        orientation: 1,
        viewport_orientation: PageOrientation::Clockwise90,
        styles: TextStyles {
            is_bold: true,
            ..TextStyles::default()
        },
        text: "hi".to_string(),
    };
    let mut other = attributes.clone();
    assert_eq!(attributes, other);
    other.text.push('!');
    assert_ne!(attributes, other);
    let text_box = InkTextBox::new(5, attributes.clone());
    assert_eq!(5, text_box.id);
    assert_eq!(InkLoadedTextId::default(), text_box.ink_loaded_text_id);
    assert_eq!(attributes, text_box.attributes);
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/lens/lens_overlay_proto_converter_unittest.cc`.

use ui_gfx_s1::geometry::{PointF, SizeF};

use crate::lens_overlay_proto_converter::{
    create_objects_mojom_array_from_server_response, create_text_mojom_from_interaction_response,
    create_text_mojom_from_server_response, mojom, proto,
};

/// `BoundingBoxStruct`: fake geometry data.
#[derive(Clone, Copy)]
struct BoundingBoxStruct {
    id: &'static str,
    center_x: f32,
    center_y: f32,
    width: f32,
    height: f32,
    rotation_z: f32,
    coordinate_type: proto::CoordinateType,
}

/// `WordStruct`: fake word text data.
struct WordStruct {
    geometry: BoundingBoxStruct,
    formula_metadata_latex: &'static str,
    plain_text: &'static str,
    text_separator: &'static str,
}

/// `LineStruct`: fake line text data.
struct LineStruct {
    geometry: BoundingBoxStruct,
    words: Vec<WordStruct>,
}

/// `TextStruct`: fake text data.
struct TextStruct {
    paragraph_geometry: BoundingBoxStruct,
    lines: Vec<LineStruct>,
    content_language: &'static str,
}

const TEST_BOUNDING_BOX_1: BoundingBoxStruct = BoundingBoxStruct {
    id: "0",
    center_x: 0.5,
    center_y: 0.5,
    width: 0.1,
    height: 0.1,
    rotation_z: 1.0,
    coordinate_type: proto::CoordinateType::Normalized,
};

const TEST_BOUNDING_BOX_2: BoundingBoxStruct = BoundingBoxStruct {
    id: "1",
    center_x: 0.2,
    center_y: 0.2,
    width: 0.2,
    height: 0.2,
    rotation_z: 0.0,
    coordinate_type: proto::CoordinateType::Image,
};

fn test_text() -> TextStruct {
    TextStruct {
        paragraph_geometry: TEST_BOUNDING_BOX_1,
        lines: vec![LineStruct {
            geometry: TEST_BOUNDING_BOX_1,
            words: vec![WordStruct {
                geometry: TEST_BOUNDING_BOX_1,
                formula_metadata_latex: "latex",
                plain_text: "plain",
                text_separator: " ",
            }],
        }],
        content_language: "en",
    }
}

fn create_lens_server_overlay_response(
    server_objects: Vec<proto::OverlayObject>,
) -> proto::LensOverlayServerResponse {
    let mut server_response = proto::LensOverlayServerResponse::default();
    if !server_objects.is_empty() {
        server_response
            .objects_response
            .get_or_insert_default()
            .overlay_objects
            .extend(server_objects);
    }
    server_response
}

fn create_server_geometry(box_: BoundingBoxStruct) -> proto::Geometry {
    proto::Geometry {
        bounding_box: Some(proto::BoundingBox {
            center_x: box_.center_x,
            center_y: box_.center_y,
            width: box_.width,
            height: box_.height,
            rotation_z: box_.rotation_z,
            coordinate_type: box_.coordinate_type,
        }),
        segmentation_polygon: Vec::new(),
    }
}

fn create_server_geometry_with_polygon(box_: BoundingBoxStruct) -> proto::Geometry {
    let mut geometry = create_server_geometry(box_);
    geometry.segmentation_polygon.push(proto::Polygon {
        vertex: vec![proto::Vertex { x: 0.19, y: 0.21 }],
        vertex_ordering: proto::VertexOrdering::Clockwise,
        coordinate_type: proto::CoordinateType::Normalized,
    });
    geometry
}

fn create_server_overlay_object(box_: BoundingBoxStruct) -> proto::OverlayObject {
    proto::OverlayObject {
        id: box_.id.to_string(),
        interaction_properties: Some(proto::InteractionProperties {
            select_on_tap: true,
        }),
        geometry: Some(create_server_geometry(box_)),
    }
}

fn create_server_overlay_object_with_polygon(box_: BoundingBoxStruct) -> proto::OverlayObject {
    proto::OverlayObject {
        id: box_.id.to_string(),
        interaction_properties: Some(proto::InteractionProperties {
            select_on_tap: true,
        }),
        geometry: Some(create_server_geometry_with_polygon(box_)),
    }
}

fn create_server_text(text_struct: &TextStruct, text: &mut proto::Text) {
    text.content_language = text_struct.content_language.to_string();
    let mut paragraph = proto::Paragraph {
        content_language: text_struct.content_language.to_string(),
        geometry: Some(create_server_geometry(text_struct.paragraph_geometry)),
        ..proto::Paragraph::default()
    };
    for line_struct in &text_struct.lines {
        let mut line = proto::Line {
            geometry: Some(create_server_geometry(line_struct.geometry)),
            ..proto::Line::default()
        };
        for word_struct in &line_struct.words {
            line.words.push(proto::Word {
                plain_text: word_struct.plain_text.to_string(),
                text_separator: Some(word_struct.text_separator.to_string()),
                geometry: Some(create_server_geometry(word_struct.geometry)),
                formula_metadata: Some(proto::FormulaMetadata {
                    latex: word_struct.formula_metadata_latex.to_string(),
                }),
            });
        }
        paragraph.lines.push(line);
    }
    text.text_layout
        .get_or_insert_default()
        .paragraphs
        .push(paragraph);
}

/// `VerifyGeometriesAreEqual`.
fn verify_geometries_are_equal(
    server_geometry: &proto::Geometry,
    mojo_geometry: &mojom::Geometry,
    height_scale: f32,
    width_scale: f32,
    zoom_scale: f32,
) {
    let server_box = server_geometry.bounding_box.expect("bounding box");
    let mojo_box = mojo_geometry.bounding_box.as_ref().expect("bounding box");

    let expected_origin = PointF::new(
        server_box.center_x * width_scale * zoom_scale,
        server_box.center_y * height_scale * zoom_scale,
    );
    assert_eq!(mojo_box.box_rect.origin().x(), expected_origin.x());
    assert_eq!(mojo_box.box_rect.origin().y(), expected_origin.y());
    assert_eq!(server_box.rotation_z, mojo_box.rotation);
    let expected_size = SizeF::new(
        server_box.width * width_scale * zoom_scale,
        server_box.height * height_scale * zoom_scale,
    );
    assert_eq!(mojo_box.box_rect.size().width(), expected_size.width());
    assert_eq!(mojo_box.box_rect.size().height(), expected_size.height());
    assert_eq!(
        crate::lens_overlay_proto_converter::proto_to_mojo_box_coordinate_type(
            server_box.coordinate_type
        ),
        mojo_box.coordinate_type
    );

    assert_eq!(
        server_geometry.segmentation_polygon.len(),
        mojo_geometry.segmentation_polygon.len()
    );
    for (server_polygon, mojo_polygon) in server_geometry
        .segmentation_polygon
        .iter()
        .zip(&mojo_geometry.segmentation_polygon)
    {
        assert_eq!(server_polygon.vertex.len(), mojo_polygon.vertex.len());
        for (server_vertex, mojo_vertex) in server_polygon.vertex.iter().zip(&mojo_polygon.vertex) {
            assert_eq!(server_vertex.x, mojo_vertex.x);
            assert_eq!(server_vertex.y, mojo_vertex.y);
        }
        assert_eq!(
            crate::lens_overlay_proto_converter::proto_to_mojo_vertex_ordering(
                server_polygon.vertex_ordering
            ),
            mojo_polygon.vertex_ordering
        );
        assert_eq!(
            crate::lens_overlay_proto_converter::proto_to_mojo_polygon_coordinate_type(
                server_polygon.coordinate_type
            ),
            mojo_polygon.coordinate_type
        );
    }
}

/// `VerifyOverlayObjectsAreEqual`.
fn verify_overlay_objects_are_equal(
    server_objects: &[proto::OverlayObject],
    mojo_objects: &[mojom::OverlayObject],
) {
    assert_eq!(server_objects.len(), mojo_objects.len());
    for (server_object, mojo_object) in server_objects.iter().zip(mojo_objects) {
        assert_eq!(server_object.id, mojo_object.id);
        verify_geometries_are_equal(
            server_object.geometry.as_ref().expect("geometry"),
            mojo_object.geometry.as_ref().expect("geometry"),
            1.0,
            1.0,
            1.0,
        );
    }
}

#[test]
fn create_objects_mojom_array_from_server_response_test() {
    let no_tap_object = proto::OverlayObject {
        interaction_properties: Some(proto::InteractionProperties {
            select_on_tap: false,
        }),
        ..create_server_overlay_object(TEST_BOUNDING_BOX_1)
    };
    let server_objects = vec![
        create_server_overlay_object(TEST_BOUNDING_BOX_1),
        create_server_overlay_object_with_polygon(TEST_BOUNDING_BOX_2),
        no_tap_object,
    ];
    let server_objects_with_tap = vec![
        create_server_overlay_object(TEST_BOUNDING_BOX_1),
        create_server_overlay_object_with_polygon(TEST_BOUNDING_BOX_2),
    ];

    let server_response = create_lens_server_overlay_response(server_objects);
    let mojo_objects = create_objects_mojom_array_from_server_response(&server_response);

    assert!(!mojo_objects.is_empty());
    verify_overlay_objects_are_equal(&server_objects_with_tap, &mojo_objects);
}

#[test]
fn create_objects_mojom_array_from_server_response_empty() {
    let server_response = create_lens_server_overlay_response(Vec::new());
    let mojo_objects = create_objects_mojom_array_from_server_response(&server_response);
    assert!(mojo_objects.is_empty());
}

#[test]
fn create_objects_mojom_array_from_server_response_no_objects_response() {
    let mut server_response = create_lens_server_overlay_response(Vec::new());
    server_response.objects_response = None;
    let mojo_objects = create_objects_mojom_array_from_server_response(&server_response);
    assert!(mojo_objects.is_empty());
}

#[test]
fn create_text_mojom_from_server_response_test() {
    let mut server_response = create_lens_server_overlay_response(Vec::new());
    create_server_text(
        &test_text(),
        server_response
            .objects_response
            .get_or_insert_default()
            .text
            .get_or_insert_default(),
    );
    let text_struct = test_text();

    // Compare top level text object.
    let mojo_text = create_text_mojom_from_server_response(&server_response).expect("text");
    assert_eq!(mojo_text.content_language, text_struct.content_language);

    // Compare paragraphs.
    let server_text = server_response
        .objects_response
        .as_ref()
        .and_then(|objects| objects.text.as_ref())
        .expect("server text");
    let mojo_layout = mojo_text.text_layout.as_ref().expect("text layout");
    assert_eq!(mojo_layout.paragraphs.len(), 1);
    let server_paragraph = &server_text.text_layout.as_ref().expect("layout").paragraphs[0];
    let mojo_paragraph = &mojo_layout.paragraphs[0];
    assert_eq!(
        mojo_paragraph.content_language,
        text_struct.content_language
    );
    assert_eq!(
        mojo_paragraph.writing_direction,
        Some(mojom::WritingDirection::LeftToRight)
    );
    verify_geometries_are_equal(
        server_paragraph.geometry.as_ref().expect("geometry"),
        mojo_paragraph.geometry.as_ref().expect("geometry"),
        1.0,
        1.0,
        1.0,
    );

    // Compare line for a paragraph.
    assert_eq!(mojo_paragraph.lines.len(), 1);
    let server_line = &server_paragraph.lines[0];
    let mojo_line = &mojo_paragraph.lines[0];
    verify_geometries_are_equal(
        server_line.geometry.as_ref().expect("geometry"),
        mojo_line.geometry.as_ref().expect("geometry"),
        1.0,
        1.0,
        1.0,
    );

    // Compare words in line.
    assert_eq!(mojo_line.words.len(), 1);
    let mojo_word = &mojo_line.words[0];
    let test_word_struct = &text_struct.lines[0].words[0];
    assert_eq!(mojo_word.plain_text, test_word_struct.plain_text);
    assert_eq!(
        mojo_word.text_separator.as_deref(),
        Some(test_word_struct.text_separator)
    );
    let server_word = &server_line.words[0];
    verify_geometries_are_equal(
        server_word.geometry.as_ref().expect("geometry"),
        mojo_word.geometry.as_ref().expect("geometry"),
        1.0,
        1.0,
        1.0,
    );
    assert_eq!(
        mojo_word.writing_direction,
        Some(mojom::WritingDirection::LeftToRight)
    );
    assert_eq!(
        mojo_word.formula_metadata.as_ref().expect("metadata").latex,
        test_word_struct.formula_metadata_latex
    );
}

#[test]
fn create_text_mojom_from_server_response_empty() {
    let server_response = create_lens_server_overlay_response(Vec::new());
    let mojo_text = create_text_mojom_from_server_response(&server_response);
    assert!(mojo_text.is_none());
}

#[test]
fn create_text_mojom_from_server_response_no_objects_response() {
    let mut server_response = create_lens_server_overlay_response(Vec::new());
    server_response.objects_response = None;
    let mojo_text = create_text_mojom_from_server_response(&server_response);
    assert!(mojo_text.is_none());
}

#[test]
fn create_text_mojom_from_interaction_response_test() {
    let mut server_response = create_lens_server_overlay_response(Vec::new());
    server_response.objects_response = None;
    let text_struct = test_text();
    create_server_text(
        &text_struct,
        server_response
            .interaction_response
            .get_or_insert_default()
            .text
            .get_or_insert_default(),
    );

    // Create a fake region crop box.
    let height_scale = 0.5;
    let width_scale = 0.5;
    let zoom_scale = 0.5;
    let region_crop = proto::ZoomedCrop {
        zoom: zoom_scale,
        crop: proto::Rect {
            width: width_scale,
            height: height_scale,
        },
    };

    let mojo_text = create_text_mojom_from_interaction_response(
        server_response
            .interaction_response
            .as_ref()
            .expect("interaction response"),
        &region_crop,
    )
    .expect("text");

    // Compare top level text object.
    assert_eq!(mojo_text.content_language, text_struct.content_language);

    // Compare paragraphs.
    let mojo_layout = mojo_text.text_layout.as_ref().expect("text layout");
    assert_eq!(mojo_layout.paragraphs.len(), 1);
    let server_paragraph = &server_response
        .interaction_response
        .as_ref()
        .and_then(|response| response.text.as_ref())
        .and_then(|text| text.text_layout.as_ref())
        .expect("layout")
        .paragraphs[0];
    let mojo_paragraph = &mojo_layout.paragraphs[0];
    assert_eq!(
        mojo_paragraph.content_language,
        text_struct.content_language
    );
    assert_eq!(
        mojo_paragraph.writing_direction,
        Some(mojom::WritingDirection::LeftToRight)
    );
    verify_geometries_are_equal(
        server_paragraph.geometry.as_ref().expect("geometry"),
        mojo_paragraph.geometry.as_ref().expect("geometry"),
        height_scale,
        width_scale,
        zoom_scale,
    );

    // Compare line for a paragraph.
    assert_eq!(mojo_paragraph.lines.len(), 1);
    let server_line = &server_paragraph.lines[0];
    let mojo_line = &mojo_paragraph.lines[0];
    verify_geometries_are_equal(
        server_line.geometry.as_ref().expect("geometry"),
        mojo_line.geometry.as_ref().expect("geometry"),
        height_scale,
        width_scale,
        zoom_scale,
    );

    // Compare words in line.
    assert_eq!(mojo_line.words.len(), 1);
    let mojo_word = &mojo_line.words[0];
    let test_word_struct = &text_struct.lines[0].words[0];
    assert_eq!(mojo_word.plain_text, test_word_struct.plain_text);
    assert_eq!(
        mojo_word.text_separator.as_deref(),
        Some(test_word_struct.text_separator)
    );
    let server_word = &server_line.words[0];
    verify_geometries_are_equal(
        server_word.geometry.as_ref().expect("geometry"),
        mojo_word.geometry.as_ref().expect("geometry"),
        height_scale,
        width_scale,
        zoom_scale,
    );
    assert_eq!(
        mojo_word.writing_direction,
        Some(mojom::WritingDirection::LeftToRight)
    );
    assert_eq!(
        mojo_word.formula_metadata.as_ref().expect("metadata").latex,
        test_word_struct.formula_metadata_latex
    );
}

/// The numbers of `lens::mojom::WritingDirection` in `text.mojom`: the C++ casts
/// the proto value to this enum, so the values must match.
#[test]
fn mojom_writing_direction_has_the_numbers_of_the_mojom_file() {
    assert_eq!(mojom::WritingDirection::LeftToRight as i32, 0);
    assert_eq!(mojom::WritingDirection::RightToLeft as i32, 1);
    assert_eq!(mojom::WritingDirection::TopToBottom as i32, 2);
}

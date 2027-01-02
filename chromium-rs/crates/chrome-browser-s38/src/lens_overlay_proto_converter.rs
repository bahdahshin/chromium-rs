// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/lens/lens_overlay_proto_converter.{h,cc}`.
//!
//! The generated lens server protos and the lens mojom types are not in any
//! crate of this tree. The modules `proto` and `mojom` below hold hand-written
//! stand-ins with the fields that the converter reads, and the tests build the
//! messages with them.

use ui_gfx_s1::geometry::{PointF, SizeF};
use ui_gfx_s2::geometry::rect_f::RectF;

/// The lens server messages that the converter reads (`lens::LensOverlayServerResponse`
/// and the messages below it). A proto field that the C++ checks with `has_`
/// is an `Option`, and any other field is a value.
pub mod proto {
    /// `lens::CoordinateType`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum CoordinateType {
        #[default]
        Unspecified,
        Normalized,
        Image,
    }

    /// `lens::Polygon::VertexOrdering`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum VertexOrdering {
        #[default]
        Unspecified,
        Clockwise,
        CounterClockwise,
    }

    /// `lens::WritingDirection`. Only the value that the tests use is given.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum WritingDirection {
        #[default]
        DefaultWritingDirectionLeftToRight,
    }

    /// `lens::Polygon::Vertex`.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Vertex {
        pub x: f32,
        pub y: f32,
    }

    /// `lens::Polygon`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Polygon {
        pub vertex: Vec<Vertex>,
        pub vertex_ordering: VertexOrdering,
        pub coordinate_type: CoordinateType,
    }

    /// `lens::Geometry::BoundingBox`.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct BoundingBox {
        pub center_x: f32,
        pub center_y: f32,
        pub width: f32,
        pub height: f32,
        pub rotation_z: f32,
        pub coordinate_type: CoordinateType,
    }

    /// `lens::Geometry`. The bounding box is unset until `has_bounding_box`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Geometry {
        pub bounding_box: Option<BoundingBox>,
        pub segmentation_polygon: Vec<Polygon>,
    }

    /// `lens::ZoomedCrop::Rect`: the size of a crop.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Rect {
        pub width: f32,
        pub height: f32,
    }

    /// `lens::ZoomedCrop`.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct ZoomedCrop {
        pub zoom: f32,
        pub crop: Rect,
    }

    /// `lens::OverlayObject::InteractionProperties`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct InteractionProperties {
        pub select_on_tap: bool,
    }

    /// `lens::OverlayObject`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct OverlayObject {
        pub id: String,
        pub interaction_properties: Option<InteractionProperties>,
        pub geometry: Option<Geometry>,
    }

    /// `lens::TextLayout::Word`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Word {
        pub plain_text: String,
        pub text_separator: Option<String>,
        pub geometry: Option<Geometry>,
        pub formula_metadata: Option<FormulaMetadata>,
    }

    /// `lens::FormulaMetadata`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct FormulaMetadata {
        pub latex: String,
    }

    /// `lens::TextLayout::Line`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Line {
        pub words: Vec<Word>,
        pub geometry: Option<Geometry>,
    }

    /// `lens::TextLayout::Paragraph`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Paragraph {
        pub content_language: String,
        pub lines: Vec<Line>,
        pub geometry: Option<Geometry>,
        pub writing_direction: WritingDirection,
    }

    /// `lens::TextLayout`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TextLayout {
        pub paragraphs: Vec<Paragraph>,
    }

    /// `lens::Text`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Text {
        pub content_language: String,
        pub text_layout: Option<TextLayout>,
    }

    /// `lens::ObjectsResponse`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ObjectsResponse {
        pub overlay_objects: Vec<OverlayObject>,
        pub text: Option<Text>,
    }

    /// `lens::LensOverlayInteractionResponse`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct LensOverlayInteractionResponse {
        pub text: Option<Text>,
    }

    /// `lens::LensOverlayServerResponse`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct LensOverlayServerResponse {
        pub objects_response: Option<ObjectsResponse>,
        pub interaction_response: Option<LensOverlayInteractionResponse>,
    }
}

/// The lens mojom types that the converter writes.
pub mod mojom {
    use super::{PointF, RectF, SizeF};

    /// `lens::mojom::Polygon::VertexOrdering`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum PolygonVertexOrdering {
        #[default]
        Unspecified,
        Clockwise,
        CounterClockwise,
    }

    /// `lens::mojom::Polygon::CoordinateType`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum PolygonCoordinateType {
        #[default]
        Unspecified,
        Normalized,
        Image,
    }

    /// `lens::mojom::CenterRotatedBox::CoordinateType`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum CenterRotatedBoxCoordinateType {
        #[default]
        Unspecified,
        Normalized,
        Image,
    }

    /// `lens::mojom::WritingDirection` (`text.mojom`). The discriminants are the
    /// numbers of the mojom file.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum WritingDirection {
        #[default]
        LeftToRight = 0,
        RightToLeft = 1,
        TopToBottom = 2,
    }

    /// `lens::mojom::Vertex`.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Vertex {
        pub x: f32,
        pub y: f32,
    }

    /// `lens::mojom::Polygon`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Polygon {
        pub vertex: Vec<Vertex>,
        pub vertex_ordering: PolygonVertexOrdering,
        pub coordinate_type: PolygonCoordinateType,
    }

    /// `lens::mojom::CenterRotatedBox`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct CenterRotatedBox {
        /// `box`: the origin is the center point, and the size is the box size.
        pub box_rect: RectF,
        pub coordinate_type: CenterRotatedBoxCoordinateType,
        pub rotation: f32,
    }

    impl CenterRotatedBox {
        /// `box.origin()`.
        pub fn origin(&self) -> &PointF {
            self.box_rect.origin()
        }

        /// `box.size()`.
        pub fn size(&self) -> &SizeF {
            self.box_rect.size()
        }
    }

    /// `lens::mojom::Geometry`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Geometry {
        pub bounding_box: Option<CenterRotatedBox>,
        pub segmentation_polygon: Vec<Polygon>,
    }

    /// `lens::mojom::OverlayObject`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct OverlayObject {
        pub id: String,
        pub geometry: Option<Geometry>,
    }

    /// `lens::mojom::FormulaMetadata`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct FormulaMetadata {
        pub latex: String,
    }

    /// `lens::mojom::Word`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Word {
        pub plain_text: String,
        /// `string? text_separator`: unset when the proto has no separator.
        pub text_separator: Option<String>,
        pub geometry: Option<Geometry>,
        pub formula_metadata: Option<FormulaMetadata>,
        pub writing_direction: Option<WritingDirection>,
    }

    /// `lens::mojom::Line`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Line {
        pub words: Vec<Word>,
        pub geometry: Option<Geometry>,
    }

    /// `lens::mojom::Paragraph`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Paragraph {
        pub content_language: String,
        pub lines: Vec<Line>,
        pub geometry: Option<Geometry>,
        pub writing_direction: Option<WritingDirection>,
    }

    /// `lens::mojom::TextLayout`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TextLayout {
        pub paragraphs: Vec<Paragraph>,
    }

    /// `lens::mojom::Text`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Text {
        pub content_language: String,
        pub text_layout: Option<TextLayout>,
    }
}

use mojom::{
    CenterRotatedBoxCoordinateType, PolygonCoordinateType, PolygonVertexOrdering,
    WritingDirection as MojomWritingDirection,
};
use proto::{CoordinateType, VertexOrdering, WritingDirection};

/// The mojom vertex ordering of a proto vertex ordering.
pub(crate) fn proto_to_mojo_vertex_ordering(ordering: VertexOrdering) -> PolygonVertexOrdering {
    match ordering {
        VertexOrdering::Unspecified => PolygonVertexOrdering::Unspecified,
        VertexOrdering::Clockwise => PolygonVertexOrdering::Clockwise,
        VertexOrdering::CounterClockwise => PolygonVertexOrdering::CounterClockwise,
    }
}

/// The mojom polygon coordinate type of a proto coordinate type.
pub(crate) fn proto_to_mojo_polygon_coordinate_type(
    coordinate_type: CoordinateType,
) -> PolygonCoordinateType {
    match coordinate_type {
        CoordinateType::Unspecified => PolygonCoordinateType::Unspecified,
        CoordinateType::Normalized => PolygonCoordinateType::Normalized,
        CoordinateType::Image => PolygonCoordinateType::Image,
    }
}

/// The mojom center rotated box coordinate type of a proto coordinate type.
pub(crate) fn proto_to_mojo_box_coordinate_type(
    coordinate_type: CoordinateType,
) -> CenterRotatedBoxCoordinateType {
    match coordinate_type {
        CoordinateType::Unspecified => CenterRotatedBoxCoordinateType::Unspecified,
        CoordinateType::Normalized => CenterRotatedBoxCoordinateType::Normalized,
        CoordinateType::Image => CenterRotatedBoxCoordinateType::Image,
    }
}

/// The mojom writing direction of a proto writing direction.
fn proto_to_mojo_writing_direction(direction: WritingDirection) -> MojomWritingDirection {
    match direction {
        // The C++ casts the proto value to the mojom enum, and the only proto
        // value here is the first one, which is 0 and is `kLeftToRight`.
        WritingDirection::DefaultWritingDirectionLeftToRight => MojomWritingDirection::LeftToRight,
    }
}

/// `CreatePolygonMojomFromProto`.
fn create_polygon_mojom_from_proto(proto_polygon: &proto::Polygon) -> mojom::Polygon {
    mojom::Polygon {
        vertex: proto_polygon
            .vertex
            .iter()
            .map(|vertex| mojom::Vertex {
                x: vertex.x,
                y: vertex.y,
            })
            .collect(),
        vertex_ordering: proto_to_mojo_vertex_ordering(proto_polygon.vertex_ordering),
        coordinate_type: proto_to_mojo_polygon_coordinate_type(proto_polygon.coordinate_type),
    }
}

/// `CreateGeometryMojomFromProto`. If `region_crop_box` is given, the geometry is
/// scaled by the region, so that it is normalized by the full image.
fn create_geometry_mojom_from_proto(
    response_geometry: &proto::Geometry,
    region_crop_box: Option<&proto::ZoomedCrop>,
) -> mojom::Geometry {
    let mut geometry = mojom::Geometry::default();
    let Some(bounding_box_response) = response_geometry.bounding_box else {
        return geometry;
    };

    let width_scale = region_crop_box.map_or(1.0, |crop| crop.crop.width);
    let height_scale = region_crop_box.map_or(1.0, |crop| crop.crop.height);
    let zoom_scale = region_crop_box.map_or(1.0, |crop| crop.zoom);

    let box_size = SizeF::new(
        bounding_box_response.width * width_scale * zoom_scale,
        bounding_box_response.height * height_scale * zoom_scale,
    );
    let center_point = PointF::new(
        bounding_box_response.center_x * width_scale * zoom_scale,
        bounding_box_response.center_y * height_scale * zoom_scale,
    );
    let mut box_rect = RectF::default();
    box_rect.set_origin(center_point);
    box_rect.set_size(box_size);

    geometry.bounding_box = Some(mojom::CenterRotatedBox {
        box_rect,
        coordinate_type: proto_to_mojo_box_coordinate_type(bounding_box_response.coordinate_type),
        rotation: bounding_box_response.rotation_z,
    });
    geometry.segmentation_polygon = response_geometry
        .segmentation_polygon
        .iter()
        .map(create_polygon_mojom_from_proto)
        .collect();
    geometry
}

/// `CreateWordMojomFromProto`.
fn create_word_mojom_from_proto(
    proto_word: &proto::Word,
    region_crop_box: Option<&proto::ZoomedCrop>,
    writing_direction: WritingDirection,
) -> mojom::Word {
    mojom::Word {
        plain_text: proto_word.plain_text.clone(),
        text_separator: proto_word.text_separator.clone(),
        geometry: proto_word
            .geometry
            .as_ref()
            .map(|geometry| create_geometry_mojom_from_proto(geometry, region_crop_box)),
        formula_metadata: proto_word.formula_metadata.as_ref().map(|metadata| {
            mojom::FormulaMetadata {
                latex: metadata.latex.clone(),
            }
        }),
        writing_direction: Some(proto_to_mojo_writing_direction(writing_direction)),
    }
}

/// `CreateLineMojomFromProto`.
fn create_line_mojom_from_proto(
    proto_line: &proto::Line,
    region_crop_box: Option<&proto::ZoomedCrop>,
    writing_direction: WritingDirection,
) -> mojom::Line {
    mojom::Line {
        words: proto_line
            .words
            .iter()
            .map(|word| create_word_mojom_from_proto(word, region_crop_box, writing_direction))
            .collect(),
        geometry: proto_line
            .geometry
            .as_ref()
            .map(|geometry| create_geometry_mojom_from_proto(geometry, region_crop_box)),
    }
}

/// `CreateParagraphMojomFromProto`.
fn create_paragraph_mojom_from_proto(
    proto_paragraph: &proto::Paragraph,
    region_crop_box: Option<&proto::ZoomedCrop>,
) -> mojom::Paragraph {
    mojom::Paragraph {
        content_language: proto_paragraph.content_language.clone(),
        lines: proto_paragraph
            .lines
            .iter()
            .map(|line| {
                create_line_mojom_from_proto(
                    line,
                    region_crop_box,
                    proto_paragraph.writing_direction,
                )
            })
            .collect(),
        geometry: proto_paragraph
            .geometry
            .as_ref()
            .map(|geometry| create_geometry_mojom_from_proto(geometry, region_crop_box)),
        writing_direction: Some(proto_to_mojo_writing_direction(
            proto_paragraph.writing_direction,
        )),
    }
}

/// `CreateTextMojomFromProto`.
fn create_text_mojom_from_proto(
    response_text: &proto::Text,
    region_crop_box: Option<&proto::ZoomedCrop>,
) -> mojom::Text {
    mojom::Text {
        content_language: response_text.content_language.clone(),
        text_layout: response_text
            .text_layout
            .as_ref()
            .map(|text_layout| mojom::TextLayout {
                paragraphs: text_layout
                    .paragraphs
                    .iter()
                    .map(|paragraph| create_paragraph_mojom_from_proto(paragraph, region_crop_box))
                    .collect(),
            }),
    }
}

/// Returns a list of overlay object mojom pointers created from the lens overlay
/// server response. Only the objects that can be selected on tap are kept.
pub fn create_objects_mojom_array_from_server_response(
    response: &proto::LensOverlayServerResponse,
) -> Vec<mojom::OverlayObject> {
    let Some(objects_response) = response.objects_response.as_ref() else {
        return Vec::new();
    };
    if objects_response.overlay_objects.is_empty() {
        return Vec::new();
    }
    objects_response
        .overlay_objects
        .iter()
        .filter(|response_object| {
            response_object
                .interaction_properties
                .is_some_and(|properties| properties.select_on_tap)
        })
        .map(|response_object| mojom::OverlayObject {
            id: response_object.id.clone(),
            geometry: response_object
                .geometry
                .as_ref()
                .map(|geometry| create_geometry_mojom_from_proto(geometry, None)),
        })
        .collect()
}

/// Returns a text mojom object from a lens overlay server response, or `None`
/// if there is no text in the response.
pub fn create_text_mojom_from_server_response(
    response: &proto::LensOverlayServerResponse,
) -> Option<mojom::Text> {
    let response_text = response.objects_response.as_ref()?.text.as_ref()?;
    Some(create_text_mojom_from_proto(response_text, None))
}

/// Returns a text mojom object from a lens overlay interaction response, or
/// `None` if there is no text in the response. The `region_crop_box` scales the
/// text geometry relative to the full page.
pub fn create_text_mojom_from_interaction_response(
    response: &proto::LensOverlayInteractionResponse,
    region_crop_box: &proto::ZoomedCrop,
) -> Option<mojom::Text> {
    let response_text = response.text.as_ref()?;
    Some(create_text_mojom_from_proto(
        response_text,
        Some(region_crop_box),
    ))
}

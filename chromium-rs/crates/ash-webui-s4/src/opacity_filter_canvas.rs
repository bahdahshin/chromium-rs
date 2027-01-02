// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `skia/ext/opacity_filter_canvas.{h,cc}`.
//!
//! `SkPaintFilterCanvas` is not in any crate, so it is the trait
//! [`SkPaintFilterCanvas`] with the four draw functions that
//! [`OpacityFilterCanvas`] calls on its base class. The target canvas is the
//! type `C` that implements the trait. In the C++, the base class calls the
//! virtual `onFilter()` for each draw and draws with the filtered paint. Here
//! [`OpacityFilterCanvas`] filters the paint itself before it calls the trait,
//! so the trait functions draw with the paint that they get. `SkPaint` is the small struct [`SkPaint`], which has only the alpha
//! that the filter reads and writes.
//!
//! The image, picture and image-set types are associated types of the trait,
//! because Skia is not in the tree. `SkSamplingOptions` is the associated type
//! `Sampling`, and `SrcRectConstraint` is [`SrcRectConstraint`].

/// `SkPaint`, reduced to the alpha that `OpacityFilterCanvas::onFilter` reads
/// with `getAlphaf()` and writes with `setAlphaf()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkPaint {
    alphaf: f32,
}

impl Default for SkPaint {
    /// `SkPaint()`: opaque, so the alpha is 1.
    fn default() -> Self {
        Self { alphaf: 1.0 }
    }
}

impl SkPaint {
    /// `SkPaint::getAlphaf()`.
    pub fn alphaf(&self) -> f32 {
        self.alphaf
    }

    /// `SkPaint::setAlphaf()`.
    pub fn set_alphaf(&mut self, alphaf: f32) {
        self.alphaf = alphaf;
    }
}

/// `SkCanvas::SrcRectConstraint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SrcRectConstraint {
    Strict,
    Fast,
}

/// The calls that `OpacityFilterCanvas` makes on `SkPaintFilterCanvas` and on
/// the `SkCanvas` under it.
pub trait SkPaintFilterCanvas {
    /// `SkImage`.
    type Image;
    /// `SkPicture`.
    type Picture;
    /// `SkCanvas::ImageSetEntry`.
    type ImageSetEntry;
    /// `SkMatrix`.
    type Matrix;
    /// `SkSamplingOptions`.
    type Sampling: Clone + Default;

    /// `SkPaintFilterCanvas::onDrawImage2()` after its filter: draws on the
    /// canvas with the filtered paint.
    fn inherited_on_draw_image2(
        &mut self,
        image: &Self::Image,
        dx: f32,
        dy: f32,
        sampling: Self::Sampling,
        paint: Option<&SkPaint>,
    );

    /// `SkPaintFilterCanvas::onDrawImageRect2()`.
    fn inherited_on_draw_image_rect2(
        &mut self,
        image: &Self::Image,
        src: [f32; 4],
        dst: [f32; 4],
        sampling: Self::Sampling,
        paint: Option<&SkPaint>,
        constraint: SrcRectConstraint,
    );

    /// `SkPaintFilterCanvas::onDrawEdgeAAImageSet2()`. `dst_clips` and
    /// `pre_view_matrices` are the arrays that C++ passes with `count`.
    fn inherited_on_draw_edge_aa_image_set2(
        &mut self,
        image_set: &[Self::ImageSetEntry],
        dst_clips: &[[f32; 2]],
        pre_view_matrices: &[Self::Matrix],
        sampling: Self::Sampling,
        paint: Option<&SkPaint>,
        constraint: SrcRectConstraint,
    );

    /// `SkCanvas::onDrawPicture()`, which the C++ `OpacityFilterCanvas` calls
    /// by its full name to draw the nested paints with the filtered paint.
    fn sk_canvas_on_draw_picture(
        &mut self,
        picture: &Self::Picture,
        matrix: Option<&Self::Matrix>,
        paint: Option<&SkPaint>,
    );
}

/// `skia::OpacityFilterCanvas`: sets an opacity on every draw call to a canvas,
/// and can disable image filtering.
///
/// The opacity is correct only when there is at most one opaque, non-layer
/// draw for every pixel of the surface.
pub struct OpacityFilterCanvas<C: SkPaintFilterCanvas> {
    canvas: C,
    opacity: f32,
    disable_image_filtering: bool,
}

impl<C: SkPaintFilterCanvas> OpacityFilterCanvas<C> {
    /// `OpacityFilterCanvas::OpacityFilterCanvas()`.
    pub fn new(canvas: C, opacity: f32, disable_image_filtering: bool) -> Self {
        Self {
            canvas,
            opacity,
            disable_image_filtering,
        }
    }

    /// The canvas under the filter.
    pub fn canvas(&self) -> &C {
        &self.canvas
    }

    /// `OpacityFilterCanvas::onFilter()`: multiplies the alpha of the paint by
    /// the opacity when the opacity is below 1. Always returns true.
    pub fn on_filter(&self, paint: &mut SkPaint) -> bool {
        if self.opacity < 1.0 {
            paint.set_alphaf(paint.alphaf() * self.opacity);
        }
        true
    }

    /// The paint that the base class draws with: a copy of `paint`, or the
    /// default paint when there is none, after [`Self::on_filter`].
    fn filtered(&self, paint: Option<&SkPaint>) -> SkPaint {
        let mut filtered_paint = paint.copied().unwrap_or_default();
        self.on_filter(&mut filtered_paint);
        filtered_paint
    }

    /// The sampling that the draw calls pass on: the default options when
    /// image filtering is disabled, otherwise `sampling`.
    fn sampling_for(&self, sampling: C::Sampling) -> C::Sampling {
        if self.disable_image_filtering {
            C::Sampling::default()
        } else {
            sampling
        }
    }

    /// `OpacityFilterCanvas::onDrawImage2()`.
    pub fn on_draw_image2(
        &mut self,
        image: &C::Image,
        dx: f32,
        dy: f32,
        sampling: C::Sampling,
        paint: Option<&SkPaint>,
    ) {
        let sampling = self.sampling_for(sampling);
        let paint = self.filtered(paint);
        self.canvas
            .inherited_on_draw_image2(image, dx, dy, sampling, Some(&paint));
    }

    /// `OpacityFilterCanvas::onDrawImageRect2()`.
    pub fn on_draw_image_rect2(
        &mut self,
        image: &C::Image,
        src: [f32; 4],
        dst: [f32; 4],
        sampling: C::Sampling,
        paint: Option<&SkPaint>,
        constraint: SrcRectConstraint,
    ) {
        let sampling = self.sampling_for(sampling);
        let paint = self.filtered(paint);
        self.canvas.inherited_on_draw_image_rect2(
            image,
            src,
            dst,
            sampling,
            Some(&paint),
            constraint,
        );
    }

    /// `OpacityFilterCanvas::onDrawEdgeAAImageSet2()`.
    pub fn on_draw_edge_aa_image_set2(
        &mut self,
        image_set: &[C::ImageSetEntry],
        dst_clips: &[[f32; 2]],
        pre_view_matrices: &[C::Matrix],
        sampling: C::Sampling,
        paint: Option<&SkPaint>,
        constraint: SrcRectConstraint,
    ) {
        let sampling = self.sampling_for(sampling);
        let paint = self.filtered(paint);
        self.canvas.inherited_on_draw_edge_aa_image_set2(
            image_set,
            dst_clips,
            pre_view_matrices,
            sampling,
            Some(&paint),
            constraint,
        );
    }

    /// `OpacityFilterCanvas::onDrawPicture()`: filters a copy of the paint
    /// (the default paint when `paint` is `None`) and draws the picture with it,
    /// so that the nested paints are filtered too.
    pub fn on_draw_picture(
        &mut self,
        picture: &C::Picture,
        matrix: Option<&C::Matrix>,
        paint: Option<&SkPaint>,
    ) {
        let mut filtered_paint = paint.copied().unwrap_or_default();
        if self.on_filter(&mut filtered_paint) {
            self.canvas
                .sk_canvas_on_draw_picture(picture, matrix, Some(&filtered_paint));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canvas that records the calls that reach the base class.
    #[derive(Default)]
    struct RecordingCanvas {
        calls: Vec<String>,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct Sampling {
        cubic: bool,
    }

    impl SkPaintFilterCanvas for RecordingCanvas {
        type Image = &'static str;
        type Picture = &'static str;
        type ImageSetEntry = u32;
        type Matrix = u32;
        type Sampling = Sampling;

        fn inherited_on_draw_image2(
            &mut self,
            image: &Self::Image,
            dx: f32,
            dy: f32,
            sampling: Self::Sampling,
            paint: Option<&SkPaint>,
        ) {
            self.calls.push(format!(
                "image2 {image} {dx} {dy} {} {}",
                sampling.cubic,
                paint.map_or(-1.0, |p| p.alphaf())
            ));
        }

        fn inherited_on_draw_image_rect2(
            &mut self,
            image: &Self::Image,
            src: [f32; 4],
            dst: [f32; 4],
            sampling: Self::Sampling,
            paint: Option<&SkPaint>,
            constraint: SrcRectConstraint,
        ) {
            self.calls.push(format!(
                "rect2 {image} {src:?} {dst:?} {} {} {constraint:?}",
                sampling.cubic,
                paint.map_or(-1.0, |p| p.alphaf())
            ));
        }

        fn inherited_on_draw_edge_aa_image_set2(
            &mut self,
            image_set: &[Self::ImageSetEntry],
            dst_clips: &[[f32; 2]],
            pre_view_matrices: &[Self::Matrix],
            sampling: Self::Sampling,
            paint: Option<&SkPaint>,
            constraint: SrcRectConstraint,
        ) {
            self.calls.push(format!(
                "set2 {image_set:?} {} {} {} {} {constraint:?}",
                dst_clips.len(),
                pre_view_matrices.len(),
                sampling.cubic,
                paint.map_or(-1.0, |p| p.alphaf())
            ));
        }

        fn sk_canvas_on_draw_picture(
            &mut self,
            picture: &Self::Picture,
            matrix: Option<&Self::Matrix>,
            paint: Option<&SkPaint>,
        ) {
            self.calls.push(format!(
                "picture {picture} {:?} {}",
                matrix,
                paint.map_or(-1.0, |p| p.alphaf())
            ));
        }
    }

    fn cubic() -> Sampling {
        Sampling { cubic: true }
    }

    #[test]
    fn filter_multiplies_alpha_below_full_opacity() {
        let canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 0.5, false);
        let mut paint = SkPaint::default();
        assert!(canvas.on_filter(&mut paint));
        assert_eq!(0.5, paint.alphaf());
    }

    #[test]
    fn filter_keeps_alpha_at_full_opacity() {
        let canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 1.0, false);
        let mut paint = SkPaint::default();
        paint.set_alphaf(0.25);
        assert!(canvas.on_filter(&mut paint));
        assert_eq!(0.25, paint.alphaf());
    }

    #[test]
    fn default_paint_is_opaque() {
        assert_eq!(1.0, SkPaint::default().alphaf());
    }

    #[test]
    fn draw_image_keeps_sampling_unless_disabled() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 1.0, false);
        canvas.on_draw_image2(&"a", 1.0, 2.0, cubic(), None);
        assert_eq!(vec!["image2 a 1 2 true 1"], canvas.canvas().calls);

        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 1.0, true);
        canvas.on_draw_image2(&"a", 1.0, 2.0, cubic(), None);
        assert_eq!(vec!["image2 a 1 2 false 1"], canvas.canvas().calls);
    }

    #[test]
    fn draw_image_rect_disables_filtering_and_passes_paint() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 1.0, true);
        canvas.on_draw_image_rect2(
            &"b",
            [0.0, 0.0, 1.0, 1.0],
            [2.0, 2.0, 3.0, 3.0],
            cubic(),
            None,
            SrcRectConstraint::Fast,
        );
        assert_eq!(
            vec!["rect2 b [0.0, 0.0, 1.0, 1.0] [2.0, 2.0, 3.0, 3.0] false 1 Fast"],
            canvas.canvas().calls
        );
    }

    #[test]
    fn draw_image_rect_keeps_sampling_and_strict_constraint() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 1.0, false);
        let paint = SkPaint::default();
        canvas.on_draw_image_rect2(
            &"b",
            [0.0; 4],
            [1.0; 4],
            cubic(),
            Some(&paint),
            SrcRectConstraint::Strict,
        );
        assert_eq!(
            vec!["rect2 b [0.0, 0.0, 0.0, 0.0] [1.0, 1.0, 1.0, 1.0] true 1 Strict"],
            canvas.canvas().calls
        );
    }

    #[test]
    fn draw_image_set_disables_filtering_and_passes_arrays() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 1.0, true);
        canvas.on_draw_edge_aa_image_set2(
            &[7, 8],
            &[[0.0, 0.0], [1.0, 1.0]],
            &[3],
            cubic(),
            None,
            SrcRectConstraint::Strict,
        );
        assert_eq!(
            vec!["set2 [7, 8] 2 1 false 1 Strict"],
            canvas.canvas().calls
        );
    }

    #[test]
    fn draw_picture_filters_a_copy_of_the_paint() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 0.5, false);
        let mut paint = SkPaint::default();
        paint.set_alphaf(0.5);
        canvas.on_draw_picture(&"p", Some(&9), Some(&paint));
        assert_eq!(0.5, paint.alphaf());
        assert_eq!(vec!["picture p Some(9) 0.25"], canvas.canvas().calls);
    }

    #[test]
    fn draw_picture_without_paint_uses_the_default_paint() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 0.5, false);
        canvas.on_draw_picture(&"p", None, None);
        assert_eq!(vec!["picture p None 0.5"], canvas.canvas().calls);
    }

    #[test]
    fn image_draws_use_the_opacity() {
        let mut canvas = OpacityFilterCanvas::new(RecordingCanvas::default(), 0.5, false);
        let mut paint = SkPaint::default();
        paint.set_alphaf(0.5);
        canvas.on_draw_image2(&"a", 1.0, 2.0, cubic(), Some(&paint));
        canvas.on_draw_image_rect2(
            &"b",
            [0.0; 4],
            [1.0; 4],
            cubic(),
            None,
            SrcRectConstraint::Fast,
        );
        canvas.on_draw_edge_aa_image_set2(
            &[7],
            &[],
            &[],
            cubic(),
            Some(&paint),
            SrcRectConstraint::Fast,
        );
        assert_eq!(0.5, paint.alphaf());
        assert_eq!(
            vec![
                "image2 a 1 2 true 0.25",
                "rect2 b [0.0, 0.0, 0.0, 0.0] [1.0, 1.0, 1.0, 1.0] true 0.5 Fast",
                "set2 [7] 0 0 true 0.25 Fast",
            ],
            canvas.canvas().calls
        );
    }
}

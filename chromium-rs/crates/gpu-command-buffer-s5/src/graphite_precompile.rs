// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::GraphitePerformPrecompilation`: runs Skia's Graphite precompilation for
//! the paint and draw combinations that Chrome uses.
//!
//! The C++ file is copied from Skia's ChromePrecompileTest. The Skia calls are
//! not ported. [`PrecompileBackend`] stands for them, and the caller supplies
//! the backend. The cases below are the same as in the C++, in the same order.
//!
//! The paint options, the flags and the render pass properties are plain values
//! here. Skia's bit values for [`DrawTypeFlags`] are not in this tree, so the
//! backend maps them.

use third_party_api::skia::{AlphaType, ColorType};

/// `SkBlendMode`. Only the modes that this file uses are here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Clear,
    Src,
    SrcOver,
    DstIn,
}

/// `SkTileMode`. Only the modes that this file uses are here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileMode {
    Clamp,
    Repeat,
}

/// `skgpu::graphite::DepthStencilFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthStencilFlags {
    Depth,
    DepthStencil,
}

/// `skgpu::graphite::PrecompileShaders::GradientShaderFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientShaderFlags {
    Small,
    NoLarge,
}

/// `skgpu::graphite::PrecompileShaders::ImageShaderFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageShaderFlags {
    ExcludeCubic,
}

/// `skgpu::graphite::PrecompileShaders::YUVImageShaderFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YUVImageShaderFlags {
    ExcludeCubic,
    NoCubicNoNonSwizzledHW,
}

/// `skgpu::graphite::DrawTypeFlags`: a set of draw types, combined with `|`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawTypeFlags(u32);

impl DrawTypeFlags {
    pub const NONE: DrawTypeFlags = DrawTypeFlags(0);
    pub const BITMAP_TEXT_MASK: DrawTypeFlags = DrawTypeFlags(1 << 0);
    pub const BITMAP_TEXT_COLOR: DrawTypeFlags = DrawTypeFlags(1 << 1);
    pub const ANALYTIC_RRECT: DrawTypeFlags = DrawTypeFlags(1 << 2);
    pub const NON_AA_FILL_RECT: DrawTypeFlags = DrawTypeFlags(1 << 3);
    pub const PER_EDGE_AA_QUAD: DrawTypeFlags = DrawTypeFlags(1 << 4);
    pub const SIMPLE_SHAPE: DrawTypeFlags = DrawTypeFlags(1 << 5);
    pub const NON_SIMPLE_SHAPE: DrawTypeFlags = DrawTypeFlags(1 << 6);
}

impl std::ops::BitOr for DrawTypeFlags {
    type Output = DrawTypeFlags;

    fn bitor(self, other: DrawTypeFlags) -> DrawTypeFlags {
        DrawTypeFlags(self.0 | other.0)
    }
}

/// `SkGradient::Interpolation::ColorSpace`. Only `kSRGB` is used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpolationColorSpace {
    Srgb,
}

/// `SkGradient::Interpolation::HueMethod`. Only `kShorter` is used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HueMethod {
    Shorter,
}

/// `SkGradient::Interpolation` with the fields that this file sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GradientInterpolation {
    pub in_premul: bool,
    pub color_space: InterpolationColorSpace,
    pub hue_method: HueMethod,
}

/// `SkColorInfo`, with the color space that may be null.
#[derive(Clone, Debug)]
pub struct ColorInfo<CS> {
    pub color_type: ColorType,
    pub alpha_type: AlphaType,
    pub color_space: Option<CS>,
}

/// `skgpu::graphite::RenderPassProperties`.
#[derive(Clone, Debug)]
pub struct RenderPassProperties<CS> {
    pub depth_stencil_flags: DepthStencilFlags,
    pub color_type: ColorType,
    pub dst_color_space: Option<CS>,
    pub requires_msaa: bool,
}

/// `skgpu::graphite::PaintOptions`: the shaders, color filters and blend modes
/// that a paint may use. The defaults are `dither` false and
/// `paint_color_is_opaque` true.
#[derive(Clone, Debug)]
pub struct PaintOptions<S, F> {
    shaders: Vec<S>,
    color_filters: Vec<F>,
    blend_modes: Vec<BlendMode>,
    dither: bool,
    paint_color_is_opaque: bool,
}

impl<S, F> Default for PaintOptions<S, F> {
    fn default() -> Self {
        Self {
            shaders: Vec::new(),
            color_filters: Vec::new(),
            blend_modes: Vec::new(),
            dither: false,
            paint_color_is_opaque: true,
        }
    }
}

impl<S, F> PaintOptions<S, F> {
    /// `setShaders`.
    pub fn set_shaders(&mut self, shaders: Vec<S>) {
        self.shaders = shaders;
    }

    /// `setColorFilters`.
    pub fn set_color_filters(&mut self, color_filters: Vec<F>) {
        self.color_filters = color_filters;
    }

    /// `setBlendModes`.
    pub fn set_blend_modes(&mut self, blend_modes: Vec<BlendMode>) {
        self.blend_modes = blend_modes;
    }

    /// `setDither`.
    pub fn set_dither(&mut self, dither: bool) {
        self.dither = dither;
    }

    /// `setPaintColorIsOpaque`.
    pub fn set_paint_color_is_opaque(&mut self, opaque: bool) {
        self.paint_color_is_opaque = opaque;
    }

    /// The shaders that were set.
    pub fn shaders(&self) -> &[S] {
        &self.shaders
    }

    /// The color filters that were set.
    pub fn color_filters(&self) -> &[F] {
        &self.color_filters
    }

    /// The blend modes that were set.
    pub fn blend_modes(&self) -> &[BlendMode] {
        &self.blend_modes
    }

    /// Whether dithering is on.
    pub fn dither(&self) -> bool {
        self.dither
    }

    /// Whether the paint color is opaque.
    pub fn paint_color_is_opaque(&self) -> bool {
        self.paint_color_is_opaque
    }
}

/// The Skia calls that this file makes: the color spaces, the shader and color
/// filter factories, and `skgpu::graphite::Precompile`.
pub trait PrecompileBackend {
    /// `PrecompileShader`.
    type Shader: Clone;
    /// `PrecompileColorFilter`.
    type ColorFilter: Clone;
    /// `SkColorSpace`.
    type ColorSpace: Clone;
    /// `skgpu::graphite::PrecompileContext`.
    type Context;

    /// `SkColorSpace::MakeSRGB()`.
    fn srgb_color_space(&self) -> Option<Self::ColorSpace>;

    /// `SkColorSpace::MakeRGB(SkNamedTransferFn::kSRGB, SkNamedGamut::kAdobeRGB)`.
    fn adobe_rgb_color_space(&self) -> Option<Self::ColorSpace>;

    /// `PrecompileShaders::LinearGradient`. `None` means the default
    /// interpolation.
    fn linear_gradient(
        &self,
        flags: GradientShaderFlags,
        interpolation: Option<GradientInterpolation>,
    ) -> Self::Shader;

    /// `PrecompileShaders::Image`.
    fn image(
        &self,
        flags: ImageShaderFlags,
        color_infos: &[ColorInfo<Self::ColorSpace>],
        tile_modes: &[TileMode],
    ) -> Self::Shader;

    /// `PrecompileShaders::YUVImage`.
    fn yuv_image(
        &self,
        flags: YUVImageShaderFlags,
        color_infos: &[ColorInfo<Self::ColorSpace>],
    ) -> Self::Shader;

    /// `PrecompileColorFilters::Blend`.
    fn blend(&self, blend_modes: &[BlendMode]) -> Self::ColorFilter;

    /// `PrecompileColorFilters::Matrix`.
    fn matrix(&self) -> Self::ColorFilter;

    /// `Precompile`: precompiles the pipelines for these options, draw types
    /// and render pass.
    fn precompile(
        &self,
        context: &mut Self::Context,
        options: &PaintOptions<Self::Shader, Self::ColorFilter>,
        draw_types: DrawTypeFlags,
        render_pass: &RenderPassProperties<Self::ColorSpace>,
    );
}

/// `PaintOptions` for a backend.
pub type PaintOptionsFor<P> =
    PaintOptions<<P as PrecompileBackend>::Shader, <P as PrecompileBackend>::ColorFilter>;

fn solid_srcover<P: PrecompileBackend>(_: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn linear_grad_sm_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![
        backend.linear_gradient(GradientShaderFlags::Small, None)
    ]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn linear_grad_srgb_sm_med_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.linear_gradient(
        GradientShaderFlags::NoLarge,
        Some(GradientInterpolation {
            in_premul: false,
            color_space: InterpolationColorSpace::Srgb,
            hue_method: HueMethod::Shorter,
        }),
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options.set_dither(true);
    paint_options
}

fn xparent_paint_image_premul_hw_and_clamp_srcover<P: PrecompileBackend>(
    backend: &P,
) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let tm = TileMode::Clamp;
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        std::slice::from_ref(&tm),
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options.set_paint_color_is_opaque(false);
    paint_options
}

fn xparent_paint_image_premul_hw_only_srcover<P: PrecompileBackend>(
    backend: &P,
) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options.set_paint_color_is_opaque(false);
    paint_options
}

fn xparent_paint_srcover<P: PrecompileBackend>(_: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options.set_paint_color_is_opaque(false);
    paint_options
}

fn solid_clear_src_srcover<P: PrecompileBackend>(_: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    paint_options.set_blend_modes(vec![BlendMode::Clear, BlendMode::Src, BlendMode::SrcOver]);
    paint_options
}

fn solid_src_srcover<P: PrecompileBackend>(_: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    paint_options.set_blend_modes(vec![BlendMode::Src, BlendMode::SrcOver]);
    paint_options
}

fn image_premul_no_cubic_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let tm = TileMode::Clamp;
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        std::slice::from_ref(&tm),
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_premul_hw_only_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_premul_clamp_no_cubic_dstin<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let tm = TileMode::Clamp;
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        std::slice::from_ref(&tm),
    )]);
    paint_options.set_blend_modes(vec![BlendMode::DstIn]);
    paint_options
}

fn image_premul_hw_only_dstin<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::DstIn]);
    paint_options
}

fn yuv_image_srgb_no_cubic_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: backend.adobe_rgb_color_space(),
    };
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![
        backend.yuv_image(YUVImageShaderFlags::ExcludeCubic, std::slice::from_ref(&ci))
    ]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn yuv_image_srgb_srcover2<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: backend.adobe_rgb_color_space(),
    };
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.yuv_image(
        YUVImageShaderFlags::NoCubicNoNonSwizzledHW,
        std::slice::from_ref(&ci),
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_premul_no_cubic_src_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    let mut paint_options = PaintOptions::default();
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::Src, BlendMode::SrcOver]);
    paint_options
}

fn image_srgb_no_cubic_src<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: backend.adobe_rgb_color_space(),
    };
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::Src]);
    paint_options
}

fn blend_porter_duff_cf_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    // kSrcOver will trigger the PorterDuffBlender.
    paint_options.set_color_filters(vec![backend.blend(&[BlendMode::SrcOver])]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_alpha_hw_only_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::Alpha_8,
        alpha_type: AlphaType::Unpremul,
        color_space: None,
    };
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_alpha_no_cubic_src<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::Alpha_8,
        alpha_type: AlphaType::Unpremul,
        color_space: None,
    };
    let tm = TileMode::Repeat;
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        std::slice::from_ref(&tm),
    )]);
    paint_options.set_blend_modes(vec![BlendMode::Src]);
    paint_options
}

fn image_premul_hw_only_porter_duff_cf_srcover<P: PrecompileBackend>(
    backend: &P,
) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_color_filters(vec![backend.blend(&[BlendMode::SrcOver])]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_premul_hw_only_matrix_cf_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: None,
    };
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_color_filters(vec![backend.matrix()]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

fn image_hw_only_srgb_srcover<P: PrecompileBackend>(backend: &P) -> PaintOptionsFor<P> {
    let mut paint_options = PaintOptions::default();
    let ci = ColorInfo {
        color_type: ColorType::RGBA_8888,
        alpha_type: AlphaType::Premul,
        color_space: backend.adobe_rgb_color_space(),
    };
    paint_options.set_shaders(vec![backend.image(
        ImageShaderFlags::ExcludeCubic,
        std::slice::from_ref(&ci),
        &[],
    )]);
    paint_options.set_blend_modes(vec![BlendMode::SrcOver]);
    paint_options
}

/// `GraphitePerformPrecompilation`. The context is used up by the call, as the
/// C++ `unique_ptr` is.
pub fn graphite_perform_precompilation<P: PrecompileBackend>(
    backend: &P,
    mut precompile_context: P::Context,
) {
    // Single sampled R w/ just depth.
    let r_1_d = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::Depth,
        color_type: ColorType::Alpha_8,
        dst_color_space: None,
        requires_msaa: false,
    };
    // kR_4_DS is not used by any case below, so it is not built.

    // Single sampled BGRA w/ just depth.
    let bgra_1_d = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::Depth,
        color_type: ColorType::BGRA_8888,
        dst_color_space: None,
        requires_msaa: false,
    };
    // MSAA BGRA w/ just depth.
    let bgra_4_d = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::Depth,
        color_type: ColorType::BGRA_8888,
        dst_color_space: None,
        requires_msaa: true,
    };
    // MSAA BGRA w/ depth and stencil.
    let bgra_4_ds = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::DepthStencil,
        color_type: ColorType::BGRA_8888,
        dst_color_space: None,
        requires_msaa: true,
    };
    // The same as kBGRA_1_D but w/ an SRGB colorSpace.
    let bgra_1_d_srgb = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::Depth,
        color_type: ColorType::BGRA_8888,
        dst_color_space: backend.srgb_color_space(),
        requires_msaa: false,
    };
    // The same as kBGRA_1_D but w/ an Adobe RGB colorSpace.
    let bgra_1_d_adobe = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::Depth,
        color_type: ColorType::BGRA_8888,
        dst_color_space: backend.adobe_rgb_color_space(),
        requires_msaa: false,
    };
    // The same as kBGRA_4_DS but w/ an SRGB colorSpace.
    let bgra_4_ds_srgb = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::DepthStencil,
        color_type: ColorType::BGRA_8888,
        dst_color_space: backend.srgb_color_space(),
        requires_msaa: true,
    };
    // The same as kBGRA_4_DS but w/ an Adobe RGB colorSpace.
    let bgra_4_ds_adobe = RenderPassProperties {
        depth_stencil_flags: DepthStencilFlags::DepthStencil,
        color_type: ColorType::BGRA_8888,
        dst_color_space: backend.adobe_rgb_color_space(),
        requires_msaa: true,
    };

    let rrect_and_non_aa_rect = DrawTypeFlags::ANALYTIC_RRECT | DrawTypeFlags::NON_AA_FILL_RECT;
    let quad_and_non_aa_rect = DrawTypeFlags::PER_EDGE_AA_QUAD | DrawTypeFlags::NON_AA_FILL_RECT;

    let cases: Vec<(
        PaintOptionsFor<P>,
        DrawTypeFlags,
        RenderPassProperties<P::ColorSpace>,
    )> = vec![
        (
            blend_porter_duff_cf_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_MASK,
            bgra_1_d.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_MASK,
            bgra_1_d.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_MASK,
            bgra_4_d.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_MASK,
            bgra_4_ds.clone(),
        ),
        (
            linear_grad_sm_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_MASK,
            bgra_4_ds.clone(),
        ),
        (
            blend_porter_duff_cf_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_MASK,
            bgra_4_ds.clone(),
        ),
        (
            xparent_paint_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_COLOR,
            bgra_1_d.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_COLOR,
            bgra_1_d_adobe.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::BITMAP_TEXT_COLOR,
            bgra_4_ds_adobe.clone(),
        ),
        (solid_srcover(backend), rrect_and_non_aa_rect, r_1_d.clone()),
        (
            image_alpha_hw_only_srcover(backend),
            DrawTypeFlags::PER_EDGE_AA_QUAD,
            r_1_d.clone(),
        ),
        (
            image_alpha_no_cubic_src(backend),
            DrawTypeFlags::NON_AA_FILL_RECT,
            r_1_d.clone(),
        ),
        (
            image_premul_clamp_no_cubic_dstin(backend),
            quad_and_non_aa_rect,
            bgra_1_d.clone(),
        ),
        (
            image_premul_hw_only_matrix_cf_srcover(backend),
            DrawTypeFlags::NON_AA_FILL_RECT,
            bgra_1_d.clone(),
        ),
        (
            image_premul_hw_only_porter_duff_cf_srcover(backend),
            DrawTypeFlags::PER_EDGE_AA_QUAD,
            bgra_1_d.clone(),
        ),
        (
            image_premul_no_cubic_srcover(backend),
            DrawTypeFlags::ANALYTIC_RRECT,
            bgra_1_d.clone(),
        ),
        (
            image_premul_no_cubic_src_srcover(backend),
            quad_and_non_aa_rect,
            bgra_1_d.clone(),
        ),
        (
            linear_grad_sm_srcover(backend),
            DrawTypeFlags::NON_AA_FILL_RECT,
            bgra_1_d.clone(),
        ),
        (
            solid_src_srcover(backend),
            DrawTypeFlags::SIMPLE_SHAPE,
            bgra_1_d.clone(),
        ),
        (
            xparent_paint_image_premul_hw_and_clamp_srcover(backend),
            quad_and_non_aa_rect,
            bgra_1_d.clone(),
        ),
        (
            linear_grad_srgb_sm_med_srcover(backend),
            rrect_and_non_aa_rect,
            bgra_1_d_adobe.clone(),
        ),
        (
            image_hw_only_srgb_srcover(backend),
            rrect_and_non_aa_rect,
            bgra_1_d_srgb.clone(),
        ),
        (
            image_srgb_no_cubic_src(backend),
            quad_and_non_aa_rect,
            bgra_1_d_srgb.clone(),
        ),
        (
            yuv_image_srgb_no_cubic_srcover(backend),
            DrawTypeFlags::SIMPLE_SHAPE,
            bgra_1_d_srgb.clone(),
        ),
        (
            image_premul_hw_only_dstin(backend),
            DrawTypeFlags::PER_EDGE_AA_QUAD,
            bgra_4_d.clone(),
        ),
        (
            image_premul_hw_only_srcover(backend),
            quad_and_non_aa_rect,
            bgra_4_d.clone(),
        ),
        (
            solid_src_srcover(backend),
            rrect_and_non_aa_rect,
            bgra_4_d.clone(),
        ),
        (
            blend_porter_duff_cf_srcover(backend),
            DrawTypeFlags::NON_AA_FILL_RECT,
            bgra_4_ds.clone(),
        ),
        (
            image_premul_hw_only_dstin(backend),
            DrawTypeFlags::PER_EDGE_AA_QUAD,
            bgra_4_ds.clone(),
        ),
        (
            image_premul_hw_only_matrix_cf_srcover(backend),
            DrawTypeFlags::NON_AA_FILL_RECT,
            bgra_4_ds.clone(),
        ),
        (
            image_premul_no_cubic_srcover(backend),
            quad_and_non_aa_rect,
            bgra_4_ds.clone(),
        ),
        (
            solid_clear_src_srcover(backend),
            DrawTypeFlags::NON_AA_FILL_RECT,
            bgra_4_ds.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::NON_SIMPLE_SHAPE,
            bgra_4_ds.clone(),
        ),
        (
            solid_srcover(backend),
            DrawTypeFlags::ANALYTIC_RRECT,
            bgra_4_ds.clone(),
        ),
        (
            xparent_paint_image_premul_hw_only_srcover(backend),
            DrawTypeFlags::PER_EDGE_AA_QUAD,
            bgra_4_ds.clone(),
        ),
        (
            linear_grad_srgb_sm_med_srcover(backend),
            rrect_and_non_aa_rect,
            bgra_4_ds_adobe.clone(),
        ),
        (
            image_hw_only_srgb_srcover(backend),
            DrawTypeFlags::ANALYTIC_RRECT,
            bgra_4_ds_srgb.clone(),
        ),
        (
            yuv_image_srgb_srcover2(backend),
            DrawTypeFlags::SIMPLE_SHAPE,
            bgra_4_ds_srgb.clone(),
        ),
    ];
    for (paint_options, draw_types, render_pass) in &cases {
        backend.precompile(
            &mut precompile_context,
            paint_options,
            *draw_types,
            render_pass,
        );
    }
}

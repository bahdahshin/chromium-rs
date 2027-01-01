// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/common/native_pixmap_egl_binding.h` and `.cc`: binds a
//! `NativePixmap` (a dma-buf) to a GL texture through an EGLImage.
//!
//! The EGL and GL calls are the traits [`NativePixmapEglGl`] (with the
//! EGLImage calls of `ui-accessibility-s3`). The EGL enum values are the
//! [`EglDmaBufValues`] the caller gives, because the EGL headers are not in the
//! source tree or in the sandbox. The DRM FourCC codes come from
//! `gpu-command-buffer-s14`, which ports `drm_util_linux.cc`.
//!
//! The C++ `NativePixmapGLBinding` base class is empty, so it is not a trait
//! here. `ScopedTextureBinder` is written out: the previous texture binding
//! is restored after the image is bound. The LOG calls are not written.

use std::sync::Arc;
use std::thread::{self, ThreadId};

use components_viz_s1::shared_image_format::{MultiPlaneFormat, SharedImageFormat};
use gpu_command_buffer_s14::drm_util_linux::get_four_cc_format_from_shared_image_format;
use ui_accessibility_s3::scoped_egl_image::{
    make_scoped_egl_image, EglImageCalls, EglImageKhr, ScopedEglImage, EGL_NO_IMAGE_KHR,
};
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::native_pixmap::NativePixmap;
use ui_gfx_s3::color_space::{ColorSpace, MatrixID, RangeID};

/// `DRM_FORMAT_INVALID`: the FourCC of no format.
pub const DRM_FORMAT_INVALID: u32 = 0;

/// The EGL values that the binding uses. The caller takes them from the EGL
/// headers. Each name is the C macro of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EglDmaBufValues {
    /// `EGL_NO_CONTEXT`.
    pub no_context: usize,
    /// `EGL_WIDTH`.
    pub width: i32,
    /// `EGL_HEIGHT`.
    pub height: i32,
    /// `EGL_NONE`.
    pub none: i32,
    /// `EGL_LINUX_DMA_BUF_EXT`, the target of the image.
    pub linux_dma_buf_ext: u32,
    /// `EGL_LINUX_DRM_FOURCC_EXT`.
    pub linux_drm_fourcc_ext: i32,
    /// `EGL_YUV_COLOR_SPACE_HINT_EXT`.
    pub yuv_color_space_hint_ext: i32,
    /// `EGL_ITU_REC601_EXT`.
    pub itu_rec601_ext: i32,
    /// `EGL_ITU_REC709_EXT`.
    pub itu_rec709_ext: i32,
    /// `EGL_ITU_REC2020_EXT`.
    pub itu_rec2020_ext: i32,
    /// `EGL_SAMPLE_RANGE_HINT_EXT`.
    pub sample_range_hint_ext: i32,
    /// `EGL_YUV_FULL_RANGE_EXT`.
    pub yuv_full_range_ext: i32,
    /// `EGL_YUV_NARROW_RANGE_EXT`.
    pub yuv_narrow_range_ext: i32,
    /// `EGL_DMA_BUF_PLANEn_FD_EXT` for planes 0 to 3.
    pub plane_fd: [i32; 4],
    /// `EGL_DMA_BUF_PLANEn_OFFSET_EXT` for planes 0 to 3.
    pub plane_offset: [i32; 4],
    /// `EGL_DMA_BUF_PLANEn_PITCH_EXT` for planes 0 to 3.
    pub plane_pitch: [i32; 4],
    /// `EGL_DMA_BUF_PLANEn_MODIFIER_LO_EXT` for planes 0 to 3.
    pub plane_modifier_lo: [i32; 4],
    /// `EGL_DMA_BUF_PLANEn_MODIFIER_HI_EXT` for planes 0 to 3.
    pub plane_modifier_hi: [i32; 4],
}

/// The EGL and GL calls of the binding.
pub trait NativePixmapEglGl: EglImageCalls {
    /// `GLSurfaceEGL::GetGLDisplayEGL()->ext->b_EGL_EXT_image_dma_buf_import_modifiers`.
    fn has_dma_buf_import_modifiers(&self) -> bool;

    /// `glBindTexture(target, texture)`. Returns the texture that was bound to
    /// `target` before.
    fn bind_texture(&self, target: u32, texture: u32) -> u32;

    /// `glEGLImageTargetTexture2DOES(target, image)`.
    fn egl_image_target_texture_2d_oes(&self, target: u32, image: EglImageKhr);
}

/// `ui::NativePixmapEGLBinding`.
pub struct NativePixmapEglBinding<'a, P: NativePixmap + ?Sized> {
    calls: &'a dyn NativePixmapEglGl,
    egl_image: ScopedEglImage<'a>,
    size: Size,
    format: SharedImageFormat,
    pixmap: Option<Arc<P>>,
    plane_index: Option<i32>,
    values: EglDmaBufValues,
    thread: ThreadId,
}

impl<'a, P: NativePixmap + ?Sized> NativePixmapEglBinding<'a, P> {
    /// `NativePixmapEGLBinding(const gfx::Size& size, viz::SharedImageFormat
    /// format, std::optional<int> plane_index)`. The binding is owned by the
    /// thread that makes it.
    fn new(
        calls: &'a dyn NativePixmapEglGl,
        size: Size,
        format: SharedImageFormat,
        plane_index: Option<i32>,
        values: EglDmaBufValues,
    ) -> Self {
        NativePixmapEglBinding {
            calls,
            egl_image: ScopedEglImage::new(calls, EGL_NO_IMAGE_KHR),
            size,
            format,
            pixmap: None,
            plane_index,
            values,
            thread: thread::current().id(),
        }
    }

    /// `IsSharedImageFormatSupported`: true if the format has a FourCC.
    pub fn is_shared_image_format_supported(format: &SharedImageFormat) -> bool {
        get_four_cc_format_from_shared_image_format(format) != DRM_FORMAT_INVALID
    }

    /// `Create`: creates the binding of `pixmap` and binds `texture_id` to
    /// `target`. Returns `None` if the binding cannot be made.
    ///
    /// # Panics
    ///
    /// Panics if `texture_id` is 0, or if a value does not fit the EGL integer
    /// type (the C++ `checked_cast`).
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        calls: &'a dyn NativePixmapEglGl,
        pixmap: Arc<P>,
        format: SharedImageFormat,
        plane_index: Option<i32>,
        size: Size,
        color_space: &ColorSpace,
        target: u32,
        texture_id: u32,
        values: EglDmaBufValues,
    ) -> Option<NativePixmapEglBinding<'a, P>> {
        assert!(texture_id > 0, "texture_id must not be 0");
        let mut binding = NativePixmapEglBinding::new(calls, size, format, plane_index, values);
        if !binding.initialize_from_native_pixmap(pixmap, color_space, target, texture_id) {
            return None;
        }
        Some(binding)
    }

    /// The pixmap that the binding holds, if it was initialized.
    pub fn pixmap(&self) -> Option<&Arc<P>> {
        self.pixmap.as_ref()
    }

    /// The EGLImage of the binding, or `EGL_NO_IMAGE_KHR`.
    pub fn egl_image(&self) -> EglImageKhr {
        self.egl_image.get()
    }

    /// `InitializeFromNativePixmap`: makes the EGLImage of the pixmap and
    /// binds it to `texture_id` through `target`.
    fn initialize_from_native_pixmap(
        &mut self,
        pixmap: Arc<P>,
        color_space: &ColorSpace,
        target: u32,
        texture_id: u32,
    ) -> bool {
        assert!(self.pixmap.is_none(), "binding was already initialized");
        let format = match self.plane_index {
            Some(plane) => get_format_for_plane(self.format, plane),
            None => self.format,
        };
        let fourcc = get_four_cc_format_from_shared_image_format(&format);
        if fourcc == DRM_FORMAT_INVALID {
            return false;
        }
        if !pixmap.are_dma_buf_fds_valid() {
            return false;
        }
        let plane_size = match self.plane_index {
            Some(plane) => self.format.get_plane_size(plane, self.size),
            None => self.size,
        };

        // The EGL attributes are a name followed by its value, ended by `none`.
        let v = self.values;
        let mut attrs: Vec<i32> = vec![
            v.width,
            plane_size.width(),
            v.height,
            plane_size.height(),
            v.linux_drm_fourcc_ext,
            fourcc as i32,
        ];
        if format == MultiPlaneFormat::NV12
            || format == MultiPlaneFormat::YV12
            || format == MultiPlaneFormat::P010
        {
            // The hints say which YUV encoding the sampler uses. The BT.709
            // full range frames are not promoted to overlays, so they use
            // BT.709, and the others use BT.601 (see the note in the C++ file for why).
            attrs.push(v.yuv_color_space_hint_ext);
            match color_space.get_matrix_id() {
                MatrixID::Bt2020Ncl => attrs.push(v.itu_rec2020_ext),
                MatrixID::Bt709 if color_space.get_range_id() == RangeID::Full => {
                    attrs.push(v.itu_rec709_ext);
                }
                _ => attrs.push(v.itu_rec601_ext),
            }
            attrs.push(v.sample_range_hint_ext);
            match color_space.get_range_id() {
                RangeID::Full => attrs.push(v.yuv_full_range_ext),
                _ => attrs.push(v.yuv_narrow_range_ext),
            }
        }

        match self.plane_index {
            None => {
                let has_dma_buf_import_modifier = self.calls.has_dma_buf_import_modifiers();
                let planes = pixmap.get_number_of_planes();
                assert!(planes <= 4, "a pixmap has at most 4 planes");
                for plane in 0..planes {
                    attrs.push(plane_attr(&v.plane_fd, plane));
                    attrs.push(pixmap.get_dma_buf_fd(plane));
                    attrs.push(plane_attr(&v.plane_offset, plane));
                    push_egl_int_or_die(pixmap.get_dma_buf_offset(plane), &mut attrs);
                    attrs.push(plane_attr(&v.plane_pitch, plane));
                    attrs.push(pixmap.get_dma_buf_pitch(plane) as i32);
                    let modifier = pixmap.get_format_modifier();
                    if has_dma_buf_import_modifier
                        && modifier
                            != ui_gfx_s2::native_pixmap_handle::NativePixmapHandle::NO_MODIFIER
                    {
                        // EGL takes the raw bits of each 32-bit half of the
                        // modifier, which may have the sign bit set.
                        attrs.push(plane_attr(&v.plane_modifier_lo, plane));
                        attrs.push(modifier as u32 as i32);
                        attrs.push(plane_attr(&v.plane_modifier_hi, plane));
                        attrs.push((modifier >> 32) as u32 as i32);
                    }
                }
                attrs.push(v.none);
            }
            Some(plane) => {
                let pixmap_plane =
                    usize::try_from(plane).unwrap_or_else(|_| panic!("negative plane"));
                attrs.push(v.plane_fd[0]);
                attrs.push(pixmap.get_dma_buf_fd(pixmap_plane));
                attrs.push(v.plane_offset[0]);
                push_egl_int_or_die(pixmap.get_dma_buf_offset(pixmap_plane), &mut attrs);
                attrs.push(v.plane_pitch[0]);
                attrs.push(pixmap.get_dma_buf_pitch(pixmap_plane) as i32);
                attrs.push(v.none);
            }
        }

        self.egl_image =
            make_scoped_egl_image(self.calls, v.no_context, v.linux_dma_buf_ext, 0, &attrs);
        if self.egl_image.get() == EGL_NO_IMAGE_KHR {
            return false;
        }
        self.pixmap = Some(pixmap);

        // The texture binding is restored at the end, as ScopedTextureBinder does.
        let previous = self.calls.bind_texture(target, texture_id);
        self.calls
            .egl_image_target_texture_2d_oes(target, self.egl_image.get());
        self.calls.bind_texture(target, previous);
        true
    }
}

impl<P: NativePixmap + ?Sized> Drop for NativePixmapEglBinding<'_, P> {
    /// `~NativePixmapEGLBinding`: checks the thread. The EGLImage and the
    /// pixmap are released by their own drops.
    fn drop(&mut self) {
        debug_assert_eq!(
            thread::current().id(),
            self.thread,
            "NativePixmapEGLBinding must be destroyed on the thread that made it"
        );
    }
}

/// `GetFormatForPlane`: the single plane format that plane `plane_index` of a
/// multi-plane format has.
///
/// # Panics
///
/// Panics if `format` is not multi-plane, if `plane_index` is not a plane of
/// `format`, or if the plane has more than two channels (the C++ CHECKs).
pub fn get_format_for_plane(format: SharedImageFormat, plane_index: i32) -> SharedImageFormat {
    use components_viz_s1::shared_image_format::{ChannelFormat, SinglePlaneFormat};

    assert!(format.is_multi_plane(), "format must be multi-plane");
    assert!(
        format.is_valid_plane_index(plane_index),
        "invalid plane index"
    );
    let num_channels = format
        .num_channels_in_plane(plane_index)
        .unwrap_or_else(|| panic!("plane {plane_index} has no channels"));
    assert!(num_channels <= 2, "a plane has at most 2 channels");
    match format.channel_format() {
        Some(ChannelFormat::K8) => {
            if num_channels == 2 {
                SinglePlaneFormat::RG_88
            } else {
                SinglePlaneFormat::R_8
            }
        }
        Some(ChannelFormat::K10 | ChannelFormat::K16 | ChannelFormat::K16F) => {
            if num_channels == 2 {
                SinglePlaneFormat::RG_1616
            } else {
                SinglePlaneFormat::R_16
            }
        }
        None => panic!("multi-plane format has no channel format"),
    }
}

/// `PushEGLintOrDie`: appends `value` as an EGL integer.
///
/// # Panics
///
/// Panics if `value` does not fit in an `EGLint` (`base::checked_cast`).
fn push_egl_int_or_die<T: TryInto<i32> + std::fmt::Display + Copy>(value: T, attrs: &mut Vec<i32>) {
    let value = value
        .try_into()
        .unwrap_or_else(|_| panic!("{value} does not fit in an EGLint"));
    attrs.push(value);
}

/// The value of plane `plane` in a table of four plane attributes.
///
/// # Panics
///
/// Panics if `plane` is 4 or more (the C++ array has four entries).
fn plane_attr(table: &[i32; 4], plane: usize) -> i32 {
    *table
        .get(plane)
        .unwrap_or_else(|| panic!("plane {plane} has no EGL attribute"))
}

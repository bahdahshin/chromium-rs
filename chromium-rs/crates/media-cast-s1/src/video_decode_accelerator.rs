// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/video_decode_accelerator.{h,cc}`.
//!
//! The C++ class has pure virtual methods and methods whose default body is
//! `NOTREACHED()`. They are the trait [`VideoDecodeAccelerator`] and the trait
//! [`Client`], whose default methods panic where the C++ default ends the
//! process.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::RemotePoster;
use chromium_base::token::UnguessableToken;
use media_base_s12::bitstream_buffer::BitstreamBuffer;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s3::video_codecs::{get_profile_name, VideoCodecProfile};
use media_base_s4::overlay_info::OverlayInfo;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::decoder_status::DecoderStatus;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::gpu_memory_buffer_handle::GpuMemoryBufferHandle;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

use crate::picture::{Picture, PictureBuffer};

/// `VideoDecodeAccelerator::SupportedProfile`.
#[derive(Clone, Debug, PartialEq)]
pub struct SupportedProfile {
    pub profile: VideoCodecProfile,
    pub max_resolution: Size,
    pub min_resolution: Size,
    pub encrypted_only: bool,
}

impl Default for SupportedProfile {
    /// `SupportedProfile::SupportedProfile()`.
    fn default() -> Self {
        Self {
            profile: VideoCodecProfile::Unknown,
            max_resolution: Size::default(),
            min_resolution: Size::default(),
            encrypted_only: false,
        }
    }
}

/// `VideoDecodeAccelerator::SupportedProfiles`.
pub type SupportedProfiles = Vec<SupportedProfile>;

/// `VideoDecodeAccelerator::Capabilities::Flags`. The flags are combined in
/// [`Capabilities::flags`].
pub mod capability_flags {
    pub const NO_FLAGS: u32 = 0;
    pub const NEEDS_ALL_PICTURE_BUFFERS_TO_DECODE: u32 = 1 << 0;
    pub const SUPPORTS_EXTERNAL_OUTPUT_SURFACE: u32 = 1 << 1;
    pub const SUPPORTS_DEFERRED_INITIALIZATION: u32 = 1 << 2;
    pub const REQUIRES_TEXTURE_COPY: u32 = 1 << 3;
    pub const SUPPORTS_ENCRYPTED_STREAMS: u32 = 1 << 4;
    pub const SUPPORTS_SET_EXTERNAL_OUTPUT_SURFACE: u32 = 1 << 5;
}

/// `VideoDecodeAccelerator::Capabilities`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capabilities {
    pub supported_profiles: SupportedProfiles,
    /// A combination of the values of [`capability_flags`]. `NO_FLAGS` is 0.
    pub flags: u32,
}

impl Capabilities {
    /// `Capabilities::AsHumanReadableString`.
    pub fn as_human_readable_string(&self) -> String {
        let mut s = String::from("[");
        for sp in &self.supported_profiles {
            s.push_str(&format!(
                " {}: {}x{}->{}x{}",
                get_profile_name(sp.profile),
                sp.min_resolution.width(),
                sp.min_resolution.height(),
                sp.max_resolution.width(),
                sp.max_resolution.height()
            ));
        }
        s.push(']');
        s
    }
}

/// `VideoDecodeAccelerator::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    IllegalState = 1,
    InvalidArgument = 2,
    UnreadableInput = 3,
    PlatformFailure = 4,
}

/// `VideoDecodeAccelerator::ERROR_MAX`.
pub const ERROR_MAX: Error = Error::PlatformFailure;

/// `VideoDecodeAccelerator::Config::OutputMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputMode {
    #[default]
    Allocate,
    Import,
}

/// `VideoDecodeAccelerator::Config`.
#[derive(Clone)]
pub struct Config {
    pub profile: VideoCodecProfile,
    pub encryption_scheme: EncryptionScheme,
    /// The CDM, when the stream is encrypted. `None` when it is not set.
    pub cdm_id: Option<UnguessableToken>,
    pub is_deferred_initialization_allowed: bool,
    pub overlay_info: OverlayInfo,
    pub initial_expected_coded_size: Size,
    pub output_mode: OutputMode,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
    pub container_color_space: VideoColorSpace,
    pub target_color_space: ColorSpace,
    pub hdr_metadata: HdrMetadata,
}

impl Default for Config {
    /// `Config::Config()`.
    fn default() -> Self {
        Self {
            profile: VideoCodecProfile::Unknown,
            encryption_scheme: EncryptionScheme::Unencrypted,
            cdm_id: None,
            is_deferred_initialization_allowed: false,
            overlay_info: OverlayInfo::default(),
            initial_expected_coded_size: Size::new(320, 240),
            output_mode: OutputMode::Allocate,
            sps: Vec::new(),
            pps: Vec::new(),
            container_color_space: VideoColorSpace::default(),
            target_color_space: ColorSpace::default(),
            hdr_metadata: HdrMetadata::default(),
        }
    }
}

impl Config {
    /// `Config::Config(VideoCodecProfile)`.
    pub fn new(profile: VideoCodecProfile) -> Self {
        Self {
            profile,
            ..Self::default()
        }
    }

    /// `Config::is_encrypted`.
    pub fn is_encrypted(&self) -> bool {
        self.encryption_scheme != EncryptionScheme::Unencrypted
    }

    /// `Config::AsHumanReadableString`.
    pub fn as_human_readable_string(&self) -> String {
        format!(
            "profile: {} encrypted? {}",
            get_profile_name(self.profile),
            self.is_encrypted()
        )
    }
}

/// `VideoDecodeAccelerator::Client`: receives the results of a decoder.
pub trait Client {
    /// `Client::NotifyInitializationComplete`. By default deferred
    /// initialization is not supported, so this panics.
    fn notify_initialization_complete(&mut self, status: DecoderStatus) {
        let _ = status;
        panic!("By default deferred initialization is not supported.");
    }

    /// `Client::ProvidePictureBuffersWithVisibleRect`.
    fn provide_picture_buffers_with_visible_rect(
        &mut self,
        requested_num_of_buffers: u32,
        format: VideoPixelFormat,
        dimensions: &Size,
        visible_rect: &Rect,
    );

    /// `Client::DismissPictureBuffer`.
    fn dismiss_picture_buffer(&mut self, picture_buffer_id: i32);

    /// `Client::PictureReady`.
    fn picture_ready(&mut self, picture: &Picture);

    /// `Client::NotifyEndOfBitstreamBuffer`.
    fn notify_end_of_bitstream_buffer(&mut self, bitstream_buffer_id: i32);

    /// `Client::NotifyFlushDone`.
    fn notify_flush_done(&mut self);

    /// `Client::NotifyResetDone`.
    fn notify_reset_done(&mut self);

    /// `Client::NotifyError`.
    fn notify_error(&mut self, error: Error);
}

/// `media::VideoDecodeAccelerator`: decodes a bitstream into pictures.
pub trait VideoDecodeAccelerator {
    /// `VideoDecodeAccelerator::Initialize`. The client is not owned: it must
    /// outlive the decoder, and is used only while it is alive.
    fn initialize(&mut self, config: &Config, client: Weak<RefCell<dyn Client>>) -> bool;

    /// `VideoDecodeAccelerator::Decode(BitstreamBuffer)`.
    fn decode(&mut self, bitstream_buffer: BitstreamBuffer);

    /// `VideoDecodeAccelerator::Decode(scoped_refptr<DecoderBuffer>, int32_t)`.
    /// By default a `DecoderBuffer` is not supported, so this panics.
    fn decode_with_decoder_buffer(&mut self, buffer: Rc<DecoderBuffer>, bitstream_id: i32) {
        let _ = (buffer, bitstream_id);
        panic!("By default DecoderBuffer is not supported.");
    }

    /// `VideoDecodeAccelerator::AssignPictureBuffers`.
    fn assign_picture_buffers(&mut self, buffers: &[PictureBuffer]);

    /// `VideoDecodeAccelerator::ImportBufferForPicture`. Buffer import is not
    /// supported by default, so this panics.
    fn import_buffer_for_picture(
        &mut self,
        picture_buffer_id: i32,
        pixel_format: VideoPixelFormat,
        gpu_memory_buffer_handle: GpuMemoryBufferHandle,
    ) {
        let _ = (picture_buffer_id, pixel_format, gpu_memory_buffer_handle);
        panic!("Buffer import not supported.");
    }

    /// `VideoDecodeAccelerator::ReusePictureBuffer`.
    fn reuse_picture_buffer(&mut self, picture_buffer_id: i32);

    /// `VideoDecodeAccelerator::Flush`.
    fn flush(&mut self);

    /// `VideoDecodeAccelerator::Reset`.
    fn reset(&mut self);

    /// `VideoDecodeAccelerator::SetOverlayInfo`. Overlays are not supported by
    /// default, so this panics.
    fn set_overlay_info(&mut self, overlay_info: &OverlayInfo) {
        let _ = overlay_info;
        panic!("Overlays are not supported.");
    }

    /// `VideoDecodeAccelerator::Destroy`. Called once, before the decoder is
    /// dropped; see [`destroy`].
    fn destroy(&mut self);

    /// `VideoDecodeAccelerator::TryToSetupDecodeOnSeparateSequence`. Only an
    /// implementation in the process that the decoder runs in overrides it, so
    /// by default this panics.
    fn try_to_setup_decode_on_separate_sequence(
        &mut self,
        decode_client: Weak<RefCell<dyn Client>>,
        decode_task_runner: RemotePoster,
    ) -> bool {
        let _ = (decode_client, decode_task_runner);
        panic!("This may only be called in the same process as VDA impl.");
    }
}

/// `std::default_delete<media::VideoDecodeAccelerator>::operator()`: calls
/// `Destroy()` on the decoder. The decoder is dropped afterwards.
pub fn destroy(mut vda: Box<dyn VideoDecodeAccelerator>) {
    vda.destroy();
}

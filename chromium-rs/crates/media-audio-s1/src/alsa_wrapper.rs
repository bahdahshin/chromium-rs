// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/alsa/alsa_wrapper.h` and `alsa_wrapper.cc`.
//!
//! `AlsaWrapper` is a trait with one method for each call into libasound that
//! the C++ class makes. Its C++ methods only forward their arguments to the
//! `snd_*` functions, so the trait has no logic of its own. The implementation
//! that calls libasound is supplied by the caller: this crate has no libasound
//! binding, and it uses no unsafe code. Tests use a fake.
//!
//! Pointers are raw, as in C, and are only compared with null or passed back to
//! the implementation. Out parameters are `&mut`. Data that the C++ reads from
//! a `char*` is `&[u8]`.
//!
//! The ALSA headers are not in the source tree, so the ALSA types below are
//! opaque, and the values of the ALSA enums are not assigned here. The
//! implementation maps [`PcmStream`], [`PcmAccess`], [`PcmOpenMode`] and
//! [`PcmFormat`] to the `snd_*` values.

use std::ffi::c_void;

/// Opaque `snd_pcm_t`.
pub enum SndPcm {}

/// Opaque `snd_pcm_hw_params_t`.
pub enum SndPcmHwParams {}

/// Opaque `snd_pcm_sw_params_t`.
pub enum SndPcmSwParams {}

/// Opaque `snd_mixer_t`.
pub enum SndMixer {}

/// Opaque `snd_mixer_elem_t`.
pub enum SndMixerElem {}

/// Opaque `snd_mixer_selem_id_t`.
pub enum SndMixerSelemId {}

/// Opaque `snd_mixer_class_t`.
pub enum SndMixerClass {}

/// Opaque `struct snd_mixer_selem_regopt`.
pub enum SndMixerSelemRegopt {}

/// `struct pollfd` from `poll.h`: a file descriptor and its event masks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PollFd {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}

/// `snd_mixer_elem_callback_t`: called with the element and an event mask.
pub type MixerElemCallback = fn(*mut SndMixerElem, u32) -> i32;

/// `snd_pcm_stream_t`: the direction of a PCM device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmStream {
    Playback,
    Capture,
}

/// `snd_pcm_access_t`. The slice uses only interleaved read and write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmAccess {
    RwInterleaved,
}

/// The `mode` argument of `snd_pcm_open`. The slice uses only non-blocking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmOpenMode {
    NonBlock,
}

/// `snd_pcm_format_t`. The slice passes formats through and names only S16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmFormat {
    S16,
}

/// `snd_pcm_state_t`, opaque. Its values are assigned by the implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcmState(pub i32);

/// `snd_mixer_selem_channel_id_t`, opaque. Its values are assigned by the
/// implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelemChannelId(pub i32);

/// One method per libasound call made by `AlsaWrapper` in C++.
///
/// C++ names are in snake case. Integer results are the return values of the
/// `snd_*` function, and a negative value is an error. Where a C++ method
/// receives a `char*` that may be null, the Rust method takes an `Option`.
/// Where a method forwards a fixed argument, such as the `0` direction that
/// `MixerSelemAskPlaybackDbVol` passes to `snd_mixer_selem_ask_playback_dB_vol`,
/// the implementation passes that value.
///
/// Returned strings are copies or borrows that stay valid while the wrapper
/// lives. An implementation that receives a `NULL` string from libasound returns
/// `None`, or an empty slice where the method has no `Option`.
pub trait AlsaWrapper {
    /// `snd_device_name_hint`. `hints` receives the array of hints.
    fn device_name_hint(
        &self,
        card: i32,
        iface: Option<&[u8]>,
        hints: &mut *mut *mut c_void,
    ) -> i32;
    /// `snd_device_name_get_hint`. Returns a copy of the string up to its NUL,
    /// or `None` for `NULL`.
    fn device_name_get_hint(&self, hint: *const c_void, id: &[u8]) -> Option<Vec<u8>>;
    /// `snd_device_name_free_hint`.
    fn device_name_free_hint(&self, hints: *mut *mut c_void) -> i32;
    /// `snd_card_next`.
    fn card_next(&self, rcard: &mut i32) -> i32;

    /// `snd_pcm_open`.
    fn pcm_open(
        &self,
        handle: &mut *mut SndPcm,
        name: &[u8],
        stream: PcmStream,
        mode: PcmOpenMode,
    ) -> i32;
    /// `snd_pcm_close`.
    fn pcm_close(&self, handle: *mut SndPcm) -> i32;
    /// `snd_pcm_prepare`.
    fn pcm_prepare(&self, handle: *mut SndPcm) -> i32;
    /// `snd_pcm_drain`.
    fn pcm_drain(&self, handle: *mut SndPcm) -> i32;
    /// `snd_pcm_drop`.
    fn pcm_drop(&self, handle: *mut SndPcm) -> i32;
    /// `snd_pcm_delay`.
    fn pcm_delay(&self, handle: *mut SndPcm, delay: &mut i64) -> i32;
    /// `snd_pcm_resume`.
    fn pcm_resume(&self, handle: *mut SndPcm) -> i32;
    /// `snd_pcm_writei`. `buffer` holds `size` frames.
    fn pcm_writei(&self, handle: *mut SndPcm, buffer: *const c_void, size: u64) -> i64;
    /// `snd_pcm_readi`. `buffer` receives `size` frames.
    fn pcm_readi(&self, handle: *mut SndPcm, buffer: *mut c_void, size: u64) -> i64;
    /// `snd_pcm_recover`.
    fn pcm_recover(&self, handle: *mut SndPcm, err: i32, silent: i32) -> i32;
    /// `snd_pcm_set_params`.
    #[allow(clippy::too_many_arguments)]
    fn pcm_set_params(
        &self,
        handle: *mut SndPcm,
        format: PcmFormat,
        access: PcmAccess,
        channels: u32,
        rate: u32,
        soft_resample: i32,
        latency: u32,
    ) -> i32;
    /// `snd_pcm_get_params`.
    fn pcm_get_params(
        &self,
        handle: *mut SndPcm,
        buffer_size: &mut u64,
        period_size: &mut u64,
    ) -> i32;
    /// `snd_pcm_hw_params_malloc`.
    fn pcm_hw_params_malloc(&self, hw_params: &mut *mut SndPcmHwParams) -> i32;
    /// `snd_pcm_hw_params_any`.
    fn pcm_hw_params_any(&self, handle: *mut SndPcm, hw_params: *mut SndPcmHwParams) -> i32;
    /// `snd_pcm_hw_params_can_resume`.
    fn pcm_hw_params_can_resume(&self, hw_params: *mut SndPcmHwParams) -> i32;
    /// `snd_pcm_hw_params_set_rate_resample`.
    fn pcm_hw_params_set_rate_resample(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        value: u32,
    ) -> i32;
    /// `snd_pcm_hw_params_set_rate_near`. `rate` is read and written. The
    /// direction is optional, as in C.
    fn pcm_hw_params_set_rate_near(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        rate: &mut u32,
        direction: Option<&mut i32>,
    ) -> i32;
    /// `snd_pcm_hw_params_test_format`.
    fn pcm_hw_params_test_format(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        format: PcmFormat,
    ) -> i32;
    /// `snd_pcm_format_size`.
    fn pcm_format_size(&self, format: PcmFormat, samples: usize) -> i32;
    /// `snd_pcm_hw_params_get_channels_min`.
    fn pcm_hw_params_get_channels_min(
        &self,
        hw_params: *const SndPcmHwParams,
        min_channels: &mut u32,
    ) -> i32;
    /// `snd_pcm_hw_params_get_channels_min`. The C++ method
    /// `AlsaWrapper::PcmHwParamsGetChannelsMax` makes this call, and the
    /// implementation makes it too.
    fn pcm_hw_params_get_channels_max(
        &self,
        hw_params: *const SndPcmHwParams,
        max_channels: &mut u32,
    ) -> i32;
    /// `snd_pcm_hw_params_set_format`.
    fn pcm_hw_params_set_format(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        format: PcmFormat,
    ) -> i32;
    /// `snd_pcm_hw_params_set_access`.
    fn pcm_hw_params_set_access(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        access: PcmAccess,
    ) -> i32;
    /// `snd_pcm_hw_params_set_channels`.
    fn pcm_hw_params_set_channels(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        channels: u32,
    ) -> i32;
    /// `snd_pcm_hw_params_set_buffer_size_near`.
    fn pcm_hw_params_set_buffer_size_near(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        buffer_size: &mut u64,
    ) -> i32;
    /// `snd_pcm_hw_params_set_period_size_near`.
    fn pcm_hw_params_set_period_size_near(
        &self,
        handle: *mut SndPcm,
        hw_params: *mut SndPcmHwParams,
        period_size: &mut u64,
        direction: &mut i32,
    ) -> i32;
    /// `snd_pcm_hw_params`.
    fn pcm_hw_params(&self, handle: *mut SndPcm, hw_params: *mut SndPcmHwParams) -> i32;
    /// `snd_pcm_hw_params_free`.
    fn pcm_hw_params_free(&self, hw_params: *mut SndPcmHwParams);
    /// `snd_pcm_sw_params_malloc`.
    fn pcm_sw_params_malloc(&self, sw_params: &mut *mut SndPcmSwParams) -> i32;
    /// `snd_pcm_sw_params_current`.
    fn pcm_sw_params_current(&self, handle: *mut SndPcm, sw_params: *mut SndPcmSwParams) -> i32;
    /// `snd_pcm_sw_params_set_start_threshold`.
    fn pcm_sw_params_set_start_threshold(
        &self,
        handle: *mut SndPcm,
        sw_params: *mut SndPcmSwParams,
        start_threshold: u64,
    ) -> i32;
    /// `snd_pcm_sw_params_set_avail_min`.
    fn pcm_sw_params_set_avail_min(
        &self,
        handle: *mut SndPcm,
        sw_params: *mut SndPcmSwParams,
        period_size: u64,
    ) -> i32;
    /// `snd_pcm_sw_params`.
    fn pcm_sw_params(&self, handle: *mut SndPcm, sw_params: *mut SndPcmSwParams) -> i32;
    /// `snd_pcm_sw_params_free`.
    fn pcm_sw_params_free(&self, sw_params: *mut SndPcmSwParams);
    /// `snd_pcm_name`.
    fn pcm_name(&self, handle: *mut SndPcm) -> &[u8];
    /// `snd_pcm_avail_update`.
    fn pcm_avail_update(&self, handle: *mut SndPcm) -> i64;
    /// `snd_pcm_state`.
    fn pcm_state(&self, handle: *mut SndPcm) -> PcmState;
    /// `snd_pcm_start`.
    fn pcm_start(&self, handle: *mut SndPcm) -> i32;

    /// `snd_mixer_open`.
    fn mixer_open(&self, mixer: &mut *mut SndMixer, mode: i32) -> i32;
    /// `snd_mixer_attach`.
    fn mixer_attach(&self, mixer: *mut SndMixer, name: &[u8]) -> i32;
    /// `snd_mixer_selem_register`. `classp` is optional, as in C.
    fn mixer_element_register(
        &self,
        mixer: *mut SndMixer,
        options: *mut SndMixerSelemRegopt,
        classp: Option<&mut *mut SndMixerClass>,
    ) -> i32;
    /// `snd_mixer_free`.
    fn mixer_free(&self, mixer: *mut SndMixer);
    /// `snd_mixer_detach`.
    fn mixer_detach(&self, mixer: *mut SndMixer, name: &[u8]) -> i32;
    /// `snd_mixer_close`.
    fn mixer_close(&self, mixer: *mut SndMixer) -> i32;
    /// `snd_mixer_load`.
    fn mixer_load(&self, mixer: *mut SndMixer) -> i32;
    /// `snd_mixer_first_elem`.
    fn mixer_first_elem(&self, mixer: *mut SndMixer) -> *mut SndMixerElem;
    /// `snd_mixer_elem_next`.
    fn mixer_next_elem(&self, elem: *mut SndMixerElem) -> *mut SndMixerElem;
    /// `snd_mixer_selem_is_active`.
    fn mixer_selem_is_active(&self, elem: *mut SndMixerElem) -> i32;
    /// `snd_mixer_selem_get_name`. `None` for `NULL`.
    fn mixer_selem_name(&self, elem: *mut SndMixerElem) -> Option<&[u8]>;
    /// `snd_mixer_selem_set_capture_volume_all`.
    fn mixer_selem_set_capture_volume_all(&self, elem: *mut SndMixerElem, value: i64) -> i32;
    /// `snd_mixer_selem_get_capture_volume`.
    fn mixer_selem_get_capture_volume(
        &self,
        elem: *mut SndMixerElem,
        channel: SelemChannelId,
        value: &mut i64,
    ) -> i32;
    /// `snd_mixer_selem_has_capture_volume`.
    fn mixer_selem_has_capture_volume(&self, elem: *mut SndMixerElem) -> i32;
    /// `snd_mixer_selem_get_capture_volume_range`.
    fn mixer_selem_get_capture_volume_range(
        &self,
        elem: *mut SndMixerElem,
        min: &mut i64,
        max: &mut i64,
    ) -> i32;
    /// `snd_mixer_elem_get_callback_private`.
    fn mixer_elem_get_callback_private(&self, obj: *const SndMixerElem) -> *mut c_void;
    /// `snd_mixer_elem_set_callback`.
    fn mixer_elem_set_callback(&self, obj: *mut SndMixerElem, val: MixerElemCallback);
    /// `snd_mixer_elem_set_callback_private`.
    fn mixer_elem_set_callback_private(&self, obj: *mut SndMixerElem, val: *mut c_void);
    /// `snd_mixer_find_selem`.
    fn mixer_find_selem(
        &self,
        mixer: *mut SndMixer,
        id: *const SndMixerSelemId,
    ) -> *mut SndMixerElem;
    /// `snd_mixer_handle_events`.
    fn mixer_handle_events(&self, mixer: *mut SndMixer) -> i32;
    /// `snd_mixer_poll_descriptors`. The slice's length is the C `space`.
    fn mixer_poll_descriptors(&self, mixer: *mut SndMixer, pfds: &mut [PollFd]) -> i32;
    /// `snd_mixer_poll_descriptors_count`.
    fn mixer_poll_descriptors_count(&self, mixer: *mut SndMixer) -> i32;
    /// `snd_mixer_selem_get_playback_switch`.
    fn mixer_selem_get_playback_switch(
        &self,
        elem: *mut SndMixerElem,
        channel: SelemChannelId,
        value: &mut i32,
    ) -> i32;
    /// `snd_mixer_selem_get_playback_volume`.
    fn mixer_selem_get_playback_volume(
        &self,
        elem: *mut SndMixerElem,
        channel: SelemChannelId,
        value: &mut i64,
    ) -> i32;
    /// `snd_mixer_selem_get_playback_volume_range`.
    fn mixer_selem_get_playback_volume_range(
        &self,
        elem: *mut SndMixerElem,
        min: &mut i64,
        max: &mut i64,
    ) -> i32;
    /// `snd_mixer_selem_ask_playback_vol_dB`.
    fn mixer_selem_ask_playback_vol_db(
        &self,
        elem: *mut SndMixerElem,
        value: i64,
        db_value: &mut i64,
    ) -> i32;
    /// `snd_mixer_selem_ask_playback_dB_vol`. The implementation passes the
    /// direction `0`.
    fn mixer_selem_ask_playback_db_vol(
        &self,
        elem: *mut SndMixerElem,
        db_value: i64,
        value: &mut i64,
    ) -> i32;
    /// `snd_mixer_selem_has_playback_switch`.
    fn mixer_selem_has_playback_switch(&self, elem: *mut SndMixerElem) -> i32;
    /// `snd_mixer_selem_has_playback_volume`.
    fn mixer_selem_has_playback_volume(&self, elem: *mut SndMixerElem) -> i32;
    /// `snd_mixer_selem_id_set_index`.
    fn mixer_selem_id_set_index(&self, obj: *mut SndMixerSelemId, val: u32);
    /// `snd_mixer_selem_id_set_name`.
    fn mixer_selem_id_set_name(&self, obj: *mut SndMixerSelemId, val: &[u8]);
    /// `snd_mixer_selem_set_playback_switch`.
    fn mixer_selem_set_playback_switch(
        &self,
        elem: *mut SndMixerElem,
        channel: SelemChannelId,
        value: i32,
    ) -> i32;
    /// `snd_mixer_selem_set_playback_switch_all`.
    fn mixer_selem_set_playback_switch_all(&self, elem: *mut SndMixerElem, value: i32) -> i32;
    /// `snd_mixer_selem_set_playback_volume_all`.
    fn mixer_selem_set_playback_volume_all(&self, elem: *mut SndMixerElem, value: i64) -> i32;
    /// `snd_mixer_selem_id_malloc`.
    fn mixer_selem_id_malloc(&self, ptr: &mut *mut SndMixerSelemId) -> i32;
    /// `snd_mixer_selem_id_free`.
    fn mixer_selem_id_free(&self, obj: *mut SndMixerSelemId);

    /// `snd_strerror`.
    fn str_error(&self, errnum: i32) -> &[u8];
}

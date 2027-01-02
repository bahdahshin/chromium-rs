// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fake for [`AlsaWrapper`]. Every call is recorded by name, in order, and
//! returns the next scripted value of that method, or 0 (or null, or empty).
//! `pcm_open` and `pcm_hw_params_malloc` hand out fixed non-null pointers, which
//! the tests compare by address. Nothing here is dereferenced.
//!
//! This file is generated from `alsa_wrapper.rs` by a script in the scratch
//! folder, so it has one method for each method of the trait.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::ptr;

use crate::alsa_wrapper::*;

/// The pointer that `pcm_open` stores in the handle.
pub const PCM_PTR: usize = 0x1000;
/// The pointer that `pcm_hw_params_malloc` stores in the hw params.
pub const HW_PARAMS_PTR: usize = 0x2000;
/// The pointer that `mixer_open` stores in the mixer.
pub const MIXER_PTR: usize = 0x4000;

/// A recording fake of [`AlsaWrapper`].
#[derive(Default)]
pub struct FakeAlsa {
    calls: RefCell<Vec<&'static str>>,
    scripted: RefCell<BTreeMap<&'static str, VecDeque<i32>>>,
    hw_params_frees: RefCell<Vec<usize>>,
    elems: RefCell<Vec<(usize, &'static [u8], bool)>>,
}

impl FakeAlsa {
    /// Returns the next value scripted for `name`, or 0, and records the call.
    fn call(&self, name: &'static str) -> i32 {
        self.calls.borrow_mut().push(name);
        self.scripted
            .borrow_mut()
            .get_mut(name)
            .and_then(VecDeque::pop_front)
            .unwrap_or(0)
    }

    /// Queues `values` as the results of the next calls of `name`.
    pub fn script(&self, name: &'static str, values: &[i32]) {
        self.scripted
            .borrow_mut()
            .entry(name)
            .or_default()
            .extend(values.iter().copied());
    }

    /// Sets the mixer elements, in order, as (address, name, is_active). The
    /// addresses are those of the elements that `mixer_first_elem` returns.
    pub fn set_mixer_elems(&self, elems: &[(usize, &'static [u8], bool)]) {
        *self.elems.borrow_mut() = elems.to_vec();
    }

    /// The names of the calls so far, in order.
    pub fn calls(&self) -> Vec<&'static str> {
        self.calls.borrow().clone()
    }

    /// The addresses passed to `pcm_hw_params_free`, in order.
    pub fn hw_params_frees(&self) -> Vec<usize> {
        self.hw_params_frees.borrow().clone()
    }
}

impl AlsaWrapper for FakeAlsa {
    fn device_name_hint(
        &self,
        _card: i32,
        _iface: Option<&[u8]>,
        _hints: &mut *mut *mut c_void,
    ) -> i32 {
        self.call("device_name_hint")
    }
    fn device_name_get_hint(&self, _hint: *const c_void, _id: &[u8]) -> Option<Vec<u8>> {
        self.call("device_name_get_hint");
        None
    }
    fn device_name_free_hint(&self, _hints: *mut *mut c_void) -> i32 {
        self.call("device_name_free_hint")
    }
    fn card_next(&self, _rcard: &mut i32) -> i32 {
        self.call("card_next")
    }
    fn pcm_open(
        &self,
        handle: &mut *mut SndPcm,
        _name: &[u8],
        _stream: PcmStream,
        _mode: PcmOpenMode,
    ) -> i32 {
        *handle = PCM_PTR as *mut SndPcm;
        self.call("pcm_open")
    }
    fn pcm_close(&self, _handle: *mut SndPcm) -> i32 {
        self.call("pcm_close")
    }
    fn pcm_prepare(&self, _handle: *mut SndPcm) -> i32 {
        self.call("pcm_prepare")
    }
    fn pcm_drain(&self, _handle: *mut SndPcm) -> i32 {
        self.call("pcm_drain")
    }
    fn pcm_drop(&self, _handle: *mut SndPcm) -> i32 {
        self.call("pcm_drop")
    }
    fn pcm_delay(&self, _handle: *mut SndPcm, _delay: &mut i64) -> i32 {
        self.call("pcm_delay")
    }
    fn pcm_resume(&self, _handle: *mut SndPcm) -> i32 {
        self.call("pcm_resume")
    }
    fn pcm_writei(&self, _handle: *mut SndPcm, _buffer: *const c_void, _size: u64) -> i64 {
        i64::from(self.call("pcm_writei"))
    }
    fn pcm_readi(&self, _handle: *mut SndPcm, _buffer: *mut c_void, _size: u64) -> i64 {
        i64::from(self.call("pcm_readi"))
    }
    fn pcm_recover(&self, _handle: *mut SndPcm, _err: i32, _silent: i32) -> i32 {
        self.call("pcm_recover")
    }
    fn pcm_set_params(
        &self,
        _handle: *mut SndPcm,
        _format: PcmFormat,
        _access: PcmAccess,
        _channels: u32,
        _rate: u32,
        _soft_resample: i32,
        _latency: u32,
    ) -> i32 {
        self.call("pcm_set_params")
    }
    fn pcm_get_params(
        &self,
        _handle: *mut SndPcm,
        _buffer_size: &mut u64,
        _period_size: &mut u64,
    ) -> i32 {
        self.call("pcm_get_params")
    }
    fn pcm_hw_params_malloc(&self, hw_params: &mut *mut SndPcmHwParams) -> i32 {
        *hw_params = HW_PARAMS_PTR as *mut SndPcmHwParams;
        self.call("pcm_hw_params_malloc")
    }
    fn pcm_hw_params_any(&self, _handle: *mut SndPcm, _hw_params: *mut SndPcmHwParams) -> i32 {
        self.call("pcm_hw_params_any")
    }
    fn pcm_hw_params_can_resume(&self, _hw_params: *mut SndPcmHwParams) -> i32 {
        self.call("pcm_hw_params_can_resume")
    }
    fn pcm_hw_params_set_rate_resample(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _value: u32,
    ) -> i32 {
        self.call("pcm_hw_params_set_rate_resample")
    }
    fn pcm_hw_params_set_rate_near(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _rate: &mut u32,
        _direction: Option<&mut i32>,
    ) -> i32 {
        self.call("pcm_hw_params_set_rate_near")
    }
    fn pcm_hw_params_test_format(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _format: PcmFormat,
    ) -> i32 {
        self.call("pcm_hw_params_test_format")
    }
    fn pcm_format_size(&self, _format: PcmFormat, _samples: usize) -> i32 {
        self.call("pcm_format_size")
    }
    fn pcm_hw_params_get_channels_min(
        &self,
        _hw_params: *const SndPcmHwParams,
        _min_channels: &mut u32,
    ) -> i32 {
        self.call("pcm_hw_params_get_channels_min")
    }
    fn pcm_hw_params_get_channels_max(
        &self,
        _hw_params: *const SndPcmHwParams,
        _max_channels: &mut u32,
    ) -> i32 {
        self.call("pcm_hw_params_get_channels_max")
    }
    fn pcm_hw_params_set_format(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _format: PcmFormat,
    ) -> i32 {
        self.call("pcm_hw_params_set_format")
    }
    fn pcm_hw_params_set_access(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _access: PcmAccess,
    ) -> i32 {
        self.call("pcm_hw_params_set_access")
    }
    fn pcm_hw_params_set_channels(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _channels: u32,
    ) -> i32 {
        self.call("pcm_hw_params_set_channels")
    }
    fn pcm_hw_params_set_buffer_size_near(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _buffer_size: &mut u64,
    ) -> i32 {
        self.call("pcm_hw_params_set_buffer_size_near")
    }
    fn pcm_hw_params_set_period_size_near(
        &self,
        _handle: *mut SndPcm,
        _hw_params: *mut SndPcmHwParams,
        _period_size: &mut u64,
        _direction: &mut i32,
    ) -> i32 {
        self.call("pcm_hw_params_set_period_size_near")
    }
    fn pcm_hw_params(&self, _handle: *mut SndPcm, _hw_params: *mut SndPcmHwParams) -> i32 {
        self.call("pcm_hw_params")
    }
    fn pcm_hw_params_free(&self, hw_params: *mut SndPcmHwParams) {
        self.hw_params_frees.borrow_mut().push(hw_params as usize);
        self.call("pcm_hw_params_free");
    }
    fn pcm_sw_params_malloc(&self, _sw_params: &mut *mut SndPcmSwParams) -> i32 {
        self.call("pcm_sw_params_malloc")
    }
    fn pcm_sw_params_current(&self, _handle: *mut SndPcm, _sw_params: *mut SndPcmSwParams) -> i32 {
        self.call("pcm_sw_params_current")
    }
    fn pcm_sw_params_set_start_threshold(
        &self,
        _handle: *mut SndPcm,
        _sw_params: *mut SndPcmSwParams,
        _start_threshold: u64,
    ) -> i32 {
        self.call("pcm_sw_params_set_start_threshold")
    }
    fn pcm_sw_params_set_avail_min(
        &self,
        _handle: *mut SndPcm,
        _sw_params: *mut SndPcmSwParams,
        _period_size: u64,
    ) -> i32 {
        self.call("pcm_sw_params_set_avail_min")
    }
    fn pcm_sw_params(&self, _handle: *mut SndPcm, _sw_params: *mut SndPcmSwParams) -> i32 {
        self.call("pcm_sw_params")
    }
    fn pcm_sw_params_free(&self, _sw_params: *mut SndPcmSwParams) {
        self.call("pcm_sw_params_free");
    }
    fn pcm_name(&self, _handle: *mut SndPcm) -> &[u8] {
        self.call("pcm_name");
        b"default"
    }
    fn pcm_avail_update(&self, _handle: *mut SndPcm) -> i64 {
        i64::from(self.call("pcm_avail_update"))
    }
    fn pcm_state(&self, _handle: *mut SndPcm) -> PcmState {
        PcmState(self.call("pcm_state"))
    }
    fn pcm_start(&self, _handle: *mut SndPcm) -> i32 {
        self.call("pcm_start")
    }
    fn mixer_open(&self, mixer: &mut *mut SndMixer, _mode: i32) -> i32 {
        *mixer = MIXER_PTR as *mut SndMixer;
        self.call("mixer_open")
    }
    fn mixer_attach(&self, _mixer: *mut SndMixer, _name: &[u8]) -> i32 {
        self.call("mixer_attach")
    }
    fn mixer_element_register(
        &self,
        _mixer: *mut SndMixer,
        _options: *mut SndMixerSelemRegopt,
        _classp: Option<&mut *mut SndMixerClass>,
    ) -> i32 {
        self.call("mixer_element_register")
    }
    fn mixer_free(&self, _mixer: *mut SndMixer) {
        self.call("mixer_free");
    }
    fn mixer_detach(&self, _mixer: *mut SndMixer, _name: &[u8]) -> i32 {
        self.call("mixer_detach")
    }
    fn mixer_close(&self, _mixer: *mut SndMixer) -> i32 {
        self.call("mixer_close")
    }
    fn mixer_load(&self, _mixer: *mut SndMixer) -> i32 {
        self.call("mixer_load")
    }
    fn mixer_first_elem(&self, _mixer: *mut SndMixer) -> *mut SndMixerElem {
        self.call("mixer_first_elem");
        self.elems
            .borrow()
            .first()
            .map_or(ptr::null_mut(), |e| e.0 as *mut SndMixerElem)
    }
    fn mixer_next_elem(&self, elem: *mut SndMixerElem) -> *mut SndMixerElem {
        self.call("mixer_next_elem");
        let elems = self.elems.borrow();
        let index = elems.iter().position(|e| e.0 == elem as usize);
        index
            .and_then(|i| elems.get(i + 1))
            .map_or(ptr::null_mut(), |e| e.0 as *mut SndMixerElem)
    }
    fn mixer_selem_is_active(&self, elem: *mut SndMixerElem) -> i32 {
        self.call("mixer_selem_is_active");
        self.elems
            .borrow()
            .iter()
            .find(|e| e.0 == elem as usize)
            .map_or(0, |e| i32::from(e.2))
    }
    fn mixer_selem_name(&self, elem: *mut SndMixerElem) -> Option<&[u8]> {
        self.call("mixer_selem_name");
        self.elems
            .borrow()
            .iter()
            .find(|e| e.0 == elem as usize)
            .map(|e| e.1)
    }
    fn mixer_selem_set_capture_volume_all(&self, _elem: *mut SndMixerElem, _value: i64) -> i32 {
        self.call("mixer_selem_set_capture_volume_all")
    }
    fn mixer_selem_get_capture_volume(
        &self,
        _elem: *mut SndMixerElem,
        _channel: SelemChannelId,
        _value: &mut i64,
    ) -> i32 {
        self.call("mixer_selem_get_capture_volume")
    }
    fn mixer_selem_has_capture_volume(&self, _elem: *mut SndMixerElem) -> i32 {
        self.call("mixer_selem_has_capture_volume")
    }
    fn mixer_selem_get_capture_volume_range(
        &self,
        _elem: *mut SndMixerElem,
        _min: &mut i64,
        _max: &mut i64,
    ) -> i32 {
        self.call("mixer_selem_get_capture_volume_range")
    }
    fn mixer_elem_get_callback_private(&self, _obj: *const SndMixerElem) -> *mut c_void {
        self.call("mixer_elem_get_callback_private");
        ptr::null_mut()
    }
    fn mixer_elem_set_callback(&self, _obj: *mut SndMixerElem, _val: MixerElemCallback) {
        self.call("mixer_elem_set_callback");
    }
    fn mixer_elem_set_callback_private(&self, _obj: *mut SndMixerElem, _val: *mut c_void) {
        self.call("mixer_elem_set_callback_private");
    }
    fn mixer_find_selem(
        &self,
        _mixer: *mut SndMixer,
        _id: *const SndMixerSelemId,
    ) -> *mut SndMixerElem {
        self.call("mixer_find_selem");
        ptr::null_mut()
    }
    fn mixer_handle_events(&self, _mixer: *mut SndMixer) -> i32 {
        self.call("mixer_handle_events")
    }
    fn mixer_poll_descriptors(&self, _mixer: *mut SndMixer, _pfds: &mut [PollFd]) -> i32 {
        self.call("mixer_poll_descriptors")
    }
    fn mixer_poll_descriptors_count(&self, _mixer: *mut SndMixer) -> i32 {
        self.call("mixer_poll_descriptors_count")
    }
    fn mixer_selem_get_playback_switch(
        &self,
        _elem: *mut SndMixerElem,
        _channel: SelemChannelId,
        _value: &mut i32,
    ) -> i32 {
        self.call("mixer_selem_get_playback_switch")
    }
    fn mixer_selem_get_playback_volume(
        &self,
        _elem: *mut SndMixerElem,
        _channel: SelemChannelId,
        _value: &mut i64,
    ) -> i32 {
        self.call("mixer_selem_get_playback_volume")
    }
    fn mixer_selem_get_playback_volume_range(
        &self,
        _elem: *mut SndMixerElem,
        _min: &mut i64,
        _max: &mut i64,
    ) -> i32 {
        self.call("mixer_selem_get_playback_volume_range")
    }
    fn mixer_selem_ask_playback_vol_db(
        &self,
        _elem: *mut SndMixerElem,
        _value: i64,
        _db_value: &mut i64,
    ) -> i32 {
        self.call("mixer_selem_ask_playback_vol_db")
    }
    fn mixer_selem_ask_playback_db_vol(
        &self,
        _elem: *mut SndMixerElem,
        _db_value: i64,
        _value: &mut i64,
    ) -> i32 {
        self.call("mixer_selem_ask_playback_db_vol")
    }
    fn mixer_selem_has_playback_switch(&self, _elem: *mut SndMixerElem) -> i32 {
        self.call("mixer_selem_has_playback_switch")
    }
    fn mixer_selem_has_playback_volume(&self, _elem: *mut SndMixerElem) -> i32 {
        self.call("mixer_selem_has_playback_volume")
    }
    fn mixer_selem_id_set_index(&self, _obj: *mut SndMixerSelemId, _val: u32) {
        self.call("mixer_selem_id_set_index");
    }
    fn mixer_selem_id_set_name(&self, _obj: *mut SndMixerSelemId, _val: &[u8]) {
        self.call("mixer_selem_id_set_name");
    }
    fn mixer_selem_set_playback_switch(
        &self,
        _elem: *mut SndMixerElem,
        _channel: SelemChannelId,
        _value: i32,
    ) -> i32 {
        self.call("mixer_selem_set_playback_switch")
    }
    fn mixer_selem_set_playback_switch_all(&self, _elem: *mut SndMixerElem, _value: i32) -> i32 {
        self.call("mixer_selem_set_playback_switch_all")
    }
    fn mixer_selem_set_playback_volume_all(&self, _elem: *mut SndMixerElem, _value: i64) -> i32 {
        self.call("mixer_selem_set_playback_volume_all")
    }
    fn mixer_selem_id_malloc(&self, _ptr: &mut *mut SndMixerSelemId) -> i32 {
        self.call("mixer_selem_id_malloc")
    }
    fn mixer_selem_id_free(&self, _obj: *mut SndMixerSelemId) {
        self.call("mixer_selem_id_free");
    }
    fn str_error(&self, _errnum: i32) -> &[u8] {
        self.call("str_error");
        b"error"
    }
}

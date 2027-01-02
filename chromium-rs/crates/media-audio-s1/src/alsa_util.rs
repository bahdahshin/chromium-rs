// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/audio/alsa/alsa_util.h` and `alsa_util.cc`.
//!
//! The functions take the wrapper as a parameter, like the C++ functions take
//! `media::AlsaWrapper*`. Device names are bytes, as they are in C.
//!
//! Logging is left out of the port. Where the C++ writes `LOG(...) <<
//! wrapper->StrError(error)`, the port still calls `str_error`, because the C++
//! makes that call every time, and a test can count it.

use std::ptr;

use crate::alsa_wrapper::{
    AlsaWrapper, PcmAccess, PcmFormat, PcmOpenMode, PcmStream, SndMixer, SndMixerElem, SndPcm,
    SndPcmHwParams, SndPcmSwParams,
};

/// `base::Time::kMicrosecondsPerSecond`.
const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

/// `EINVAL` on Linux, which is 22. The errno headers are not in the source tree,
/// so the value was not compared with a header.
const EINVAL: i32 = 22;

/// Stands in for `LOG(...) << wrapper->StrError(error)`. The text is not
/// written. The call is kept.
fn log_error<W: AlsaWrapper + ?Sized>(wrapper: &W, error: i32) {
    let _ = wrapper.str_error(error);
}

/// Returns `count` bytes of `s` from `pos`, as `std::string::substr` does, with
/// the count clamped to the end of the string.
fn substr(s: &[u8], pos: usize, count: usize) -> &[u8] {
    let end = pos.saturating_add(count).min(s.len());
    s.get(pos..end).unwrap_or(&[])
}

/// Frees the hardware parameters when it goes out of scope, as the C++
/// `unique_ptr` with a deleter does.
struct HwParamsGuard<'a, W: AlsaWrapper + ?Sized> {
    wrapper: &'a W,
    params: *mut SndPcmHwParams,
}

impl<W: AlsaWrapper + ?Sized> Drop for HwParamsGuard<'_, W> {
    fn drop(&mut self) {
        self.wrapper.pcm_hw_params_free(self.params);
    }
}

/// Frees the software parameters when it goes out of scope.
struct SwParamsGuard<'a, W: AlsaWrapper + ?Sized> {
    wrapper: &'a W,
    params: *mut SndPcmSwParams,
}

impl<W: AlsaWrapper + ?Sized> Drop for SwParamsGuard<'_, W> {
    fn drop(&mut self) {
        self.wrapper.pcm_sw_params_free(self.params);
    }
}

/// Sets hardware parameters of a PCM. It does the same as the corresponding part
/// of `snd_pcm_set_params()`, except that it sets the buffer size and the period
/// size to the closest available values, instead of forcing the buffer size to
/// four times the period size.
#[allow(clippy::too_many_arguments)]
fn configure_hw_params<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    handle: *mut SndPcm,
    format: PcmFormat,
    access: PcmAccess,
    channels: u32,
    sample_rate: u32,
    soft_resample: i32,
    mut frames_per_buffer: u64,
    mut frames_per_period: u64,
) -> i32 {
    let mut hw_params: *mut SndPcmHwParams = ptr::null_mut();
    let mut error = wrapper.pcm_hw_params_malloc(&mut hw_params);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }
    let guard = HwParamsGuard {
        wrapper,
        params: hw_params,
    };

    error = wrapper.pcm_hw_params_any(handle, guard.params);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    error = wrapper.pcm_hw_params_set_rate_resample(handle, guard.params, soft_resample as u32);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    error = wrapper.pcm_hw_params_set_access(handle, guard.params, access);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    error = wrapper.pcm_hw_params_set_format(handle, guard.params, format);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    error = wrapper.pcm_hw_params_set_channels(handle, guard.params, channels);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    let mut rate = sample_rate;
    error = wrapper.pcm_hw_params_set_rate_near(handle, guard.params, &mut rate, None);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }
    if rate != sample_rate {
        return -EINVAL;
    }

    error =
        wrapper.pcm_hw_params_set_buffer_size_near(handle, guard.params, &mut frames_per_buffer);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    let mut direction = 0;
    error = wrapper.pcm_hw_params_set_period_size_near(
        handle,
        guard.params,
        &mut frames_per_period,
        &mut direction,
    );
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    if frames_per_period > frames_per_buffer / 2 {
        return -EINVAL;
    }

    error = wrapper.pcm_hw_params(handle, guard.params);
    if error < 0 {
        log_error(wrapper, error);
    }
    error
}

/// Sets software parameters of a PCM. It does the same as the corresponding part
/// of `snd_pcm_set_params()`.
fn configure_sw_params<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    handle: *mut SndPcm,
    frames_per_buffer: u64,
    frames_per_period: u64,
) -> i32 {
    let mut sw_params: *mut SndPcmSwParams = ptr::null_mut();
    let mut error = wrapper.pcm_sw_params_malloc(&mut sw_params);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }
    let guard = SwParamsGuard {
        wrapper,
        params: sw_params,
    };

    error = wrapper.pcm_sw_params_current(handle, guard.params);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    // For playback, start the transfer when the buffer is almost full. The
    // number of periods is computed only for a non-zero period size; a zero
    // period returns -EINVAL before any further call.
    let Some(periods) = frames_per_buffer.checked_div(frames_per_period) else {
        return -EINVAL;
    };
    // C++ stores the product in an `int`, so it is truncated to 32 bits and a
    // negative value becomes a large unsigned one when it is passed on.
    let start_threshold = (periods * frames_per_period) as i32;
    error = wrapper.pcm_sw_params_set_start_threshold(
        handle,
        guard.params,
        i64::from(start_threshold) as u64,
    );
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    // For capture, wake the capture thread as soon as possible (one period).
    error = wrapper.pcm_sw_params_set_avail_min(handle, guard.params, frames_per_period);
    if error < 0 {
        log_error(wrapper, error);
        return error;
    }

    error = wrapper.pcm_sw_params(handle, guard.params);
    if error < 0 {
        log_error(wrapper, error);
    }
    error
}

fn set_params<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    handle: *mut SndPcm,
    format: PcmFormat,
    channels: u32,
    rate: u32,
    frames_per_buffer: u32,
    frames_per_period: u32,
) -> i32 {
    let mut error = configure_hw_params(
        wrapper,
        handle,
        format,
        PcmAccess::RwInterleaved,
        channels,
        rate,
        1, // Enable resampling.
        u64::from(frames_per_buffer),
        u64::from(frames_per_period),
    );
    if error == 0 {
        error = configure_sw_params(
            wrapper,
            handle,
            u64::from(frames_per_buffer),
            u64::from(frames_per_period),
        );
    }
    error
}

/// Opens a PCM device. `period_us` is 0 for playback. Returns null on failure.
#[allow(clippy::too_many_arguments)]
fn open_device<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    device_name: &[u8],
    stream: PcmStream,
    channels: i32,
    sample_rate: i32,
    pcm_format: PcmFormat,
    buffer_us: i32,
    period_us: i32,
) -> *mut SndPcm {
    let mut handle: *mut SndPcm = ptr::null_mut();
    let mut error = wrapper.pcm_open(&mut handle, device_name, stream, PcmOpenMode::NonBlock);
    if error < 0 {
        log_error(wrapper, error);
        return ptr::null_mut();
    }

    error = wrapper.pcm_set_params(
        handle,
        pcm_format,
        PcmAccess::RwInterleaved,
        channels as u32,
        sample_rate as u32,
        1,
        buffer_us as u32,
    );
    if error < 0 {
        log_error(wrapper, error);
        // The default setting failed. Try again with the custom one if
        // `period_us` is set, which is the case for capture but not playback.
        if period_us > 0 {
            let frames_per_buffer =
                ((i64::from(buffer_us) * i64::from(sample_rate)) / MICROSECONDS_PER_SECOND) as u32;
            let frames_per_period =
                ((i64::from(period_us) * i64::from(sample_rate)) / MICROSECONDS_PER_SECOND) as u32;
            error = set_params(
                wrapper,
                handle,
                pcm_format,
                channels as u32,
                sample_rate as u32,
                frames_per_buffer,
                frames_per_period,
            );
        }
    }
    if error < 0 {
        // A failed close leaves the handle open. The C++ only logs that.
        let _ = close_device(wrapper, handle);
        return ptr::null_mut();
    }

    handle
}

/// Turns a device name into the name of its mixer control.
/// "front:CARD=Intel,DEV=0" becomes "hw:CARD=Intel", and "default:CARD=Intel"
/// becomes "CARD=Intel".
fn device_name_to_control_name(device_name: &[u8]) -> Vec<u8> {
    const MIXER_PREFIX: &[u8] = b"hw";
    let Some(pos1) = device_name.iter().position(|&c| c == b':') else {
        return device_name.to_vec();
    };
    let Some(pos2) = device_name.iter().position(|&c| c == b',') else {
        return substr(device_name, pos1 + 1, usize::MAX).to_vec();
    };
    // In C++, `pos2 - pos1` wraps around when the comma comes before the colon,
    // and `substr` then takes the rest of the string.
    let count = if pos2 >= pos1 {
        pos2 - pos1
    } else {
        usize::MAX
    };
    let mut control_name = MIXER_PREFIX.to_vec();
    control_name.extend_from_slice(substr(device_name, pos1, count));
    control_name
}

/// Closes a PCM device. Returns the result of `snd_pcm_close`.
pub fn close_device<W: AlsaWrapper + ?Sized>(wrapper: &W, handle: *mut SndPcm) -> i32 {
    // The C++ reads the name before the close, for its log message.
    let _ = wrapper.pcm_name(handle);
    let error = wrapper.pcm_close(handle);
    if error < 0 {
        log_error(wrapper, error);
    }
    error
}

/// Opens a capture device. `buffer_us` is the size of the ring buffer and
/// `period_us` the size of a packet. Returns null on failure.
///
/// In capture devices, the latency depends more on `period_us`. One may need
/// more detail than the value that ALSA sets implicitly.
#[allow(clippy::too_many_arguments)]
pub fn open_capture_device<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    device_name: &[u8],
    channels: i32,
    sample_rate: i32,
    pcm_format: PcmFormat,
    buffer_us: i32,
    period_us: i32,
) -> *mut SndPcm {
    open_device(
        wrapper,
        device_name,
        PcmStream::Capture,
        channels,
        sample_rate,
        pcm_format,
        buffer_us,
        period_us,
    )
}

/// Opens a playback device. Returns null on failure.
pub fn open_playback_device<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    device_name: &[u8],
    channels: i32,
    sample_rate: i32,
    pcm_format: PcmFormat,
    buffer_us: i32,
) -> *mut SndPcm {
    open_device(
        wrapper,
        device_name,
        PcmStream::Playback,
        channels,
        sample_rate,
        pcm_format,
        buffer_us,
        0,
    )
}

/// Opens the mixer of a device and attaches it to the device's control. Returns
/// null on failure.
pub fn open_mixer<W: AlsaWrapper + ?Sized>(wrapper: &W, device_name: &[u8]) -> *mut SndMixer {
    let mut mixer: *mut SndMixer = ptr::null_mut();

    let mut error = wrapper.mixer_open(&mut mixer, 0);
    if error < 0 {
        log_error(wrapper, error);
        return ptr::null_mut();
    }

    let control_name = device_name_to_control_name(device_name);
    error = wrapper.mixer_attach(mixer, &control_name);
    if error < 0 {
        log_error(wrapper, error);
        close_mixer(wrapper, mixer, device_name);
        return ptr::null_mut();
    }

    error = wrapper.mixer_element_register(mixer, ptr::null_mut(), None);
    if error < 0 {
        log_error(wrapper, error);
        close_mixer(wrapper, mixer, device_name);
        return ptr::null_mut();
    }

    mixer
}

/// Frees and closes a mixer, and detaches it from the device's control when
/// `device_name` is not empty. Does nothing for a null mixer.
pub fn close_mixer<W: AlsaWrapper + ?Sized>(wrapper: &W, mixer: *mut SndMixer, device_name: &[u8]) {
    if mixer.is_null() {
        return;
    }

    wrapper.mixer_free(mixer);

    if !device_name.is_empty() {
        let control_name = device_name_to_control_name(device_name);
        let error = wrapper.mixer_detach(mixer, &control_name);
        if error < 0 {
            log_error(wrapper, error);
        }
    }

    let error = wrapper.mixer_close(mixer);
    if error < 0 {
        log_error(wrapper, error);
    }
}

/// Loads the mixer and returns its "Capture" element, or its "Mic" element when
/// there is no active "Capture" element. Returns null if neither exists.
pub fn load_capture_mixer_element<W: AlsaWrapper + ?Sized>(
    wrapper: &W,
    mixer: *mut SndMixer,
) -> *mut SndMixerElem {
    if mixer.is_null() {
        return ptr::null_mut();
    }

    let error = wrapper.mixer_load(mixer);
    if error < 0 {
        log_error(wrapper, error);
        return ptr::null_mut();
    }

    let mut mic_elem: *mut SndMixerElem = ptr::null_mut();
    let mut elem = wrapper.mixer_first_elem(mixer);
    while !elem.is_null() {
        if wrapper.mixer_selem_is_active(elem) != 0 {
            // A null name is an empty name, which matches neither element.
            if let Some(elem_name) = wrapper.mixer_selem_name(elem) {
                if elem_name == b"Capture" {
                    return elem;
                } else if elem_name == b"Mic" {
                    mic_elem = elem;
                }
            }
        }
        elem = wrapper.mixer_next_elem(elem);
    }

    // No "Capture" handle was found, so use the "Mic" handle.
    mic_elem
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_alsa::{FakeAlsa, HW_PARAMS_PTR, PCM_PTR};

    const PCM_FORMAT: PcmFormat = PcmFormat::S16;

    fn pcm_ptr() -> *mut SndPcm {
        PCM_PTR as *mut SndPcm
    }

    #[test]
    fn free_hw_params() {
        // Port of FreeHwParams in alsa_util_unittest.cc.
        let fake = FakeAlsa::default();
        fake.script("pcm_set_params", &[-1]);
        fake.script("pcm_hw_params_any", &[-1]);
        fake.script("pcm_close", &[0]);
        let handle = open_capture_device(&fake, b"default", 2, 48000, PCM_FORMAT, 40000, 10000);
        assert!(handle.is_null());
        assert_eq!(
            fake.calls(),
            [
                "pcm_open",
                "pcm_set_params",
                "str_error",
                "pcm_hw_params_malloc",
                "pcm_hw_params_any",
                "str_error",
                "pcm_hw_params_free",
                "pcm_name",
                "pcm_close",
            ]
        );
        assert_eq!(fake.hw_params_frees(), [HW_PARAMS_PTR]);
    }

    #[test]
    fn playback_open_succeeds_without_custom_parameters() {
        let fake = FakeAlsa::default();
        let handle = open_playback_device(&fake, b"default", 2, 48000, PCM_FORMAT, 40000);
        assert_eq!(handle, pcm_ptr());
        assert_eq!(fake.calls(), ["pcm_open", "pcm_set_params"]);
    }

    #[test]
    fn playback_open_failure_does_not_try_custom_parameters() {
        // Playback has no period size, so a failed default setting closes the
        // device at once.
        let fake = FakeAlsa::default();
        fake.script("pcm_set_params", &[-1]);
        fake.script("pcm_close", &[0]);
        let handle = open_playback_device(&fake, b"default", 2, 48000, PCM_FORMAT, 40000);
        assert!(handle.is_null());
        assert_eq!(
            fake.calls(),
            [
                "pcm_open",
                "pcm_set_params",
                "str_error",
                "pcm_name",
                "pcm_close"
            ]
        );
    }

    #[test]
    fn capture_open_falls_back_to_custom_parameters() {
        // buffer 40000 us and period 10000 us at 48000 Hz give 1920 and 480
        // frames. Each of the calls below is the one that the C++ makes in order.
        let fake = FakeAlsa::default();
        fake.script("pcm_set_params", &[-1]);
        let handle = open_capture_device(&fake, b"default", 2, 48000, PCM_FORMAT, 40000, 10000);
        assert_eq!(handle, pcm_ptr());
        assert_eq!(
            fake.calls(),
            [
                "pcm_open",
                "pcm_set_params",
                "str_error",
                "pcm_hw_params_malloc",
                "pcm_hw_params_any",
                "pcm_hw_params_set_rate_resample",
                "pcm_hw_params_set_access",
                "pcm_hw_params_set_format",
                "pcm_hw_params_set_channels",
                "pcm_hw_params_set_rate_near",
                "pcm_hw_params_set_buffer_size_near",
                "pcm_hw_params_set_period_size_near",
                "pcm_hw_params",
                "pcm_hw_params_free",
                "pcm_sw_params_malloc",
                "pcm_sw_params_current",
                "pcm_sw_params_set_start_threshold",
                "pcm_sw_params_set_avail_min",
                "pcm_sw_params",
                "pcm_sw_params_free",
            ]
        );
        assert_eq!(fake.hw_params_frees(), [HW_PARAMS_PTR]);
    }

    #[test]
    fn period_larger_than_half_the_buffer_is_rejected() {
        // At 1000 Hz a buffer of 40000 us is 40 frames and a period of 30000 us
        // is 30 frames, which is over half the buffer. The sequence stops before
        // the hardware parameters are set.
        let fake = FakeAlsa::default();
        fake.script("pcm_set_params", &[-1]);
        fake.script("pcm_close", &[0]);
        let handle = open_capture_device(&fake, b"default", 2, 1000, PCM_FORMAT, 40000, 30000);
        assert!(handle.is_null());
        let calls = fake.calls();
        assert!(!calls.contains(&"pcm_hw_params"));
        assert!(calls.contains(&"pcm_close"));
    }

    #[test]
    fn zero_period_in_sw_params_returns_einval() {
        let fake = FakeAlsa::default();
        assert_eq!(configure_sw_params(&fake, pcm_ptr(), 1920, 0), -EINVAL);
        assert_eq!(
            fake.calls(),
            [
                "pcm_sw_params_malloc",
                "pcm_sw_params_current",
                "pcm_sw_params_free"
            ]
        );
    }

    #[test]
    fn device_name_to_control_name_cases() {
        assert_eq!(
            device_name_to_control_name(b"front:CARD=Intel,DEV=0"),
            b"hw:CARD=Intel"
        );
        assert_eq!(
            device_name_to_control_name(b"default:CARD=Intel"),
            b"CARD=Intel"
        );
        assert_eq!(device_name_to_control_name(b"hw:0,0"), b"hw:0");
        assert_eq!(device_name_to_control_name(b"default"), b"default");
        // A comma before the colon: C++ computes pos2 - pos1 with wrap-around,
        // and substr then takes the rest of the string.
        assert_eq!(device_name_to_control_name(b"a,b:c"), b"hw:c");
    }

    #[test]
    fn open_mixer_and_close_mixer_calls() {
        let fake = FakeAlsa::default();
        let mixer = open_mixer(&fake, b"hw:0,0");
        assert!(!mixer.is_null());
        assert_eq!(
            fake.calls(),
            ["mixer_open", "mixer_attach", "mixer_element_register"]
        );

        let fake = FakeAlsa::default();
        fake.script("mixer_attach", &[-1]);
        assert!(open_mixer(&fake, b"default").is_null());
        assert_eq!(
            fake.calls(),
            [
                "mixer_open",
                "mixer_attach",
                "str_error",
                "mixer_free",
                "mixer_detach",
                "mixer_close"
            ]
        );
    }

    #[test]
    fn close_mixer_without_a_mixer_does_nothing() {
        let fake = FakeAlsa::default();
        close_mixer(&fake, ptr::null_mut(), b"default");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn close_mixer_with_empty_device_name_skips_detach() {
        let fake = FakeAlsa::default();
        close_mixer(&fake, pcm_ptr() as *mut SndMixer, b"");
        assert_eq!(fake.calls(), ["mixer_free", "mixer_close"]);
    }

    #[test]
    fn load_capture_mixer_element_prefers_capture_over_mic() {
        let fake = FakeAlsa::default();
        fake.set_mixer_elems(&[
            (0x3000, b"Mic", true),
            (0x3010, b"Capture", false),
            (0x3020, b"Capture", true),
        ]);
        let mixer = pcm_ptr() as *mut SndMixer;
        let elem = load_capture_mixer_element(&fake, mixer);
        assert_eq!(elem as usize, 0x3020);
    }

    #[test]
    fn load_capture_mixer_element_falls_back_to_mic_then_null() {
        let fake = FakeAlsa::default();
        fake.set_mixer_elems(&[(0x3000, b"Master", true), (0x3010, b"Mic", true)]);
        let mixer = pcm_ptr() as *mut SndMixer;
        assert_eq!(load_capture_mixer_element(&fake, mixer) as usize, 0x3010);

        let fake = FakeAlsa::default();
        fake.set_mixer_elems(&[(0x3000, b"Mic", false)]);
        assert!(load_capture_mixer_element(&fake, mixer).is_null());
        assert!(load_capture_mixer_element(&fake, ptr::null_mut()).is_null());
    }
}

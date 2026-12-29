// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/d3d11_video_device_format_support.{h,cc}`: the
//! `FormatSupportChecker`, which asks a Direct3D 11 device whether it can output
//! a texture format through its video processor.
//!
//! The COM calls are the traits [`D3D11Device`], [`D3D11VideoDevice1`] and
//! [`VideoProcessorEnumerator`]. A call that fails, or gives no object, is
//! `None`, as the failed `HRESULT` is in C++. The constants are the values of
//! the Windows SDK headers `d3d11.h`, `d3d11_1.h` and `dxgiformat.h`, which are
//! not in this source tree.

/// `DXGI_FORMAT`.
pub type DxgiFormat = u32;

/// `DXGI_FORMAT_NV12`.
pub const DXGI_FORMAT_NV12: DxgiFormat = 103;

/// `D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT`: the flag of the enumerator
/// for an output format.
pub const D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT: u32 = 0x2;

/// `D3D11_FORMAT_SUPPORT_VIDEO_PROCESSOR_OUTPUT`: the flag of the device for an
/// output format of the video processor.
pub const D3D11_FORMAT_SUPPORT_VIDEO_PROCESSOR_OUTPUT: u32 = 0x1000_0000;

/// `D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE`.
pub const D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE: u32 = 0;

/// `D3D11_VIDEO_USAGE_PLAYBACK_NORMAL`.
pub const D3D11_VIDEO_USAGE_PLAYBACK_NORMAL: u32 = 0;

/// `D3D11_VIDEO_PROCESSOR_CONTENT_DESC`, with the fields that the checker sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoProcessorContentDesc {
    pub input_frame_format: u32,
    /// `InputFrameRate`: numerator and denominator.
    pub input_frame_rate: (u32, u32),
    pub input_width: u32,
    pub input_height: u32,
    /// `OutputFrameRate`: numerator and denominator.
    pub output_frame_rate: (u32, u32),
    pub output_width: u32,
    pub output_height: u32,
    pub usage: u32,
}

/// `ID3D11Device`, as the checker uses it.
pub trait D3D11Device {
    /// `QueryInterface(IID_ID3D11VideoDevice1)`: the video device, or `None` if
    /// the query fails.
    fn query_video_device1(&self) -> Option<Box<dyn D3D11VideoDevice1>>;

    /// `CheckFormatSupport(format, &flags)`: the flags, or `None` if the call
    /// fails.
    fn check_format_support(&self, format: DxgiFormat) -> Option<u32>;
}

/// `ID3D11VideoDevice1`, as the checker uses it.
pub trait D3D11VideoDevice1 {
    /// `CreateVideoProcessorEnumerator(desc, &enumerator)`: the enumerator, or
    /// `None` if the call fails or gives no enumerator.
    fn create_video_processor_enumerator(
        &self,
        desc: &VideoProcessorContentDesc,
    ) -> Option<Box<dyn VideoProcessorEnumerator>>;
}

/// `ID3D11VideoProcessorEnumerator`, as the checker uses it.
pub trait VideoProcessorEnumerator {
    /// `CheckVideoProcessorFormat(format, &flags)`: the flags, or `None` if the
    /// call fails.
    fn check_video_processor_format(&self, format: DxgiFormat) -> Option<u32>;
}

/// `FormatSupportChecker`.
///
/// The C++ destructor releases the enumerator and the device. Here the boxes
/// are dropped with the checker.
pub struct FormatSupportChecker {
    /// `device_`: `None` for a null device, which the tests use.
    device: Option<Box<dyn D3D11Device>>,
    /// `enumerator_`: set by [`FormatSupportChecker::initialize`] once the
    /// enumerator is made, even if a later check of it fails.
    enumerator: Option<Box<dyn VideoProcessorEnumerator>>,
    /// `initialized_`: true when `initialize` succeeded.
    initialized: bool,
}

impl FormatSupportChecker {
    /// `FormatSupportChecker(device)`. `device` may be `None`, mostly for tests.
    pub fn new(device: Option<Box<dyn D3D11Device>>) -> Self {
        Self {
            device,
            enumerator: None,
            initialized: false,
        }
    }

    /// `Initialize()`: sets up the device to check format support. Returns false
    /// if there is a failure.
    pub fn initialize(&mut self) -> bool {
        let Some(device) = self.device.as_ref() else {
            return false;
        };
        let Some(video_device) = device.query_video_device1() else {
            return false;
        };
        // The values here should have no effect on the supported profiles, but
        // they are needed for the initialization.
        let desc = VideoProcessorContentDesc {
            input_frame_format: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            input_frame_rate: (60, 1),
            input_width: 1920,
            input_height: 1080,
            output_frame_rate: (60, 1),
            output_width: 1920,
            output_height: 1080,
            usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        let Some(enumerator) = video_device.create_video_processor_enumerator(&desc) else {
            return false;
        };
        // Kept even if the checks below fail, as the C++ member is.
        let enumerator = self.enumerator.insert(enumerator);
        // The checks that the format calls do not fail.
        let example = DXGI_FORMAT_NV12;
        if device.check_format_support(example).is_none() {
            return false;
        }
        if enumerator.check_video_processor_format(example).is_none() {
            return false;
        }
        self.initialized = true;
        true
    }

    /// `CheckOutputFormatSupport(format)`: true if the device's texture
    /// processing pipeline supports `format` as an output texture.
    pub fn check_output_format_support(&self, format: DxgiFormat) -> bool {
        let (Some(device), Some(enumerator)) = (self.device.as_ref(), self.enumerator.as_ref())
        else {
            return false;
        };
        debug_assert!(self.initialized);
        let Some(device_flags) = device.check_format_support(format) else {
            return false;
        };
        let Some(enumerator_flags) = enumerator.check_video_processor_format(format) else {
            return false;
        };
        (enumerator_flags & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT) != 0
            && (device_flags & D3D11_FORMAT_SUPPORT_VIDEO_PROCESSOR_OUTPUT) != 0
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// The outcomes of the calls of a fake device. `None` is a failed call.
    struct State {
        /// Whether `QueryInterface(IID_ID3D11VideoDevice1)` succeeds.
        has_video_device: bool,
        /// Whether `CreateVideoProcessorEnumerator` gives an enumerator.
        has_enumerator: bool,
        /// The flags of `CheckFormatSupport` on the device.
        device_flags: Cell<Option<u32>>,
        /// The flags of `CheckVideoProcessorFormat` on the enumerator.
        enumerator_flags: Cell<Option<u32>>,
    }

    /// A fake device, whose outcomes can be changed after it is made.
    struct FakeDevice(Rc<State>);

    struct FakeVideoDevice(Rc<State>);

    struct FakeEnumerator(Rc<State>);

    impl D3D11Device for FakeDevice {
        fn query_video_device1(&self) -> Option<Box<dyn D3D11VideoDevice1>> {
            if self.0.has_video_device {
                Some(Box::new(FakeVideoDevice(self.0.clone())))
            } else {
                None
            }
        }

        fn check_format_support(&self, _format: DxgiFormat) -> Option<u32> {
            self.0.device_flags.get()
        }
    }

    impl D3D11VideoDevice1 for FakeVideoDevice {
        fn create_video_processor_enumerator(
            &self,
            _desc: &VideoProcessorContentDesc,
        ) -> Option<Box<dyn VideoProcessorEnumerator>> {
            if self.0.has_enumerator {
                Some(Box::new(FakeEnumerator(self.0.clone())))
            } else {
                None
            }
        }
    }

    impl VideoProcessorEnumerator for FakeEnumerator {
        fn check_video_processor_format(&self, _format: DxgiFormat) -> Option<u32> {
            self.0.enumerator_flags.get()
        }
    }

    /// A device whose calls succeed, and whose checks give no support flags.
    fn state(has_video_device: bool, has_enumerator: bool) -> Rc<State> {
        Rc::new(State {
            has_video_device,
            has_enumerator,
            device_flags: Cell::new(Some(0)),
            enumerator_flags: Cell::new(Some(0)),
        })
    }

    fn working_state() -> Rc<State> {
        state(true, true)
    }

    #[test]
    fn null_device_doesnt_crash() {
        let mut checker = FormatSupportChecker::new(None);
        // Init and check should both fail, but not crash.
        assert!(!checker.initialize());
        assert!(!checker.check_output_format_support(DXGI_FORMAT_NV12));
    }

    #[test]
    fn check_initialization_cant_cast() {
        let state = working_state();
        let mut checker = FormatSupportChecker::new(Some(Box::new(FakeDevice(state))));
        assert!(checker.initialize());
    }

    #[test]
    fn check_initialization_fails_without_video_device() {
        let state = state(false, true);
        let mut checker = FormatSupportChecker::new(Some(Box::new(FakeDevice(state))));
        assert!(!checker.initialize());
    }

    #[test]
    fn check_initialization_fails_without_enumerator() {
        let state = state(true, false);
        let mut checker = FormatSupportChecker::new(Some(Box::new(FakeDevice(state))));
        assert!(!checker.initialize());
    }

    #[test]
    fn check_format_support_works() {
        let state = working_state();
        let mut checker = FormatSupportChecker::new(Some(Box::new(FakeDevice(state.clone()))));
        assert!(checker.initialize());
        state
            .enumerator_flags
            .set(Some(D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT));
        state
            .device_flags
            .set(Some(D3D11_FORMAT_SUPPORT_VIDEO_PROCESSOR_OUTPUT));
        assert!(checker.check_output_format_support(DXGI_FORMAT_NV12));
    }

    #[test]
    fn check_format_support_requires_both() {
        let state = working_state();
        let mut checker = FormatSupportChecker::new(Some(Box::new(FakeDevice(state.clone()))));
        assert!(checker.initialize());
        state
            .enumerator_flags
            .set(Some(D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT));
        state.device_flags.set(Some(0));
        assert!(!checker.check_output_format_support(DXGI_FORMAT_NV12));
    }

    #[test]
    fn check_format_support_fails_when_a_call_fails() {
        let state = working_state();
        let mut checker = FormatSupportChecker::new(Some(Box::new(FakeDevice(state.clone()))));
        assert!(checker.initialize());
        state
            .enumerator_flags
            .set(Some(D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT));
        // The device check fails.
        state.device_flags.set(None);
        assert!(!checker.check_output_format_support(DXGI_FORMAT_NV12));
    }
}

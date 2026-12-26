// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/windows_types.h`.
//!
//! The header has no preprocessor condition. It is only included by code that
//! is compiled for Windows, but its typedefs compile everywhere, so they are
//! ported here as opaque types. Nothing on Linux or ChromeOS uses them.

/// `struct HDC__`: an opaque device context. It is only used through pointers.
#[allow(non_camel_case_types)]
pub enum HDC__ {}

/// `HDC`: a handle to a device context. It is a pointer that is never
/// dereferenced in this crate.
#[allow(clippy::upper_case_acronyms)]
pub type HDC = *mut HDC__;

/// `struct _devicemodeW`: the device mode record, which is only named here.
#[allow(non_camel_case_types)]
pub enum _devicemodeW {}

/// `DEVMODE`: the device mode record. It is an incomplete type, as in C++.
#[allow(clippy::upper_case_acronyms)]
pub type DEVMODE = _devicemodeW;

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn hdc_is_a_pointer() {
        assert_eq!(size_of::<HDC>(), size_of::<*mut u8>());
    }

    #[test]
    fn devmode_is_an_incomplete_type() {
        // The record has no values, so it is only named.
        assert_eq!(size_of::<DEVMODE>(), 0);
    }
}

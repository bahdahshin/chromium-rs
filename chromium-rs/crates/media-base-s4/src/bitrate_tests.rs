// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `bitrate.rs`, from `media/base/bitrate_unittest.cc`.

use super::*;

#[test]
fn constant_bitrate_to_string() {
    let bitrate = Bitrate::constant_bitrate(1234);

    assert_eq!(bitrate.to_string_form(), "CBR: 1234 bps");
}

#[test]
fn variable_bitrate_to_string() {
    let bitrate = Bitrate::variable_bitrate(0, 123_456);

    assert_eq!(
        bitrate.to_string_form(),
        "VBR: target 0 bps, peak 123456 bps"
    );
}

#[test]
fn default_is_constant_zero() {
    let bitrate = Bitrate::default();
    assert_eq!(bitrate.mode(), Mode::Constant);
    assert_eq!(bitrate.target_bps(), 0);
    assert_eq!(bitrate.peak_bps(), 0);
    assert_eq!(bitrate, Bitrate::constant_bitrate(0));
}

#[test]
fn external_rate_control_has_no_bitrates() {
    let bitrate = Bitrate::external_rate_control();
    assert_eq!(bitrate.mode(), Mode::External);
    assert_eq!(bitrate.target_bps(), 0);
    // `peak_bps()` is not called here. Its debug check (C++ `DCHECK_EQ`) fails
    // for the external mode, as it does in the C++ code.
    assert_eq!(bitrate.to_string_form(), "External");
}

#[test]
fn equality_compares_mode_and_rates() {
    assert_eq!(
        Bitrate::variable_bitrate(10, 20),
        Bitrate::variable_bitrate(10, 20)
    );
    assert_ne!(
        Bitrate::variable_bitrate(10, 20),
        Bitrate::variable_bitrate(10, 30)
    );
    assert_ne!(
        Bitrate::constant_bitrate(10),
        Bitrate::external_rate_control()
    );
}

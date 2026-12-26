// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/tribool.h` and `tribool.cc`.

/// A boolean that can also be unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Tribool {
    Unknown = -1,
    False = 0,
    True = 1,
}

/// `TriboolFromBool`.
pub fn tribool_from_bool(b: bool) -> Tribool {
    if b {
        Tribool::True
    } else {
        Tribool::False
    }
}

/// `TriboolToBoolOrDie`.
///
/// # Panics
///
/// Panics if `tribool` is `Tribool::Unknown`.
pub fn tribool_to_bool_or_die(tribool: Tribool) -> bool {
    assert!(tribool != Tribool::Unknown, "tribool must not be unknown");
    tribool == Tribool::True
}

/// `TriboolToBoolOr`.
pub fn tribool_to_bool_or(tribool: Tribool, default_value: bool) -> bool {
    match tribool {
        Tribool::True => true,
        Tribool::False => false,
        Tribool::Unknown => default_value,
    }
}

/// `TriboolToString`.
pub fn tribool_to_string(tribool: Tribool) -> String {
    match tribool {
        Tribool::Unknown => "Unknown".to_string(),
        Tribool::False => "False".to_string(),
        Tribool::True => "True".to_string(),
    }
}

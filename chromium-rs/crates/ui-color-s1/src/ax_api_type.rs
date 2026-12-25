// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/accessibility/platform/inspect/ax_api_type.h` and `ax_api_type.cc`: the
//! platform accessibility APIs that the inspector can read.

use std::fmt;

/// `ui::AXApiType::TypeConstant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeConstant {
    None,
    Android,
    /// The Java-side "external" Android tree.
    AndroidExternal,
    Blink,
    Fuchsia,
    Mac,
    Linux,
    WinIa2,
    WinUia,
}

/// `ui::AXApiType::Type`: one of the [`TypeConstant`] values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AxApiType {
    type_constant: TypeConstant,
}

impl From<TypeConstant> for AxApiType {
    fn from(type_constant: TypeConstant) -> Self {
        Self { type_constant }
    }
}

impl From<AxApiType> for TypeConstant {
    fn from(api_type: AxApiType) -> Self {
        api_type.type_constant
    }
}

// These strings are stored in prefs for chrome://accessibility, do not rename.
const ANDROID_STRING: &str = "android";
const ANDROID_EXTERNAL_STRING: &str = "android_external";
const BLINK_STRING: &str = "blink";
const FUCHSIA_STRING: &str = "fuchsia";
const MAC_STRING: &str = "mac";
const LINUX_STRING: &str = "linux";
const WIN_IA2_STRING: &str = "ia2";
const WIN_UIA_STRING: &str = "uia";

impl AxApiType {
    /// `AXApiType::Type::operator std::string_view`. Returns `None` for
    /// [`TypeConstant::None`], which the C++ reports with `NOTREACHED()`.
    pub fn as_str(&self) -> Option<&'static str> {
        match self.type_constant {
            TypeConstant::None => None,
            TypeConstant::Android => Some(ANDROID_STRING),
            TypeConstant::AndroidExternal => Some(ANDROID_EXTERNAL_STRING),
            TypeConstant::Blink => Some(BLINK_STRING),
            TypeConstant::Fuchsia => Some(FUCHSIA_STRING),
            TypeConstant::Mac => Some(MAC_STRING),
            TypeConstant::Linux => Some(LINUX_STRING),
            TypeConstant::WinIa2 => Some(WIN_IA2_STRING),
            TypeConstant::WinUia => Some(WIN_UIA_STRING),
        }
    }

    /// `AXApiType::From`: the type with the name `type_str`. Returns `None` for
    /// an unknown name, which the C++ reports with `NOTREACHED()`.
    pub fn from_name(type_str: &str) -> Option<AxApiType> {
        let type_constant = match type_str {
            ANDROID_STRING => TypeConstant::Android,
            ANDROID_EXTERNAL_STRING => TypeConstant::AndroidExternal,
            BLINK_STRING => TypeConstant::Blink,
            FUCHSIA_STRING => TypeConstant::Fuchsia,
            MAC_STRING => TypeConstant::Mac,
            LINUX_STRING => TypeConstant::Linux,
            WIN_IA2_STRING => TypeConstant::WinIa2,
            WIN_UIA_STRING => TypeConstant::WinUia,
            _ => return None,
        };
        Some(AxApiType::from(type_constant))
    }
}

impl fmt::Display for AxApiType {
    /// `AXApiType::Type::operator std::string`. Writes nothing for
    /// [`TypeConstant::None`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str().unwrap_or_default())
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/extension_set.cc`. The set type and `HasExtension` are in
//! `ui-gfx-s1`, which this module uses.

use chromium_base::strings::trim_ascii_whitespace;
use ui_gfx_s1::extension_set as s1;

pub use ui_gfx_s1::extension_set::ExtensionSet;

/// Splits a space-separated extension string into a set. Each name is trimmed
/// of whitespace, and empty names are kept.
pub fn make_extension_set(extensions_string: &str) -> ExtensionSet<'_> {
    extensions_string
        .split(' ')
        .map(trim_ascii_whitespace)
        .collect()
}

/// Whether `extension` is in `extension_set`.
pub fn has_extension(extension_set: &ExtensionSet<'_>, extension: &str) -> bool {
    s1::has_extension(extension_set, extension)
}

/// The names of `extension_set` joined by spaces, in sorted order.
pub fn make_extension_string(extension_set: &ExtensionSet<'_>) -> String {
    extension_set
        .iter()
        .copied()
        .collect::<Vec<&str>>()
        .join(" ")
}

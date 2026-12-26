// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A set of extension names, as in `ExtensionSet` (`base::flat_set` of
//! `string_view`). The C++ literal overload of `HasExtension` is not needed
//! here: a Rust `&str` has no trailing NUL to strip.

use std::collections::BTreeSet;

/// A sorted set of extension names that borrow from the extensions string.
pub type ExtensionSet<'a> = BTreeSet<&'a str>;

/// True if `extension` is in `extension_set`.
pub fn has_extension(extension_set: &ExtensionSet<'_>, extension: &str) -> bool {
    extension_set.contains(extension)
}

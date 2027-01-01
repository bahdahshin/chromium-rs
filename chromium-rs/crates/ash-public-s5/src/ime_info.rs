// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/ime_info.h` and `.cc`: the input method and its menu items.
//!
//! The C++ `std::u16string` fields are `Vec<u16>`, so that any UTF-16 content
//! survives unchanged.

/// `ash::ImeInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeInfo {
    /// True if the IME is a third-party extension.
    pub third_party: bool,
    /// ID that identifies the IME (e.g., "t:latn-post", "pinyin", "hangul").
    pub id: String,
    /// Long name of the IME, which is used as the user-visible name.
    pub name: Vec<u16>,
    /// UI indicator for the IME (e.g., "US").
    pub short_name: Vec<u16>,
}

/// `ash::ImeMenuItem`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeMenuItem {
    /// True if the item is selected / enabled.
    pub checked: bool,
    /// The key which identifies the property controlled by the menu item.
    pub key: String,
    /// The item label, e.g. "Hiragana".
    pub label: Vec<u16>,
}

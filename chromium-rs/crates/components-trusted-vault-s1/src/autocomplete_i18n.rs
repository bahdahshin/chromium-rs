// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/autocomplete_i18n.h`.

/// The ICU call that the comparison needs: `u_tolower` of a code point.
pub trait UToLower {
    /// `u_tolower`: the simple lower-case mapping of `c`.
    fn u_tolower(&self, c: u32) -> u32;
}

/// `SimpleCaseInsensitiveCompareUCS2`: whether two UTF-16 code units are equal
/// once lower-cased. The C++ struct is a function object; here `icu` supplies
/// the lower-casing.
#[derive(Clone, Copy, Debug)]
pub struct SimpleCaseInsensitiveCompareUcs2<'a, I: ?Sized + UToLower> {
    pub icu: &'a I,
}

impl<I: ?Sized + UToLower> SimpleCaseInsensitiveCompareUcs2<'_, I> {
    /// `operator()`.
    pub fn call(&self, x: u16, y: u16) -> bool {
        self.icu.u_tolower(u32::from(x)) == self.icu.u_tolower(u32::from(y))
    }
}

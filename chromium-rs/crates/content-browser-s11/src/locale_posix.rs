// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/app/locale_posix.{h,cc}`: the setup of the C library
//! locale at startup.
//!
//! The C++ calls `setlocale` directly. That is process-wide state of the C
//! library, so here it is the trait [`CLibraryLocale`], which the caller
//! supplies. The tests use a fake of it.

/// The categories of `setlocale`, in the order of the C++ list. The Linux
/// system has all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleCategory {
    All,
    Ctype,
    Numeric,
    Collate,
    Monetary,
    Messages,
    Time,
    Paper,
    Name,
    Address,
    Telephone,
    Measurement,
    Identification,
}

/// The categories that `InitializeCLibraryLocale` sets one by one when
/// `setlocale(LC_ALL, "")` fails, in the order of the C++ array.
const FALLBACK_CATEGORIES: [LocaleCategory; 11] = [
    LocaleCategory::Ctype,
    LocaleCategory::Collate,
    LocaleCategory::Monetary,
    LocaleCategory::Messages,
    LocaleCategory::Time,
    LocaleCategory::Paper,
    LocaleCategory::Name,
    LocaleCategory::Address,
    LocaleCategory::Telephone,
    LocaleCategory::Measurement,
    LocaleCategory::Identification,
];

/// The C library's `setlocale`.
pub trait CLibraryLocale {
    /// `setlocale(category, locale)`. `None` is a null `locale`, which queries
    /// the current locale. `Some("")` selects the locale from the environment.
    /// The result is `None` where the C library returns null, and then nothing
    /// was changed.
    fn setlocale(&self, category: LocaleCategory, locale: Option<&str>) -> Option<String>;
}

/// `IsCtypeAsciiLocale`: whether LC_CTYPE is the "C" or the "POSIX" locale.
fn is_ctype_ascii_locale<L: CLibraryLocale + ?Sized>(locale: &L) -> bool {
    match locale.setlocale(LocaleCategory::Ctype, None) {
        None => false,
        Some(name) => name == "C" || name == "POSIX",
    }
}

/// `InitializeCLibraryLocale`: sets the C library locale from the environment.
pub fn initialize_c_library_locale<L: CLibraryLocale + ?Sized>(locale: &L) {
    // Set C library locale to make sure CommandLine can parse argument values
    // in the correct encoding, and to make sure generated file names are in
    // the file system's encoding.
    if locale.setlocale(LocaleCategory::All, Some("")).is_none() {
        // At least one category names a locale that isn't installed, so nothing
        // was changed. Set the categories one by one so that the valid ones
        // still take effect. LC_NUMERIC is set to "C" below anyway.
        for category in FALLBACK_CATEGORIES {
            locale.setlocale(category, Some(""));
        }
    }

    // In the "C" and "POSIX" locales, the character set is ASCII and multibyte
    // conversions fail on any non-ASCII character, which breaks non-ASCII file
    // names. UTF-8 is a superset of ASCII, so LC_CTYPE is set to C.UTF-8 then.
    if is_ctype_ascii_locale(locale) {
        locale.setlocale(LocaleCategory::Ctype, Some("C.UTF-8"));
    }

    // The locale-sensitive number conversions of the C library are never
    // wanted, so LC_NUMERIC is the "C" locale. User interface number
    // conversions go through ICU.
    locale.setlocale(LocaleCategory::Numeric, Some("C"));
}

#[cfg(test)]
mod tests;

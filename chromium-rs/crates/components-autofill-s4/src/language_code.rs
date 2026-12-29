// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/language_code.h`.

/// A language code: a lowercase alphabetic string of length up to 3, with the
/// exceptions `zh-*` and `mni-*`. The string `und` is an undetermined or
/// unknown language. Other strings, such as `unknown`, also occur.
///
/// This is the C++ `base::StrongAlias<LanguageCodeTag, std::string>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LanguageCode(pub String);

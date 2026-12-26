// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/web_exposed_isolation_level.h`.

/// `content::WebExposedIsolationLevel`: how isolated a page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebExposedIsolationLevel {
    kNotIsolated,
    kIsolated,
    kIsolatedApplication,
}

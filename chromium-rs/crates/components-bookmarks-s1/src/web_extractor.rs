// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/web_extractor.{h,cc}`.

use chromium_base::value::Value;

use crate::web_wrapper::WebWrapper;

/// `commerce::WebExtractor`: extracts commerce information locally from a
/// `WebWrapper`.
///
/// The C++ `WeakPtrFactory` member is private and has no accessor in the header,
/// so it has no port.
pub trait WebExtractor {
    /// Extracts the commerce-related meta info from `web_wrapper`, and returns the
    /// result through `callback`.
    fn extract_meta_info(
        &mut self,
        web_wrapper: &mut dyn WebWrapper,
        callback: Box<dyn FnOnce(Value)>,
    );
}

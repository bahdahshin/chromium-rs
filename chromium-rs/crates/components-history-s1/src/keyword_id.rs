// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/keyword_id.h`.

use components_policy_s2::search_engines::template_url_id::TemplateUrlId;

/// `history::KeywordID`, which is `TemplateURLID`.
pub type KeywordId = TemplateUrlId;

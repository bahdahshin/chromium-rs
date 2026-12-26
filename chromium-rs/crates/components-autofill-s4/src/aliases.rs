// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/aliases.h`. The C++ `StrongAlias`
//! types are newtypes here, so that a `bool` of one meaning cannot be passed
//! where another is expected. Each one derives the traits that the C++
//! `StrongAlias` has.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types;

/// Whether a first suggestion gets auto selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AutoselectFirstSuggestion(pub bool);

/// Whether the Autofill suggestion UI should close on focus loss.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AutofillSuggestionsIgnoreFocusLoss(pub bool);

/// The source of an Autofill suggestion request, from the mojom types.
pub use autofill_types::AutofillSuggestionTriggerSource;

/// Whether the call is asynchronous.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsAsync(pub bool);

/// Whether a filled form field value is sensitive (such as a password,
/// payment instrument, or one-time code) and should be redacted from agentic
/// surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IsSensitiveValue(pub bool);

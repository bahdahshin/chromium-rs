// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Partial port of Chromium's structured address model
//! (components/autofill/core/browser/data_model/addresses/).
//!
//! ## C++ files covered
//!
//! * autofill_structured_address_constants.h
//! * autofill_structured_address_component.h, only the parts that do not
//!   depend on the rest of the slice: `VerificationStatus`, its ordering and
//!   conversion functions, and `MergeMode`. The `AddressComponent` class
//!   itself is not ported (see below).
//!
//! ## Not ported
//!
//! * autofill_structured_address_component.h and .cc, class `AddressComponent`
//!   and its subclasses (about 2000 lines). The class is a virtual tree over
//!   `FieldType` values, `AddressCountryCode`, RE2 regular expressions, the
//!   i18n parsing rules, the normalization utilities and feature flags. None
//!   of these exist as crates here, so porting the class would mean inventing
//!   them. It needs its own slice, after those crates exist.
//! * autofill_structured_address_component_store.h and .cc,
//!   `AddressComponentsStore`. It only owns `AddressComponent` nodes keyed by
//!   `FieldType`, so it depends on the class above.
//! * autofill_structured_address_format_provider.h and .cc. The pattern tables
//!   are keyed by the `FieldType` enum, which is not available here.
//! * The `AddressComponent` merge, parse and completion methods, and the
//!   `kAutofillUseCOAddressModel` and `kAutofillUseINAddressModel` feature
//!   checks. They are not ported with the class.
//!
//! ## Tests not ported
//!
//! * autofill_structured_address_component_unittest.cc. These tests use
//!   `AddressComponent` subclasses and the test API. Only the tests of the
//!   verification status functions are ported (see `verification_status`).
//! * autofill_structured_address_unittest.cc,
//!   autofill_structured_address_format_provider_unittest.cc, and the tests of
//!   `AddressComponentsStore`. They depend on the classes above.
//!
//! ## Differences from the C++
//!
//! * `VerificationStatus` is a Rust enum. `ToSafeVerificationStatus` takes an
//!   `i32`, the type of the underlying C++ enum (an unscoped integer), and
//!   returns `None` for values outside the enum.
//! * `MergeMode` is a set of `u32` constants, because the C++ code combines
//!   the values as bit flags in an `unsigned int`.
//! * `kNameSeparators` (a UTF-16 literal) becomes a `&str` with the same two
//!   characters. The C++ terminating NUL is not part of the value.
//! * `kCjkNameSeparatorsRe` becomes a `&str` with the same pattern text. The
//!   pattern is not compiled here, because no regular expression engine is
//!   available.

pub mod constants;
pub mod merge_mode;
pub mod verification_status;

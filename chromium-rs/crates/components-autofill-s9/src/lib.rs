// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `components/autofill`.
//!
//! The modules cover the parsing utilities, the autofill scanner, the field
//! candidates, the logging managers and router, the driver lifecycle, the
//! table helpers, the common utilities, the field data manager, the label
//! source helpers and the password generation utilities.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `logging/log_router.h` and `logging/log_buffer_submitter.h` are not in the
//!   index. Their minimal form is in [`log_router`] and [`log_buffer_submitter`].
//!   `logging/log_receiver.h` is ported as the `LogReceiver` trait in
//!   [`log_router`].
//! - `TextLogReceiver` and `LogToTerminal` (the terminal logging of the C++
//!   `logging/text_log_receiver`) are not ported.
//! - `autofill_client.h`, `autofill_manager.h` and `form_structure.h` are not
//!   ported by any crate. [`autofill_driver::AutofillDriver`] uses associated
//!   types for them.
//! - The `sql::Database` class is not ported here. [`autofill_table_util`] works
//!   on the `DatabaseHost` trait of `sql-s2`.
//! - Changes to the global `FeatureList` and `CommandLine` are not ported. The
//!   functions take them as parameters.
//!
//! ## Tests not ported
//!
//! - Tests of the `LogRouter` text receivers are not ported, because the
//!   receivers themselves are not ported.
//!
//! ## Differences from the C++
//!
//! - `std::string` is `Vec<u8>` and `std::u16string` is `Vec<u16>`. Strings that
//!   are UTF-16 in C++ keep their code units.
//! - `flat_map` and `flat_set` become `BTreeMap` and `BTreeSet`.
//!   `absl::flat_hash_map` becomes `HashMap`.
//! - `OnceCallback` becomes `Box<dyn FnOnce>`.
//! - ICU is reached through the `TextServices` and `RegexEngine` traits, which
//!   are passed in as parameters.
//! - The global command line and feature list are parameters.
//! - `base::PassKey` values become unit structs, or are omitted when the
//!   caller is ported elsewhere.
//! - `FieldDataManager` is owned by its caller, not reference counted.
//! - The browser form callback receives the `LocalFrameToken` of the host frame
//!   instead of an `AutofillDriver*`.
//! - The C++ `MatchInfo::MatchAttribute` is renamed `MatchInfoAttribute`.
//! - `std::ranges::max_element` keeps the first maximum, as the C++ does, and
//!   the Rust code keeps it with a manual loop.
//! - `OptionalRegexFeatureWithState` and `MatchingPattern` are not bit-packed as
//!   in the C++. Their fields are ordinary fields. The C++ default constructor
//!   is the `Default` implementation.
//! - Every `autofill_util_unittest` case is ported. The cases of
//!   `find_shortest_substring_match_in_select` run against a folding test
//!   double, not ICU, so they check the logic of the function and not the ICU
//!   search.

pub mod autofill_driver;
pub mod autofill_parsing_util;
pub mod autofill_scanner;
pub mod autofill_table_util;
pub mod autofill_util;
pub mod field_candidates;
pub mod field_data_manager;
pub mod label_source_util;
pub mod log_buffer_submitter;
pub mod log_manager;
pub mod log_router;
pub mod password_generation_util;

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from Chromium's `components/domain_reliability`,
//! `components/performance_manager` and `components/visited_url_ranking`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/domain_reliability/google_configs.h`, `google_configs.cc`
//!   (module `google_configs`), with `google_configs_unittest.cc`.
//! - `components/performance_manager/public/graph/node_attached_data.h`
//!   (module `node_attached_data`).
//! - `components/performance_manager/public/user_tuning/prefs.h` (module
//!   `prefs`): the preference names, the enums, the constants and the trait of
//!   the declared functions.
//! - `components/performance_manager/public/voting/voting.h` (module `voting`).
//! - `components/visited_url_ranking/public/features.h`, `features.cc` (module
//!   `features`).
//! - `components/visited_url_ranking/public/url_visit_schema.h`,
//!   `url_visit_schema.cc` (module `url_visit_schema`).
//!
//! ## Not ported
//!
//! - The functions declared in `prefs.h` (such as
//!   `IsForceForegroundPriorityForAllTabsEnabled` and `RegisterProfilePrefs`)
//!   are defined in `prefs.cc`, which no crate has. They are the trait
//!   `prefs::UserTuningPrefs`, with the same names and signatures, and the
//!   implementation of that trait is not in this crate.
//! - `NodeAttachedDataMapHelper`, the map of data on a node, is defined in
//!   `node_attached_data.cc`, which is not in this slice. Its three functions
//!   are the trait `node_attached_data::NodeAttachedDataStore`. The node
//!   implements it.
//! - The Android default of `kVisitedURLRankingHistoryFetcherDiscardZeroDurationVisits`
//!   (false on Android, true elsewhere) is not ported. The default here is the
//!   one for the other systems.
//!
//! ## Tests not ported
//!
//! - `google_configs_unittest.cc`: all three tests are ported
//!   (`ConfigsAreValid`, `MaybeGetGoogleConfig` and
//!   `MaybeGetGoogleConfigSubdomains`).
//! - The other files have no unit tests in this slice. Their tests are written
//!   from the C++ code: `voting` tests the channels, the factory and the
//!   votes; `node_attached_data` tests the get, create and destroy functions
//!   with a fake node; `features` and `url_visit_schema` test the default
//!   values and the schema tables.
//!
//! ## Differences from the C++
//!
//! - `google_configs`: hostnames are `&str`. The table is sorted by hostname
//!   and looked up with a binary search. `Config` is returned by value, not as
//!   a `unique_ptr`. Collectors are `GURL`s in a `Vec`.
//! - `node_attached_data`: the data is `Rc<T>`, not a raw pointer, and the
//!   C++ key (the address of a static) is `TypeId::of::<T>()`. The node type
//!   is a generic parameter, and the C++ conversion to `const Node*` is up to
//!   the caller.
//! - `voting`: a null context is detected by the `NullableContext` trait. The
//!   C++ `std::variant` case of `IsNullContext` is an implementation of that
//!   trait for the context type. `VoterId` is not typed by the vote type, as the C++
//!   `VoterId<VoteImpl>` is. The observer is held as `Weak`, because it owns
//!   the factory. A channel holds its factory's state through an `Rc`. The
//!   C++ `PassKey` arguments are not needed. Moves of `VotingChannel` are
//!   Rust moves, and the C++ `Take` is `VotingChannel::take`. Setting a vote
//!   when the observer has been dropped does nothing. The votes map of a channel is
//!   kept in all builds.
//! - `voting::Vote` takes the context type as a parameter, instead of the
//!   `ContextType` alias of the vote implementation. The default vote is the
//!   `VoteType::DEFAULT_VOTE` constant of the vote type.
//! - `features`: `base::FeatureParam<std::string>` is a `FeatureParam<&'static str>`
//!   read with `get_string`. The `base::FeatureParam` of `base::TimeDelta` is
//!   read with `TimeDelta::from_days(1)`.
//! - `url_visit_schema`: the enum variants have the C++ names without the `k`.
//!   `GetNameForInput` returns `Option<&'static str>` instead of a null pointer.

pub mod features;
pub mod google_configs;
pub mod node_attached_data;
pub mod prefs;
pub mod url_visit_schema;
pub mod voting;

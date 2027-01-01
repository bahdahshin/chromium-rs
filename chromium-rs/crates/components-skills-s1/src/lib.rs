// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files. Each has a module of the same name, or of the same
//! name with its folder in front when two files share a name.
//!
//! - `components/skills/public/skills_metrics.{h,cc}`: [`skills_metrics`]
//! - `components/skills/public/skills_mojom_traits.{h,cc}`: [`skills_mojom_traits`]
//! - `components/reporting/util/encrypted_reporting_json_keys.h`: [`encrypted_reporting_json_keys`]
//! - `components/reporting/util/statusor.{h,cc}`: [`statusor`]
//! - `components/reporting/encryption/encryption_module_interface.{h,cc}`:
//!   [`encryption_module_interface`]
//! - `components/unexportable_keys/background_task.h`: [`background_task`]
//! - `components/unexportable_keys/background_task_impl.h`: [`background_task_impl`]
//! - `components/unexportable_keys/background_task_origin.{h,cc}`:
//!   [`background_task_origin`]
//! - `components/unexportable_keys/features.{h,cc}`: [`unexportable_keys_features`]
//! - `components/affiliations/core/browser/domain_matching/domain_relation_checker.{h,cc}`:
//!   [`domain_relation_checker`]
//! - `components/language/core/browser/ulp_metrics_logger.{h,cc}`:
//!   [`ulp_metrics_logger`]
//! - `components/private_verification_tokens/common/private_verification_tokens_parameters.{h,cc}`:
//!   [`private_verification_tokens_parameters`]
//! - `components/private_verification_tokens/common/private_verification_tokens_public_key.{h,cc}`:
//!   [`private_verification_tokens_public_key`]
//! - `components/private_verification_tokens/common/private_verification_tokens_token.{h,cc}`:
//!   [`private_verification_tokens_token`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! The mojo wire format of `skills::mojom::Skill` is not ported: the generated
//! bindings are in no crate. The readers and writers are the traits
//! [`skills_mojom_traits::SkillDataView`] and [`skills_mojom_traits::TopicInfoDataView`].
//! The mojom enums are written by hand in [`skills_metrics::mojom`].
//! `base::i18n::LanguageTag` and `skills::proto::TopicInfo` are in no crate;
//! [`ulp_metrics_logger::LanguageTag`] and [`skills_mojom_traits::TopicInfo`]
//! stand in for them.
//!
//! ## Tests not ported
//!
//! - `skills_metrics_unittest.cc`: `CheckEntryPointVariantNames` and
//!   `CheckSkillsManagementPageVariants` read
//!   `tools/metrics/histograms/metadata/skills/histograms.xml`, which is not in
//!   the source tree.
//! - `skills_mojom_traits_unittest.cc`: the six tests use mojo `Deserialize`.
//!   They run against the readers with [`skills_mojom_traits::SerializedSkill`]
//!   in place of the mojo message, so the mojo round trip itself is not tested.
//!
//! Every other `TEST` and `TEST_P` of the unit tests in the slice is ported,
//! with the same inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - Callbacks are boxed `FnOnce` closures. A callback that runs later holds a
//!   `Weak` reference to its owner, as the C++ weak pointers do.
//! - The objects are single-threaded, and use `Rc` where the C++ shares
//!   refcounted objects across threads.
//! - Global state is passed in: the [`FeatureList`] of `base::FeatureList`,
//!   the [`Clock`] of `base::Time::Now` and `base::TimeTicks::Now`, and the
//!   [`Histograms`] that the `UmaHistogram*` macros record into.
//! - `crypto::hash::Sha256` takes the `Primitives` of `crypto_s1`.
//! - `DomainRelationChecker` takes its IDNA and public suffix list as `Rc`s, and
//!   posts its results to a [`TaskQueue`].
//! - `CreateUnknownErrorStatusOr` returns the `Status` itself, not a
//!   `base::unexpected<Status>`. `ErrorStatus::new` panics on an OK status, as
//!   the C++ `CHECK` does.
//! - `ULPMetricsLogger` takes the language tag parser as a closure, since
//!   `base::i18n::LanguageTag` is not ported.
//! - `UnexportableKeyDeletion` and `EnableUnexportableKeysSparePool` use their
//!   Linux defaults, which are disabled. The C++ enables the former on Mac and
//!   the latter on Windows.

pub mod background_task;
pub mod background_task_impl;
pub mod background_task_origin;
pub mod domain_relation_checker;
pub mod encrypted_reporting_json_keys;
pub mod encryption_module_interface;
pub mod private_verification_tokens_parameters;
pub mod private_verification_tokens_public_key;
pub mod private_verification_tokens_token;
pub mod skills_metrics;
pub mod skills_mojom_traits;
pub mod statusor;
pub mod ulp_metrics_logger;
pub mod unexportable_keys_features;

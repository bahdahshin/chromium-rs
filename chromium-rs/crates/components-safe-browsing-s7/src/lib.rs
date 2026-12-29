// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the histogram recording of two Chromium files:
//!
//! - `components/safe_browsing/core/browser/password_protection/metrics_util.h`
//! - `components/safe_browsing/core/browser/password_protection/metrics_util.cc`
//! - `components/trusted_vault/trusted_vault_histograms.h`
//! - `components/trusted_vault/trusted_vault_histograms.cc`
//!
//! The modules [`metrics_util`] and [`trusted_vault_histograms`] hold the two
//! file pairs. The module [`histograms`] holds the histogram sink.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `safe_browsing::LogNumberOfVerdictMigrated` and `safe_browsing::LogReferrerChainSize`
//!   are declared in `metrics_util.h`, but their definitions are in no file of the
//!   source tree. They are not ported.
//! - `safe_browsing::kSyncPasswordChromeSettingsHistogram` is declared in
//!   `metrics_util.h`, but it is defined in no file of the source tree. It is not
//!   ported.
//! - The `LocalRecoveryFactorType::kICloudKeychain` value is compiled only on
//!   macOS, and so is its case in `GetLocalRecoveryFactorNameForUma`.
//!   `GetLocalRecoveryFactorNameForUma` has only the `PhysicalDevice` case here.
//!   The Rust `LocalRecoveryFactorType` in `components-metrics-s4` has only
//!   that value.
//!
//! ## Tests not ported
//!
//! The two C++ files have no unit tests. The tests in this crate use expected
//! values that were derived by reading the C++ code.
//!
//! ## Differences from the C++
//!
//! - The C++ `UMA_HISTOGRAM_*` macros record into a process-wide sink. Here the
//!   samples go to the [`histograms::histograms`] of the current thread.
//!   Booleans are recorded as 0 or 1, enums as their numeric value, and times in
//!   milliseconds. The histogram bucket bounds of the C++ macros, such as
//!   `(kMaxValue + 1)`, are not kept. Each sample is recorded as it is.
//! - `base::TimeTicks::Now()` is not available as a global in this port. The
//!   functions that read it take the current time as a parameter named `now`.
//! - The C++ takes a `ReusedPasswordAccountType` by value. Here it is taken by
//!   reference, because the protocol message is not `Copy`.
//! - The C++ `RecordTrustedVaultDownloadKeysStatus` has two overloads. The one
//!   without a factor type and domain is
//!   [`trusted_vault_histograms::record_trusted_vault_download_keys_status_default`].
//! - Enum values are Rust names in CamelCase. The numeric values are the same.
//!   The `kMaxValue` constants are `MAX_VALUE` associated constants.
//! - `GetLocalRecoveryFactorNameForUma` and `GetSecurityDomainNameForUma` return
//!   `&'static str` instead of `std::string`.
//! - The `NOTREACHED()` branches are `unreachable!` and panic. The `CHECK` calls
//!   are `assert!`, and the `DCHECK` calls are `debug_assert!`.

pub mod histograms;
pub mod metrics_util;
pub mod trusted_vault_histograms;

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Part of `net/extras/sqlite/sqlite_persistent_cookie_store.h` and `.cc`.
//!
//! Only the helpers that do not need the store are ported here: the NetLog
//! parameters of a keyed load, and the two problem histograms with their
//! enums. The store itself is not ported. It needs `CanonicalCookie`,
//! `CookieMonster::PersistentCookieStore`, the cookie constants and `sql::Database`,
//! none of which is in a crate yet. See the crate documentation.

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_sensitive, NetLogCaptureMode};

/// `CookieKeyedLoadNetLogParams`. The key is logged only when the capture mode
/// includes sensitive data.
pub fn cookie_keyed_load_net_log_params(key: &str, capture_mode: NetLogCaptureMode) -> Dict {
    let mut dict = Dict::new();
    if !net_log_capture_includes_sensitive(capture_mode) {
        return dict;
    }
    dict.insert("key".to_string(), Value::String(key.to_string()));
    dict
}

/// The problems when loading cookies, for the `Cookie.LoadProblem` histogram.
/// Their values must not change, and new ones go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookieLoadProblem {
    /// Entry decryption failed.
    DecryptFailed = 0,
    // Value 1 was `COOKIE_LOAD_PROBLEM_DECRYPT_TIMEOUT`, deprecated in 03/2021.
    /// Cookie canonical form check failed.
    NotCanonical = 2,
    /// Could not open or initialize the database.
    OpenDb = 3,
    /// Attempt to delete broken (and related) rows failed.
    RecoveryFailed = 4,
    /// Attempt to delete cookies with matching top_frame_site_keys failed.
    DeleteCookiePartitionFailed = 5,
    /// Hash verification of an encrypted value failed.
    HashFailed = 6,
    /// The cookie was encrypted, but no crypto delegate was passed.
    NoCrypto = 7,
    /// The cookie had values in both the plaintext and encrypted fields.
    ValuesExistInBothEncryptedAndPlaintext = 8,
}

impl CookieLoadProblem {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ValuesExistInBothEncryptedAndPlaintext;
}

/// The problems when committing cookies, for the `Cookie.CommitProblem`
/// histogram. Their values must not change, and new ones go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookieCommitProblem {
    /// Entry encryption failed.
    EncryptFailed = 0,
    /// Adding a cookie to the database failed.
    Add = 1,
    /// Updating the access time of a cookie failed.
    UpdateAccess = 2,
    /// Deleting a cookie failed.
    Delete = 3,
    /// Committing the transaction failed.
    TransactionCommit = 4,
}

impl CookieCommitProblem {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TransactionCommit;
}

/// `RecordCookieLoadProblem`: records `event` in `Cookie.LoadProblem`.
pub fn record_cookie_load_problem(histograms: &Histograms, event: CookieLoadProblem) {
    histograms.record("Cookie.LoadProblem", event as i64);
}

/// `RecordCookieCommitProblem`: records `event` in `Cookie.CommitProblem`.
pub fn record_cookie_commit_problem(histograms: &Histograms, event: CookieCommitProblem) {
    histograms.record("Cookie.CommitProblem", event as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_load_params_hide_the_key_without_sensitive_capture() {
        assert!(cookie_keyed_load_net_log_params("a.test", NetLogCaptureMode::Default).is_empty());
        assert!(
            cookie_keyed_load_net_log_params("a.test", NetLogCaptureMode::HeavilyRedacted)
                .is_empty()
        );
        let params =
            cookie_keyed_load_net_log_params("a.test", NetLogCaptureMode::IncludeSensitive);
        assert_eq!(
            params.get("key"),
            Some(&Value::String("a.test".to_string()))
        );
    }

    #[test]
    fn problem_values_are_the_histogram_values() {
        assert_eq!(CookieLoadProblem::DecryptFailed as i64, 0);
        assert_eq!(CookieLoadProblem::NotCanonical as i64, 2);
        assert_eq!(CookieLoadProblem::MAX_VALUE as i64, 8);
        assert_eq!(CookieCommitProblem::EncryptFailed as i64, 0);
        assert_eq!(CookieCommitProblem::MAX_VALUE as i64, 4);
    }

    #[test]
    fn problems_are_recorded_in_their_histograms() {
        let histograms = Histograms::default();
        record_cookie_load_problem(&histograms, CookieLoadProblem::HashFailed);
        record_cookie_commit_problem(&histograms, CookieCommitProblem::Delete);
        assert_eq!(histograms.samples("Cookie.LoadProblem"), vec![6]);
        assert_eq!(histograms.samples("Cookie.CommitProblem"), vec![3]);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_reuse_detector.{h,cc}`.

use components_password_manager_s2::browser::password_hash_data::PasswordHashData;
use components_password_manager_s3::password_reuse_detector_consumer::PasswordReuseDetectorConsumer;
use components_password_manager_s4::browser::password_form::Store;
use components_password_manager_s4::browser::password_store::password_store_change::PasswordStoreChangeList;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use url_s2::gurl::GURL;

/// `kMinPasswordLengthToCheck`. Minimum number of characters in a password for
/// finding it as password reuse. It does not make sense to consider short
/// strings for password reuse, since it is quite likely that they are parts of
/// common words.
pub const MIN_PASSWORD_LENGTH_TO_CHECK: usize = 4;

/// `ReverseStringLess`: the comparator of reversed strings. Its `operator()` is
/// defined in a `.cc` file that is not in this slice, so only the type is here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReverseStringLess;

/// `MatchingReusedCredential`. The signon_realm and username that a compromised
/// saved password is saved on or with.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MatchingReusedCredential {
    pub signon_realm: String,
    pub url: GURL,
    /// UTF-16 text, as `std::u16string`.
    pub username: Vec<u16>,
    /// The store in which those credentials are stored.
    pub in_store: Store,
}

impl MatchingReusedCredential {
    /// `MatchingReusedCredential(std::string, GURL, std::u16string, Store)`. The
    /// store defaults to `Store::NOT_SET`, as in the C++ default argument.
    pub fn new(signon_realm: String, url: GURL, username: Vec<u16>, in_store: Store) -> Self {
        Self {
            signon_realm,
            url,
            username,
            in_store,
        }
    }

    /// `MatchingReusedCredential(const StoredCredential&)`.
    pub fn from_stored_credential(cred: &StoredCredential) -> Self {
        Self::new(
            cred.signon_realm.clone(),
            cred.url.clone(),
            cred.username_value.clone(),
            cred.in_store,
        )
    }
}

/// `PasswordReuseDetector`. A per-profile class that detects password reuse,
/// that is, that the user input on some site contains the password saved on
/// another site. It receives saved passwords through the
/// `PasswordStoreConsumer` interface, keeps them in memory, and `check_reuse`
/// finds a password reuse.
pub trait PasswordReuseDetector {
    fn on_get_password_store_results(&mut self, results: Vec<StoredCredential>);

    fn on_logins_changed(&mut self, changes: &PasswordStoreChangeList);

    fn on_logins_retained(
        &mut self,
        password_store_type: Store,
        retained_credentials: &[StoredCredential],
    );

    /// Clears all the cached passwords which are stored on the account store.
    fn clear_cached_account_store_passwords(&mut self);

    /// Checks that some suffix of `input` equals a password saved on another
    /// registry controlled domain than `domain`, or a sync password. If such a
    /// suffix is found, `consumer.on_reuse_check_done()` is called on the same
    /// thread on which this method is called.
    fn check_reuse(
        &mut self,
        input: &[u16],
        domain: &str,
        consumer: &mut dyn PasswordReuseDetectorConsumer<MatchingReusedCredential>,
    );

    /// Stores a list of `PasswordHashData` for Gaia password reuse checking.
    fn use_gaia_password_hash(&mut self, password_hash_data_list: Option<Vec<PasswordHashData>>);

    /// Stores a list of `PasswordHashData` for enterprise password reuse checking.
    fn use_non_gaia_enterprise_password_hash(
        &mut self,
        password_hash_data_list: Option<Vec<PasswordHashData>>,
    );

    /// Stores the enterprise login URLs and the change password URL. These URLs
    /// are skipped in enterprise password reuse checking.
    fn use_enterprise_password_urls(
        &mut self,
        enterprise_login_urls: Option<Vec<GURL>>,
        enterprise_change_password_url: Option<GURL>,
    );

    fn clear_gaia_password_hash(&mut self, username: &str);

    fn clear_all_gaia_password_hash(&mut self);

    fn clear_all_enterprise_password_hash(&mut self);

    fn clear_all_non_gmail_password_hash(&mut self);
}

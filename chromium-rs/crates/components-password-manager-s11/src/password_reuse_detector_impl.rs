// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_reuse_detector_impl.h`
//! and `.cc`.
//!
//! The C++ class is used on one sequence, so it is not `Send`. The
//! `SEQUENCE_CHECKER` checks are not ported.
//!
//! The C++ constructor takes the salt from `CreateRandomSalt()` and the hash
//! functions read the process-wide primitives. Here the caller passes the
//! primitives, the random source, the Gaia origin check and the public suffix
//! list that the registry lookups use.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use components_password_manager_s2::browser::password_hash_data::{
    are_usernames_same, calculate_password_hash, canonicalize_username, create_random_salt,
    PasswordHashData,
};
use components_password_manager_s3::password_reuse_detector_consumer::PasswordReuseDetectorConsumer;
use components_password_manager_s4::browser::password_form::Store;
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, PasswordStoreChangeList,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_password_manager_s6::password_reuse_detector::{
    MatchingReusedCredential, PasswordReuseDetector, MIN_PASSWORD_LENGTH_TO_CHECK,
};
use components_password_manager_s6::psl_matching_helper::get_registry_controlled_domain;
use crypto_s1::primitives::Primitives;
use net_base_s1::registry_controlled_domain::SuffixSet;
use third_party_api::crypto::SecureRandom;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// The key of the map of saved passwords. `ReverseStringLess` compares the
/// strings from their last code unit to their first, so that the suffixes of an
/// input are found by a search. The C++ comparator is
/// `std::lexicographical_compare` over reverse iterators, and [`Ord`] here does
/// the same.
#[derive(Clone, Debug)]
pub struct ReversedKey(Vec<u16>);

impl PartialEq for ReversedKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ReversedKey {}

impl PartialOrd for ReversedKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ReversedKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }
}

/// The `ReverseStringLess` of the C++ `operator()`: true if `lhs` is less than
/// `rhs` when both are compared from their last code unit. The type
/// `ReverseStringLess` is in the `components-password-manager-s6` crate.
pub fn reverse_string_less(lhs: &[u16], rhs: &[u16]) -> bool {
    lhs.iter().rev().lt(rhs.iter().rev())
}

/// The credentials that have one password and their password length.
#[derive(Clone, Debug, Default)]
struct PasswordLengthAndMatchingCredentials {
    password_length: usize,
    matching_credentials: BTreeSet<MatchingReusedCredential>,
}

/// `IsSuffix`: true if `suffix_candidate` is a suffix of `str`.
fn is_suffix(str: &[u16], suffix_candidate: &[u16]) -> bool {
    str.len() >= suffix_candidate.len() && str.ends_with(suffix_candidate)
}

/// `FindPasswordReuse`: the password of `password_hash_list` that is a suffix of
/// `input` and is the longest. Only the first match of each length is kept.
fn find_password_reuse(
    primitives: &dyn Primitives,
    input: &[u16],
    password_hash_list: &[PasswordHashData],
) -> Option<PasswordHashData> {
    let mut longest_match: Option<&PasswordHashData> = None;
    let mut longest_match_size = 0;
    for hash_data in password_hash_list {
        if input.len() < hash_data.length {
            continue;
        }
        let offset = input.len() - hash_data.length;
        let reuse_candidate = &input[offset..];
        // It is possible that input matches multiple passwords in the list, only
        // the first match is returned.
        if calculate_password_hash(primitives, reuse_candidate, &hash_data.salt) == hash_data.hash
            && hash_data.length > longest_match_size
        {
            longest_match_size = hash_data.length;
            longest_match = Some(hash_data);
        }
    }
    longest_match.cloned()
}

/// `GetRegistryControlledDomain` of a URL, with the default URL functions.
fn registry_controlled_domain_of(graph: &dyn SuffixSet, url: &GURL) -> String {
    get_registry_controlled_domain(&Url::default(), graph, url)
}

/// `IsAuthorizedReuse`: true if one of `credentials` is on the registry
/// controlled domain of `active_url_string`, or, for an address without a
/// registry controlled domain, on the same host.
fn is_authorized_reuse(
    graph: &dyn SuffixSet,
    active_url_string: &str,
    credentials: &BTreeSet<MatchingReusedCredential>,
) -> bool {
    let active_url = gurl(active_url_string);
    let active_registry_controlled_domain = registry_controlled_domain_of(graph, &active_url);

    // For IP addresses and single-label intranet hosts, the registry-controlled
    // domain is empty. In this case, the exact hosts are compared, so that
    // distinct IP addresses or intranet sites do not match each other as
    // authorized domain exceptions.
    if active_registry_controlled_domain.is_empty() {
        let active_host = active_url.host();
        credentials.iter().any(|credential| {
            registry_controlled_domain_of(graph, &credential.url).is_empty()
                && credential.url.host() == active_host
        })
    } else {
        // For standard domains, a credential that matches the registry-controlled
        // domain of the active page authorizes the reuse.
        credentials.iter().any(|credential| {
            registry_controlled_domain_of(graph, &credential.url)
                == active_registry_controlled_domain
        })
    }
}

/// `std::erase_if` on a set.
fn erase_if_set<T: Ord + Clone>(set: &mut BTreeSet<T>, remove: impl Fn(&T) -> bool) {
    let to_remove: Vec<T> = set.iter().filter(|item| remove(item)).cloned().collect();
    for item in &to_remove {
        set.remove(item);
    }
}

/// Detects password reuse: the user input on a site that contains a password
/// saved on another site, or a Gaia or enterprise password. Port of
/// `password_manager::PasswordReuseDetectorImpl`.
pub struct PasswordReuseDetectorImpl {
    primitives: Rc<dyn Primitives>,
    /// `HasGaiaSchemeHostPort`: true if the URL has the scheme, host and port
    /// of the Gaia origin. The caller supplies it, with the Gaia URL environment.
    is_gaia_origin: Box<dyn Fn(&GURL) -> bool>,
    graph: Rc<dyn SuffixSet>,
    /// Salt used for hashing passwords in
    /// `password_hashes_with_matching_reused_credentials`.
    salt: Vec<u8>,
    /// Contains all passwords, keyed by the password, in the order of the
    /// reversed strings. A value is the set of credentials that the password is
    /// saved on.
    passwords_with_matching_reused_credentials:
        BTreeMap<ReversedKey, BTreeSet<MatchingReusedCredential>>,
    /// Key: the hash of a password. Value: the reused credentials of this
    /// password and its length. It is used to check the hashed suffixes of an
    /// input in an efficient manner.
    password_hashes_with_matching_reused_credentials:
        HashMap<u64, PasswordLengthAndMatchingCredentials>,
    gaia_password_hash_data_list: Option<Vec<PasswordHashData>>,
    enterprise_password_hash_data_list: Option<Vec<PasswordHashData>>,
    enterprise_password_urls: Option<Vec<GURL>>,
}

impl PasswordReuseDetectorImpl {
    /// The constructor. `rng` makes the salt, which is kept for the lifetime of
    /// the detector. `is_gaia_origin` is the C++ `gaia::HasGaiaSchemeHostPort`,
    /// which the caller builds from its Gaia URL environment.
    pub fn new(
        primitives: Rc<dyn Primitives>,
        rng: &dyn SecureRandom,
        is_gaia_origin: Box<dyn Fn(&GURL) -> bool>,
        graph: Rc<dyn SuffixSet>,
    ) -> Self {
        Self {
            primitives,
            is_gaia_origin,
            graph,
            salt: create_random_salt(rng),
            passwords_with_matching_reused_credentials: BTreeMap::new(),
            password_hashes_with_matching_reused_credentials: HashMap::new(),
            gaia_password_hash_data_list: None,
            enterprise_password_hash_data_list: None,
            enterprise_password_urls: None,
        }
    }

    /// `AddPassword`: adds the password of `cred` to the saved passwords. A
    /// password shorter than [`MIN_PASSWORD_LENGTH_TO_CHECK`] is not added.
    fn add_password(&mut self, cred: &StoredCredential) {
        if cred.password_value.size() < MIN_PASSWORD_LENGTH_TO_CHECK {
            return;
        }
        let secret = cred.password_value.secure_value();
        let password_hash =
            calculate_password_hash(&*self.primitives, secret.as_slice(), &self.salt);
        let entry = self
            .password_hashes_with_matching_reused_credentials
            .entry(password_hash)
            .or_default();
        entry
            .matching_credentials
            .insert(MatchingReusedCredential::from_stored_credential(cred));
        entry.password_length = cred.password_value.size();
    }

    /// `RemovePassword`: removes the credential of `cred` from the saved
    /// passwords. Other credentials with the same password stay.
    fn remove_password(&mut self, cred: &StoredCredential) {
        if cred.password_value.size() < MIN_PASSWORD_LENGTH_TO_CHECK {
            return;
        }
        let credential_criteria = MatchingReusedCredential::from_stored_credential(cred);

        // Remove only the password for the specific domain and username. The
        // passwords with no credential left are removed from the map.
        self.passwords_with_matching_reused_credentials.retain(
            |_, stored_credentials_for_password_value| {
                stored_credentials_for_password_value.remove(&credential_criteria);
                !stored_credentials_for_password_value.is_empty()
            },
        );

        let secret = cred.password_value.secure_value();
        let password_hash =
            calculate_password_hash(&*self.primitives, secret.as_slice(), &self.salt);
        let now_empty = match self
            .password_hashes_with_matching_reused_credentials
            .get_mut(&password_hash)
        {
            None => return,
            Some(entry) => {
                entry.matching_credentials.remove(&credential_criteria);
                entry.matching_credentials.is_empty()
            }
        };
        if now_empty {
            self.password_hashes_with_matching_reused_credentials
                .remove(&password_hash);
        }
    }

    /// `RemoveAllLoginsByStoreType`: removes every credential that comes from
    /// `store_type`, and the passwords that have no credential left.
    fn remove_all_logins_by_store_type(&mut self, store_type: Store) {
        self.passwords_with_matching_reused_credentials
            .retain(|_, credentials| {
                erase_if_set(credentials, |matched| matched.in_store == store_type);
                !credentials.is_empty()
            });
        self.password_hashes_with_matching_reused_credentials
            .retain(|_, entry| {
                erase_if_set(&mut entry.matching_credentials, |matched| {
                    matched.in_store == store_type
                });
                !entry.matching_credentials.is_empty()
            });
    }

    /// `CheckGaiaPasswordReuse`: the Gaia password that `input` ends with, unless
    /// `domain` is the Gaia origin.
    fn check_gaia_password_reuse(&self, input: &[u16], domain: &str) -> Option<PasswordHashData> {
        let list = match &self.gaia_password_hash_data_list {
            Some(list) if !list.is_empty() => list,
            _ => return None,
        };
        // Skips password reuse check if `domain` matches Gaia origin.
        if (self.is_gaia_origin)(&gurl(domain)) {
            return None;
        }
        find_password_reuse(&*self.primitives, input, list)
    }

    /// `CheckNonGaiaEnterprisePasswordReuse`: the enterprise password that `input`
    /// ends with, unless `domain` is an enterprise login or change password URL.
    fn check_non_gaia_enterprise_password_reuse(
        &self,
        input: &[u16],
        domain: &str,
    ) -> Option<PasswordHashData> {
        let list = match &self.enterprise_password_hash_data_list {
            Some(list) if !list.is_empty() => list,
            _ => return None,
        };
        // Skips password reuse check if `domain` matches an enterprise login URL
        // or the enterprise change password URL.
        let page_url = gurl(domain);
        if let Some(urls) = &self.enterprise_password_urls {
            if components_safe_browsing_s3::safe_browsing_prefs::matches_url_list(&page_url, urls) {
                return None;
            }
        }
        find_password_reuse(&*self.primitives, input, list)
    }

    /// `CheckSavedPasswordReuseBasedOnHash`. Returns the hash and the length of
    /// the longest reused saved password, and the credentials of all reused
    /// passwords. The credentials are in the order of their set.
    ///
    /// # Panics
    ///
    /// Panics if a password in the hash map has no credential. The C++ `CHECK`
    /// does the same.
    fn check_saved_password_reuse_based_on_hash(
        &self,
        input: &[u16],
        domain: &str,
    ) -> (u64, usize, Vec<MatchingReusedCredential>) {
        // The longest password match is kept for metrics.
        let mut longest_match_len = 0;
        // Hash of the longest reused password.
        let mut reused_saved_password_hash = 0;
        // Collection of all credentials for which password reuse is detected.
        let mut matching_reused_credentials_set = BTreeSet::new();

        // All possible password lengths.
        let pwd_lengths: BTreeSet<usize> = self
            .password_hashes_with_matching_reused_credentials
            .values()
            .map(|entry| entry.password_length)
            .collect();

        // Goes over all possible password lengths and checks input suffix of that
        // length against known password hashes.
        for len in pwd_lengths {
            if input.len() < len {
                continue;
            }
            let reuse_candidate = &input[input.len() - len..];
            let input_hash =
                calculate_password_hash(&*self.primitives, reuse_candidate, &self.salt);
            let Some(entry) = self
                .password_hashes_with_matching_reused_credentials
                .get(&input_hash)
            else {
                continue;
            };
            let credentials = &entry.matching_credentials;
            assert!(
                !credentials.is_empty(),
                "a saved password has no credential"
            );
            if is_authorized_reuse(&*self.graph, domain, credentials) {
                continue;
            }
            matching_reused_credentials_set.extend(credentials.iter().cloned());
            if len > longest_match_len {
                longest_match_len = len;
                reused_saved_password_hash = input_hash;
            }
        }

        (
            reused_saved_password_hash,
            longest_match_len,
            matching_reused_credentials_set.into_iter().collect(),
        )
    }

    /// `FindFirstSavedPassword`: the key of the longest saved password that is a
    /// suffix of `input`, or `None`. The keys are in the order of
    /// [`ReversedKey`].
    pub fn find_first_saved_password(&self, input: &[u16]) -> Option<ReversedKey> {
        if self.passwords_with_matching_reused_credentials.is_empty() {
            return None;
        }
        let input_key = ReversedKey(input.to_vec());
        // The first key that is equal to or bigger than `input`.
        let it = self
            .passwords_with_matching_reused_credentials
            .range(input_key.clone()..)
            .next()
            .map(|(key, _)| key.clone());
        if let Some(key) = &it {
            if key.0 == input {
                // If the key is equal then a saved password is found.
                return it;
            }
        }
        // Otherwise the previous key is a candidate for password reuse.
        self.find_next_saved_password(input, it.as_ref())
    }

    /// `FindNextSavedPassword`: the key before `it` that is a suffix of `input`,
    /// or `None`. `None` as `it` is the end of the map.
    pub fn find_next_saved_password(
        &self,
        input: &[u16],
        it: Option<&ReversedKey>,
    ) -> Option<ReversedKey> {
        let previous = match it {
            Some(key) => self
                .passwords_with_matching_reused_credentials
                .range(..key.clone())
                .next_back()
                .map(|(key, _)| key.clone()),
            None => self
                .passwords_with_matching_reused_credentials
                .keys()
                .next_back()
                .cloned(),
        };
        previous.filter(|key| is_suffix(input, &key.0))
    }

    /// `SavedPasswordsCount`: the number of saved credentials, where a password
    /// that is saved on several sites counts once for each site.
    fn saved_passwords_count(&self) -> usize {
        self.password_hashes_with_matching_reused_credentials
            .values()
            .map(|entry| entry.matching_credentials.len())
            .sum()
    }
}

impl PasswordReuseDetector for PasswordReuseDetectorImpl {
    fn on_get_password_store_results(&mut self, results: Vec<StoredCredential>) {
        for cred in &results {
            self.add_password(cred);
        }
    }

    fn on_logins_changed(&mut self, changes: &PasswordStoreChangeList) {
        for change in changes {
            if change.change_type() == ChangeType::Add || change.change_type() == ChangeType::Update
            {
                self.add_password(change.credential());
            }
            if change.change_type() == ChangeType::Remove {
                self.remove_password(change.credential());
            }
        }
    }

    fn on_logins_retained(
        &mut self,
        password_store_type: Store,
        retained_credentials: &[StoredCredential],
    ) {
        self.remove_all_logins_by_store_type(password_store_type);
        // The retained credentials contain the blocklisted entries too. They have
        // no password value, so `add_password` skips them.
        for cred in retained_credentials {
            self.add_password(cred);
        }
    }

    fn clear_cached_account_store_passwords(&mut self) {
        self.remove_all_logins_by_store_type(Store::ACCOUNT_STORE);
    }

    fn check_reuse(
        &mut self,
        input: &[u16],
        domain: &str,
        consumer: &mut dyn PasswordReuseDetectorConsumer<MatchingReusedCredential>,
    ) {
        if input.len() < MIN_PASSWORD_LENGTH_TO_CHECK {
            consumer.on_reuse_check_done(
                false,
                0,
                None,
                &[],
                self.saved_passwords_count() as i32,
                "",
                0,
            );
            return;
        }

        let mut reused_gaia_password_hash = self.check_gaia_password_reuse(input, domain);
        let gaia_reused_password_length = reused_gaia_password_hash
            .as_ref()
            .map_or(0, |hash| hash.length);

        let mut reused_enterprise_password_hash =
            self.check_non_gaia_enterprise_password_reuse(input, domain);
        let enterprise_reused_password_length = reused_enterprise_password_hash
            .as_ref()
            .map_or(0, |hash| hash.length);

        let (saved_hash, saved_length, matching_reused_credentials) =
            self.check_saved_password_reuse_based_on_hash(input, domain);

        let max_reused_password_length = saved_length
            .max(gaia_reused_password_length)
            .max(enterprise_reused_password_length);
        if max_reused_password_length == 0 {
            consumer.on_reuse_check_done(
                false,
                0,
                None,
                &[],
                self.saved_passwords_count() as i32,
                "",
                0,
            );
            return;
        }

        let mut reused_password_hash = saved_hash;
        let mut reused_protected_password_hash = None;
        if gaia_reused_password_length > enterprise_reused_password_length {
            if let Some(hash) = reused_gaia_password_hash.take() {
                reused_password_hash = hash.hash;
                reused_protected_password_hash = Some(hash);
            }
        } else if enterprise_reused_password_length != 0 {
            if let Some(hash) = reused_enterprise_password_hash.take() {
                reused_password_hash = hash.hash;
                reused_protected_password_hash = Some(hash);
            }
        }

        consumer.on_reuse_check_done(
            true,
            max_reused_password_length,
            reused_protected_password_hash,
            &matching_reused_credentials,
            self.saved_passwords_count() as i32,
            domain,
            reused_password_hash,
        );
    }

    fn use_gaia_password_hash(&mut self, password_hash_data_list: Option<Vec<PasswordHashData>>) {
        self.gaia_password_hash_data_list = password_hash_data_list;
    }

    fn use_non_gaia_enterprise_password_hash(
        &mut self,
        password_hash_data_list: Option<Vec<PasswordHashData>>,
    ) {
        self.enterprise_password_hash_data_list = password_hash_data_list;
    }

    fn use_enterprise_password_urls(
        &mut self,
        enterprise_login_urls: Option<Vec<GURL>>,
        enterprise_change_password_url: Option<GURL>,
    ) {
        self.enterprise_password_urls = enterprise_login_urls;
        let Some(change_password_url) = enterprise_change_password_url else {
            return;
        };
        if !change_password_url.is_valid() {
            return;
        }
        self.enterprise_password_urls
            .get_or_insert_with(Vec::new)
            .push(change_password_url);
    }

    fn clear_gaia_password_hash(&mut self, username: &str) {
        if let Some(list) = &mut self.gaia_password_hash_data_list {
            list.retain(|data| {
                !are_usernames_same(username, true, &data.username, data.is_gaia_password)
            });
        }
    }

    fn clear_all_gaia_password_hash(&mut self) {
        self.gaia_password_hash_data_list = None;
    }

    fn clear_all_enterprise_password_hash(&mut self) {
        self.enterprise_password_hash_data_list = None;
    }

    fn clear_all_non_gmail_password_hash(&mut self) {
        if let Some(list) = &mut self.gaia_password_hash_data_list {
            list.retain(|data| {
                let email = canonicalize_username(&data.username, data.is_gaia_password);
                email.contains("@gmail.com")
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::{Rc, Weak};

    use components_password_manager_s1::browser::password_string::PasswordString;
    use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
    use components_password_manager_s4::browser::password_store::password_store_change::PasswordStoreChange;
    use crypto_s1::reference::ReferencePrimitives;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::gurl;

    use super::*;

    /// A fixed salt source, so that the tests are repeatable.
    struct FixedRandom;

    impl SecureRandom for FixedRandom {
        fn fill(&self, out: &mut [u8]) {
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = i as u8;
            }
        }
    }

    /// The Gaia origin of the tests, as `HasGaiaSchemeHostPort` answers it for
    /// the default Gaia URLs.
    fn is_gaia_origin(url: &GURL) -> bool {
        url.spec() == b"https://accounts.google.com/"
    }

    /// The suffix list of the tests: `com` is public, and `appspot.com` is a
    /// private registry.
    fn graph() -> Rc<dyn SuffixSet> {
        Rc::new(RuleList::new(&["com"], &["appspot.com"]))
    }

    fn new_detector() -> PasswordReuseDetectorImpl {
        PasswordReuseDetectorImpl::new(
            Rc::new(ReferencePrimitives),
            &FixedRandom,
            Box::new(is_gaia_origin),
            graph(),
        )
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `TestData`: the domains are comma separated.
    struct TestData {
        domains: &'static str,
        username: &'static str,
        password: &'static str,
        store: Store,
    }

    fn td(domains: &'static str, username: &'static str, password: &'static str) -> TestData {
        TestData {
            domains,
            username,
            password,
            store: Store::PROFILE_STORE,
        }
    }

    fn profile_passwords() -> Vec<TestData> {
        vec![
            td("https://accounts.google.com", "gUsername", "saved_password"),
            td("https://facebook.com", "fbUsername", "123456789"),
            td("https://a.appspot.com", "appspotUsername", "abcdefghi"),
            td("https://twitter.com", "twitterUsername", "short"),
            td("https://example1.com", "example1Username", "secretword"),
            td("https://example2.com", "example2Username", "secretword"),
            td("https://example3.com", "example3Username", "123"),
        ]
    }

    fn account_passwords() -> Vec<TestData> {
        vec![
            TestData {
                store: Store::ACCOUNT_STORE,
                ..td(
                    "https://example4.com",
                    "example4Username",
                    "secretAccountPass1",
                )
            },
            TestData {
                store: Store::ACCOUNT_STORE,
                ..td(
                    "https://example5.com",
                    "example5Username",
                    "secretAccountPass2",
                )
            },
            TestData {
                store: Store::ACCOUNT_STORE,
                ..td("https://example2.com", "example2Username", "secretword")
            },
        ]
    }

    fn form(domain: &str, username: &str, password: &str, store: Store) -> StoredCredential {
        StoredCredential {
            signon_realm: domain.to_owned(),
            url: gurl(domain),
            password_value: PasswordString::new(utf16(password)),
            username_value: utf16(username),
            in_store: store,
            ..StoredCredential::default()
        }
    }

    /// `GetForms`: one credential for each domain of each entry.
    fn get_forms(test_data: &[TestData]) -> Vec<StoredCredential> {
        let mut result = Vec::new();
        for data in test_data {
            for domain in data.domains.split(',').map(str::trim) {
                result.push(form(domain, data.username, data.password, data.store));
            }
        }
        result
    }

    fn change_list(change_type: ChangeType, creds: &[StoredCredential]) -> PasswordStoreChangeList {
        creds
            .iter()
            .map(|cred| PasswordStoreChange::new(change_type, clone_stored_credential(cred)))
            .collect()
    }

    fn prepare_gaia_password_data(passwords: &[&str]) -> Vec<PasswordHashData> {
        passwords
            .iter()
            .map(|password| {
                // The C++ constructor defaults `is_gaia_password` to true.
                PasswordHashData::new(
                    format!("username_{password}"),
                    &utf16(password),
                    true,
                    true,
                    &ReferencePrimitives,
                    &FixedRandom,
                )
            })
            .collect()
    }

    fn prepare_enterprise_password_data(passwords: &[&str]) -> Vec<PasswordHashData> {
        passwords
            .iter()
            .map(|password| {
                PasswordHashData::new(
                    format!("enterpriseUsername_{password}"),
                    &utf16(password),
                    false,
                    true,
                    &ReferencePrimitives,
                    &FixedRandom,
                )
            })
            .collect()
    }

    fn configure_enterprise_password_protection(detector: &mut PasswordReuseDetectorImpl) {
        detector.use_enterprise_password_urls(
            Some(vec![gurl("https://login.example.com")]),
            Some(gurl("https://changepassword.example.com/")),
        );
    }

    fn cred(
        signon_realm: &str,
        url: &str,
        username: &str,
        in_store: Store,
    ) -> MatchingReusedCredential {
        MatchingReusedCredential::new(
            signon_realm.to_owned(),
            gurl(url),
            utf16(username),
            in_store,
        )
    }

    /// One call of `OnReuseCheckDone`.
    #[derive(Clone, Debug, PartialEq)]
    struct Reuse {
        found: bool,
        length: usize,
        protected: Option<PasswordHashData>,
        credentials: Vec<MatchingReusedCredential>,
        saved_passwords: i32,
        domain: String,
        hash: u64,
    }

    /// The consumer of the tests: it records each call.
    #[derive(Default)]
    struct RecordingConsumer {
        calls: Vec<Reuse>,
    }

    impl PasswordReuseDetectorConsumer<MatchingReusedCredential> for RecordingConsumer {
        fn on_reuse_check_done(
            &mut self,
            is_reuse_found: bool,
            password_length: usize,
            reused_protected_password_hash: Option<PasswordHashData>,
            matching_reused_credentials: &[MatchingReusedCredential],
            saved_passwords: i32,
            domain: &str,
            reused_password_hash: u64,
        ) {
            self.calls.push(Reuse {
                found: is_reuse_found,
                length: password_length,
                protected: reused_protected_password_hash,
                credentials: matching_reused_credentials.to_vec(),
                saved_passwords,
                domain: domain.to_owned(),
                hash: reused_password_hash,
            });
        }

        fn as_weak_ptr(&self) -> Weak<dyn PasswordReuseDetectorConsumer<MatchingReusedCredential>> {
            Weak::<RecordingConsumer>::new()
        }
    }

    /// `CheckReuse` with a recording consumer. Returns the one call it makes.
    fn check(detector: &mut PasswordReuseDetectorImpl, input: &str, domain: &str) -> Reuse {
        let mut consumer = RecordingConsumer::default();
        detector.check_reuse(&utf16(input), domain, &mut consumer);
        assert_eq!(1, consumer.calls.len(), "one call for {input:?}");
        consumer.calls.remove(0)
    }

    /// `UnorderedElementsAreArray`.
    fn assert_credentials(
        actual: &[MatchingReusedCredential],
        expected: &[MatchingReusedCredential],
    ) {
        let mut actual = actual.to_vec();
        let mut expected = expected.to_vec();
        actual.sort();
        expected.sort();
        assert_eq!(expected, actual);
    }

    /// `NO_GAIA_OR_ENTERPRISE_REUSE`, and `Matches` of a hash.
    fn assert_no_protected(reuse: &Reuse) {
        assert_eq!(None, reuse.protected);
    }

    fn no_reuse(detector: &mut PasswordReuseDetectorImpl, input: &str, domain: &str) {
        assert!(
            !check(detector, input, domain).found,
            "{input:?} on {domain}"
        );
    }

    #[test]
    fn typing_password_on_different_site() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));

        no_reuse(&mut detector, "123saved_passo", "https://evil.com");
        no_reuse(&mut detector, "123saved_passwor", "https://evil.com");

        let reuse = check(&mut detector, "123saved_password", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("saved_password".len(), reuse.length);
        assert_no_protected(&reuse);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://accounts.google.com",
                "https://accounts.google.com",
                "gUsername",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(6, reuse.saved_passwords);

        let reuse = check(&mut detector, "saved_password", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("saved_password".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://accounts.google.com",
                "https://accounts.google.com",
                "gUsername",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(6, reuse.saved_passwords);

        let reuse = check(&mut detector, "abcdsecretword", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("secretword".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://example1.com",
                    "https://example1.com",
                    "example1Username",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://example2.com",
                    "https://example2.com",
                    "example2Username",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(6, reuse.saved_passwords);
    }

    #[test]
    fn psl_match_no_reuse_event() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        no_reuse(&mut detector, "123456789", "https://m.facebook.com");
    }

    #[test]
    fn no_psl_match_reuse_event() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        let reuse = check(&mut detector, "abcdefghi", "https://b.appspot.com");
        assert!(reuse.found);
        assert_eq!("abcdefghi".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://a.appspot.com",
                "https://a.appspot.com",
                "appspotUsername",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(6, reuse.saved_passwords);
    }

    #[test]
    fn empty_registry_controlled_domain_reuse_event() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&[TestData {
            domains: "http://192.168.1.1/",
            username: "routerAdmin",
            password: "router_secret_password",
            store: Store::PROFILE_STORE,
        }]));
        no_reuse(
            &mut detector,
            "router_secret_password",
            "http://192.168.1.1/",
        );

        let reuse = check(
            &mut detector,
            "router_secret_password",
            "http://192.168.1.100/",
        );
        assert!(reuse.found);
        assert_eq!("router_secret_password".len(), reuse.length);
        assert_no_protected(&reuse);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "http://192.168.1.1/",
                "http://192.168.1.1/",
                "routerAdmin",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(1, reuse.saved_passwords);
    }

    #[test]
    fn too_short_password_no_reuse_event() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        no_reuse(&mut detector, "123", "evil.com");
    }

    #[test]
    fn password_not_input_suffix_no_reuse_event() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        no_reuse(&mut detector, "password123", "https://evil.com");
        no_reuse(&mut detector, "123password456", "https://evil.com");
    }

    #[test]
    fn on_logins_changed() {
        for change_type in [ChangeType::Add, ChangeType::Update, ChangeType::Remove] {
            let mut detector = new_detector();
            let changes = change_list(change_type, &get_forms(&profile_passwords()));
            detector.on_logins_changed(&changes);

            let reuse = check(&mut detector, "123saved_password", "https://evil.com");
            if change_type == ChangeType::Remove {
                assert!(!reuse.found);
            } else {
                assert!(reuse.found);
                assert_eq!("saved_password".len(), reuse.length);
                assert_credentials(
                    &reuse.credentials,
                    &[cred(
                        "https://accounts.google.com",
                        "https://accounts.google.com",
                        "gUsername",
                        Store::PROFILE_STORE,
                    )],
                );
            }
        }
    }

    #[test]
    fn add_and_remove_same_login() {
        let mut detector = new_detector();
        let login_credentials = get_forms(&profile_passwords());
        detector.on_logins_changed(&change_list(ChangeType::Add, &login_credentials));

        let reuse = check(&mut detector, "123saved_password", "https://evil.com");
        assert!(reuse.found);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://accounts.google.com",
                "https://accounts.google.com",
                "gUsername",
                Store::PROFILE_STORE,
            )],
        );
        // The C++ test expects one less than the number of logins, because the
        // one with a password shorter than 4 characters is not counted.
        assert_eq!(login_credentials.len() - 1, reuse.saved_passwords as usize);

        detector.on_logins_changed(&change_list(ChangeType::Remove, &login_credentials));
        no_reuse(&mut detector, "123saved_password", "https://evil.com");
    }

    #[test]
    fn add_and_remove_same_login_with_multiple_forms() {
        let mut detector = new_detector();
        let login_credentials = get_forms(&[
            td("https://example1.com", "example1Username", "secretword"),
            td("https://example1.com", "example1Username", "secretword1"),
            td("https://example2.com", "example2Username", "secretword"),
        ]);
        detector.on_logins_changed(&change_list(ChangeType::Add, &login_credentials));

        let reuse = check(&mut detector, "123secretword", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("secretword".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[
                MatchingReusedCredential::from_stored_credential(&login_credentials[0]),
                MatchingReusedCredential::from_stored_credential(&login_credentials[2]),
            ],
        );
        assert_eq!(login_credentials.len(), reuse.saved_passwords as usize);

        let remove_changes = change_list(
            ChangeType::Remove,
            &get_forms(&[td("https://example1.com", "example1Username", "secretword")]),
        );
        detector.on_logins_changed(&remove_changes);
        let reuse = check(&mut detector, "123secretword", "https://evil.com");
        assert!(reuse.found);
        assert_credentials(
            &reuse.credentials,
            &[MatchingReusedCredential::from_stored_credential(
                &login_credentials[2],
            )],
        );

        let remove_changes = change_list(
            ChangeType::Remove,
            &get_forms(&[td("https://example2.com", "example2Username", "secretword")]),
        );
        detector.on_logins_changed(&remove_changes);
        no_reuse(&mut detector, "123secretword", "https://evil.com");
    }

    #[test]
    fn match_multiple_passwords() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&[
            td("https://a.com, https://all.com", "aUsername", "34567890"),
            td(
                "https://b.com, https://b2.com, https://all.com",
                "bUsername",
                "01234567890",
            ),
            td("https://c.com, https://all.com", "cUsername", "1234567890"),
            td("https://d.com", "dUsername", "123456789"),
        ]));

        let reuse = check(&mut detector, "abcd01234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("01234567890".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://a.com",
                    "https://a.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://all.com",
                    "https://all.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://all.com",
                    "https://all.com",
                    "bUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://all.com",
                    "https://all.com",
                    "cUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://b.com",
                    "https://b.com",
                    "bUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://b2.com",
                    "https://b2.com",
                    "bUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://c.com",
                    "https://c.com",
                    "cUsername",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(8, reuse.saved_passwords);

        let reuse = check(&mut detector, "1234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("1234567890".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://a.com",
                    "https://a.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://all.com",
                    "https://all.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://all.com",
                    "https://all.com",
                    "cUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://c.com",
                    "https://c.com",
                    "cUsername",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(8, reuse.saved_passwords);

        no_reuse(&mut detector, "4567890", "https://evil.com");
    }

    #[test]
    fn gaia_password_no_reuse() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        detector
            .use_gaia_password_hash(Some(prepare_gaia_password_data(&["gaia_pw1", "gaia_pw2"])));

        // The Gaia origin itself is not checked for Gaia password reuse.
        no_reuse(&mut detector, "gaia_pw1", "https://accounts.google.com");
        no_reuse(&mut detector, "gaia_pw2", "https://accounts.google.com");
        no_reuse(&mut detector, "sync_password123", "https://evil.com");
        no_reuse(&mut detector, "other_password", "https://evil.com");
    }

    #[test]
    fn gaia_password_reuse_found() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        let gaia_password_hashes = prepare_gaia_password_data(&["gaia_pw1", "gaia_pw2"]);
        detector.use_gaia_password_hash(Some(gaia_password_hashes.clone()));

        let reuse = check(&mut detector, "gaia_pw1", "https://phishing.example.com");
        assert!(reuse.found);
        assert_eq!("gaia_pw1".len(), reuse.length);
        assert_eq!(Some(gaia_password_hashes[0].clone()), reuse.protected);
        assert!(reuse.credentials.is_empty());
        assert_eq!(6, reuse.saved_passwords);
    }

    #[test]
    fn enterprise_password_no_reuse() {
        let mut detector = new_detector();
        configure_enterprise_password_protection(&mut detector);
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        detector.use_non_gaia_enterprise_password_hash(Some(prepare_enterprise_password_data(&[
            "enterprise_pw1",
            "enterprise_pw2",
        ])));

        // The enterprise change password URL is not checked.
        no_reuse(
            &mut detector,
            "enterprise_pw1",
            "https://changepassword.example.com/",
        );
        no_reuse(
            &mut detector,
            "enterprise_pw2",
            "https://changepassword.example.com/",
        );
        no_reuse(&mut detector, "enterprise", "https://evil.com");
        no_reuse(&mut detector, "other_password", "https://evil.com");
    }

    #[test]
    fn enterprise_password_reuse_found() {
        let mut detector = new_detector();
        configure_enterprise_password_protection(&mut detector);
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        let enterprise_password_hashes =
            prepare_enterprise_password_data(&["enterprise_pw1", "enterprise_pw2"]);
        detector.use_non_gaia_enterprise_password_hash(Some(enterprise_password_hashes.clone()));

        let reuse = check(&mut detector, "enterprise_pw2", "https://phishing.com");
        assert!(reuse.found);
        assert_eq!("enterprise_pw2".len(), reuse.length);
        assert_eq!(Some(enterprise_password_hashes[1].clone()), reuse.protected);
        assert!(reuse.credentials.is_empty());
        assert_eq!(6, reuse.saved_passwords);
    }

    #[test]
    fn match_gaia_and_multiple_saved_passwords() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&[
            td("https://a.com", "aUsername", "34567890"),
            td("https://b.com", "bUsername", "01234567890"),
        ]));
        let gaia_password_hashes = prepare_gaia_password_data(&["1234567890"]);
        assert_eq!(1, gaia_password_hashes.len());
        detector.use_gaia_password_hash(Some(gaia_password_hashes.clone()));

        let reuse = check(&mut detector, "abcd01234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("01234567890".len(), reuse.length);
        assert_eq!(Some(gaia_password_hashes[0].clone()), reuse.protected);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://a.com",
                    "https://a.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://b.com",
                    "https://b.com",
                    "bUsername",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(2, reuse.saved_passwords);

        let reuse = check(&mut detector, "xyz1234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("1234567890".len(), reuse.length);
        assert_eq!(Some(gaia_password_hashes[0].clone()), reuse.protected);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://a.com",
                "https://a.com",
                "aUsername",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(2, reuse.saved_passwords);

        no_reuse(&mut detector, "4567890", "https://evil.com");
    }

    #[test]
    fn match_saved_password_but_not_gaia_password() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        detector.use_gaia_password_hash(Some(prepare_gaia_password_data(&["gaia_password"])));

        let reuse = check(&mut detector, "saved_password", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("saved_password".len(), reuse.length);
        assert_no_protected(&reuse);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://accounts.google.com",
                "https://accounts.google.com",
                "gUsername",
                Store::PROFILE_STORE,
            )],
        );
    }

    #[test]
    fn match_saved_password_but_not_gaia_password_in_account_store() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(vec![form(
            "https://twitter.com",
            "twitterUsername",
            "saved_password",
            Store::ACCOUNT_STORE,
        )]);
        detector.use_gaia_password_hash(Some(prepare_gaia_password_data(&["gaia_password"])));

        let reuse = check(&mut detector, "saved_password", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("saved_password".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://twitter.com",
                "https://twitter.com",
                "twitterUsername",
                Store::ACCOUNT_STORE,
            )],
        );
        assert_eq!(1, reuse.saved_passwords);
    }

    #[test]
    fn match_enterprise_and_multiple_saved_passwords() {
        let mut detector = new_detector();
        configure_enterprise_password_protection(&mut detector);
        detector.on_get_password_store_results(get_forms(&[
            td("https://a.com", "aUsername", "34567890"),
            td("https://b.com", "bUsername", "01234567890"),
        ]));
        let enterprise_password_hashes = prepare_enterprise_password_data(&["1234567890"]);
        detector.use_non_gaia_enterprise_password_hash(Some(enterprise_password_hashes.clone()));

        let reuse = check(&mut detector, "abcd01234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("01234567890".len(), reuse.length);
        assert_eq!(Some(enterprise_password_hashes[0].clone()), reuse.protected);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://a.com",
                    "https://a.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://b.com",
                    "https://b.com",
                    "bUsername",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(2, reuse.saved_passwords);

        let reuse = check(&mut detector, "xyz1234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("1234567890".len(), reuse.length);
        assert_eq!(Some(enterprise_password_hashes[0].clone()), reuse.protected);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://a.com",
                "https://a.com",
                "aUsername",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(2, reuse.saved_passwords);

        no_reuse(&mut detector, "4567890", "https://evil.com");
    }

    #[test]
    fn match_saved_password_but_not_enterprise_password() {
        let mut detector = new_detector();
        configure_enterprise_password_protection(&mut detector);
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        detector.use_non_gaia_enterprise_password_hash(Some(prepare_enterprise_password_data(&[
            "enterprise_password",
        ])));

        let reuse = check(&mut detector, "saved_password", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("saved_password".len(), reuse.length);
        assert_no_protected(&reuse);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://accounts.google.com",
                "https://accounts.google.com",
                "gUsername",
                Store::PROFILE_STORE,
            )],
        );
    }

    #[test]
    fn match_gaia_enterprise_and_saved_password() {
        let mut detector = new_detector();
        configure_enterprise_password_protection(&mut detector);
        detector.on_get_password_store_results(get_forms(&[
            td("https://a.com", "aUsername", "34567890"),
            td("https://b.com", "bUsername", "01234567890"),
        ]));
        detector.use_gaia_password_hash(Some(prepare_gaia_password_data(&["123456789"])));
        let enterprise_password_hashes = prepare_enterprise_password_data(&["1234567890"]);
        detector.use_non_gaia_enterprise_password_hash(Some(enterprise_password_hashes.clone()));

        let reuse = check(&mut detector, "abcd01234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("01234567890".len(), reuse.length);
        assert_eq!(Some(enterprise_password_hashes[0].clone()), reuse.protected);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://a.com",
                    "https://a.com",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://b.com",
                    "https://b.com",
                    "bUsername",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(2, reuse.saved_passwords);

        let reuse = check(&mut detector, "xyz1234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("1234567890".len(), reuse.length);
        assert_eq!(Some(enterprise_password_hashes[0].clone()), reuse.protected);
        assert_credentials(
            &reuse.credentials,
            &[cred(
                "https://a.com",
                "https://a.com",
                "aUsername",
                Store::PROFILE_STORE,
            )],
        );
        assert_eq!(2, reuse.saved_passwords);

        no_reuse(&mut detector, "4567890", "https://evil.com");
    }

    #[test]
    fn clear_gaia_password_hash() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        detector
            .use_gaia_password_hash(Some(prepare_gaia_password_data(&["gaia_pw1", "gaia_pw12"])));

        let reuse = check(&mut detector, "gaia_pw1", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("gaia_pw1".len(), reuse.length);

        let reuse = check(&mut detector, "gaia_pw12", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("gaia_pw12".len(), reuse.length);

        detector.clear_gaia_password_hash("username_gaia_pw1");
        no_reuse(&mut detector, "gaia_pw1", "https://evil.com");

        detector.clear_all_gaia_password_hash();
        no_reuse(&mut detector, "gaia_pw12", "https://evil.com");
    }

    #[test]
    fn password_store_respected_on_remove() {
        let mut detector = new_detector();
        let profile_credentials = get_forms(&profile_passwords());
        let account_credentials = get_forms(&account_passwords());
        let account_store_form = clone_stored_credential(&account_credentials[2]);

        let expected_credentials = vec![
            MatchingReusedCredential::from_stored_credential(&profile_credentials[4]),
            MatchingReusedCredential::from_stored_credential(&profile_credentials[5]),
            MatchingReusedCredential::from_stored_credential(&account_store_form),
        ];
        detector.on_get_password_store_results(profile_credentials);
        detector.on_get_password_store_results(account_credentials);

        let reuse = check(&mut detector, "secretword", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("secretword".len(), reuse.length);
        assert_credentials(&reuse.credentials, &expected_credentials);
        assert_eq!(9, reuse.saved_passwords);

        detector.on_logins_changed(&change_list(
            ChangeType::Remove,
            std::slice::from_ref(&account_store_form),
        ));

        let reuse = check(&mut detector, "secretword", "https://evil.com");
        assert!(reuse.found);
        assert_credentials(&reuse.credentials, &expected_credentials[..2]);
        assert_eq!(8, reuse.saved_passwords);
    }

    #[test]
    fn account_passwords_cleared() {
        let mut detector = new_detector();
        let profile_credentials = get_forms(&profile_passwords());
        let account_credentials = get_forms(&account_passwords());
        let expected_credentials = vec![
            MatchingReusedCredential::from_stored_credential(&profile_credentials[4]),
            MatchingReusedCredential::from_stored_credential(&profile_credentials[5]),
            MatchingReusedCredential::from_stored_credential(&account_credentials[2]),
        ];
        detector.on_get_password_store_results(profile_credentials);
        detector.on_get_password_store_results(account_credentials);

        let reuse = check(&mut detector, "secretword", "https://evil.com");
        assert!(reuse.found);
        assert_credentials(&reuse.credentials, &expected_credentials);
        assert_eq!(9, reuse.saved_passwords);

        detector.clear_cached_account_store_passwords();

        let reuse = check(&mut detector, "secretword", "https://evil.com");
        assert!(reuse.found);
        assert_credentials(&reuse.credentials, &expected_credentials[..2]);
        assert_eq!(6, reuse.saved_passwords);
    }

    #[test]
    fn on_logins_retained() {
        let mut detector = new_detector();
        let mut test_data = profile_passwords();
        detector.on_get_password_store_results(get_forms(&test_data));

        let reuse = check(&mut detector, "saved_password", "https://evil.com");
        assert!(reuse.found);

        test_data.remove(0);
        detector.on_logins_retained(Store::PROFILE_STORE, &get_forms(&test_data));
        no_reuse(&mut detector, "saved_password", "https://evil.com");
    }

    #[test]
    fn on_logins_retained_called_for_each_store() {
        let mut detector = new_detector();
        let mut profile_passwords = profile_passwords();
        detector.on_get_password_store_results(get_forms(&profile_passwords));
        detector.on_get_password_store_results(get_forms(&account_passwords()));

        let reuse = check(&mut detector, "saved_password", "https://evil.com");
        assert!(reuse.found);

        profile_passwords.remove(0);
        detector.on_logins_retained(Store::PROFILE_STORE, &get_forms(&profile_passwords));

        let reuse = check(&mut detector, "secretAccountPass1", "https://evil.com");
        assert!(reuse.found);
    }

    #[test]
    fn short_password_reuse_found() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&profile_passwords()));
        let reuse = check(&mut detector, "short", "https://phishing.example.com");
        assert!(reuse.found);
        assert_eq!("short".len(), reuse.length);
    }

    #[test]
    fn severe_password_reuse() {
        let mut detector = new_detector();
        detector.on_get_password_store_results(get_forms(&[
            td("https://o.com", "o0o0o0o0o", "000000000000"),
            td("https://a.com", "aUsername", "7890"),
            td("https://b.com", "bUsername", "57890"),
            td("https://c.com", "cUsername", "67890"),
            td("https://d.com", "dUsername", "567890"),
            td("https://e.com", "eUsername", "34567890"),
            td("https://f.com", "fUsername", "01234567890"),
        ]));

        let reuse = check(&mut detector, "xyz1234567890", "https://evil.com");
        assert!(reuse.found);
        assert_eq!("34567890".len(), reuse.length);
        assert_credentials(
            &reuse.credentials,
            &[
                cred(
                    "https://a.com",
                    "https://a.com/",
                    "aUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://c.com",
                    "https://c.com/",
                    "cUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://d.com",
                    "https://d.com/",
                    "dUsername",
                    Store::PROFILE_STORE,
                ),
                cred(
                    "https://e.com",
                    "https://e.com/",
                    "eUsername",
                    Store::PROFILE_STORE,
                ),
            ],
        );
        assert_eq!(7, reuse.saved_passwords);
    }
}

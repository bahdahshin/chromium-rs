// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/dns_alias_utility.h and dns_alias_utility.cc.
//!
//! `dns_names_util::IsValidDnsRecordName` (net/dns/dns_names_util.h) is not
//! in this crate, and neither is the ICU IDNA object that URL canonicalization
//! uses. FixUpDnsAliases takes both as parameters.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use third_party_api::icu::Idna;
use url_4::component::Component;
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s2::url_canon_stdstring::StdStringCanonOutput;
use url_s3::url_canon_host::canonicalize_host_verbose;

/// `dns_alias_utility::EmptyDnsAliases()`: a reference to an empty set.
pub fn empty_dns_aliases() -> &'static BTreeSet<String> {
    static EMPTY_ALIASES: OnceLock<BTreeSet<String>> = OnceLock::new();
    EMPTY_ALIASES.get_or_init(BTreeSet::new)
}

/// `dns_alias_utility::FixUpDnsAliases()` for both the `std::string` and the
/// `std::string_view` overloads.
///
/// Returns the canonicalized aliases. Aliases that are not valid DNS record
/// names (as judged by `is_valid_dns_record_name`, which must reject IP
/// addresses) or do not canonicalize as hosts are dropped. The result is sorted
/// and has no duplicates.
pub fn fix_up_dns_aliases<S: AsRef<str>>(
    aliases: &BTreeSet<S>,
    idna: &dyn Idna,
    is_valid_dns_record_name: &dyn Fn(&str) -> bool,
) -> BTreeSet<String> {
    let mut fixed_aliases: Vec<String> = Vec::with_capacity(aliases.len());
    for alias in aliases {
        let alias = alias.as_ref();
        if !is_valid_dns_record_name(alias) {
            continue;
        }
        let input = alias.as_bytes();
        let mut canonicalized_alias: Vec<u8> = Vec::new();
        let mut output = StdStringCanonOutput::new(&mut canonicalized_alias);
        let mut host_info = CanonHostInfo::default();
        canonicalize_host_verbose(
            idna,
            input,
            &Component::new(0, input.len() as i32),
            &mut output,
            &mut host_info,
        );
        if host_info.family == Family::Broken {
            continue;
        }
        // The C++ DCHECKs that an IP address was rejected by
        // is_valid_dns_record_name are not checked here.
        output.complete();
        drop(output);
        // Canonical hosts are ASCII, so they are valid UTF-8. Any other output
        // is dropped rather than changed.
        if let Ok(text) = String::from_utf8(canonicalized_alias) {
            fixed_aliases.push(text);
        }
    }
    fixed_aliases.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The IDNA of an ASCII host is the host itself.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    #[test]
    fn empty_dns_aliases_is_empty() {
        assert!(empty_dns_aliases().is_empty());
    }

    #[test]
    fn fix_up_canonicalizes_and_deduplicates() {
        // The validity check is a parameter. This test accepts every name, so
        // it only covers the canonicalization and the de-duplication.
        let accept_all = |_: &str| true;
        let aliases: BTreeSet<String> = ["ALIAS.COM", "alias.com", "s .de", "a.com"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let fixed = fix_up_dns_aliases(&aliases, &AsciiIdna, &accept_all);
        let expected: BTreeSet<String> = ["alias.com", "a.com", "s%20.de"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(fixed, expected);
    }

    #[test]
    fn fix_up_drops_names_that_are_not_valid() {
        let only_a = |name: &str| name == "a.com";
        let aliases: BTreeSet<&str> = ["a.com", "b.com"].into_iter().collect();
        let fixed = fix_up_dns_aliases(&aliases, &AsciiIdna, &only_a);
        assert_eq!(fixed, ["a.com".to_string()].into_iter().collect());
    }

    #[test]
    fn fix_up_empty_set_is_empty() {
        let aliases: BTreeSet<String> = BTreeSet::new();
        let fixed = fix_up_dns_aliases(&aliases, &AsciiIdna, &|_: &str| true);
        assert!(fixed.is_empty());
    }
}

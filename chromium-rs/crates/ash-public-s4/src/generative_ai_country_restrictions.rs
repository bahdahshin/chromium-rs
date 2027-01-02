// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Countries where generative AI features are allowed, from
//! `ash/constants/generative_ai_country_restrictions.h` and `.cc`.

/// `kCountryAllowlist`: the lowercase two-letter country codes, in sorted order.
const COUNTRY_ALLOWLIST: [&str; 213] = [
    "ae", "ag", "ai", "am", "ao", "aq", "ar", "as", "at", "au", "aw", "az", "bb", "bd", "be", "bf",
    "bg", "bh", "bi", "bj", "bl", "bm", "bn", "bo", "bq", "br", "bs", "bt", "bw", "bz", "ca", "cc",
    "cd", "cf", "cg", "ch", "ci", "ck", "cl", "cm", "co", "cr", "cv", "cw", "cx", "cy", "cz", "de",
    "dj", "dk", "dm", "do", "dz", "ec", "ee", "eg", "eh", "er", "es", "et", "fi", "fj", "fk", "fm",
    "fr", "ga", "gb", "gd", "ge", "gg", "gh", "gi", "gm", "gn", "gq", "gr", "gs", "gt", "gu", "gw",
    "gy", "hm", "hn", "hr", "ht", "hu", "id", "ie", "il", "im", "in", "io", "iq", "is", "it", "je",
    "jm", "jo", "jp", "ke", "kg", "kh", "ki", "km", "kn", "kr", "kw", "ky", "kz", "la", "lb", "lc",
    "li", "lk", "lr", "ls", "lt", "lu", "lv", "ly", "ma", "mg", "mh", "ml", "mn", "mp", "mr", "ms",
    "mt", "mu", "mv", "mw", "mx", "my", "mz", "na", "nc", "ne", "nf", "ng", "ni", "nl", "no", "np",
    "nr", "nu", "nz", "om", "pa", "pe", "pg", "ph", "pk", "pl", "pm", "pn", "pr", "ps", "pt", "pw",
    "py", "qa", "ro", "rw", "sa", "sb", "sc", "sd", "se", "sg", "sh", "si", "sk", "sl", "sn", "so",
    "sr", "ss", "st", "sv", "sz", "tc", "td", "tg", "th", "tj", "tk", "tl", "tm", "tn", "to", "tr",
    "tt", "tv", "tw", "tz", "ug", "um", "us", "uy", "uz", "vc", "ve", "vg", "vi", "vn", "vu", "wf",
    "ws", "ye", "za", "zm", "zw",
];

/// Whether generative AI is allowed for `country_code`, a lowercase two-letter
/// code. Returns false if the code is not on the list, which includes a code
/// that is not recognized.
pub fn is_generative_ai_allowed_for_country(country_code: &str) -> bool {
    COUNTRY_ALLOWLIST.binary_search(&country_code).is_ok()
}

/// The whole allowlist, in sorted order.
pub fn get_generative_ai_country_allowlist() -> Vec<String> {
    COUNTRY_ALLOWLIST
        .iter()
        .map(|code| code.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_sorted_and_complete() {
        assert_eq!(COUNTRY_ALLOWLIST.len(), 213);
        assert!(COUNTRY_ALLOWLIST.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(COUNTRY_ALLOWLIST.first(), Some(&"ae"));
        assert_eq!(COUNTRY_ALLOWLIST.last(), Some(&"zw"));
        assert!(COUNTRY_ALLOWLIST.contains(&"us"));
        assert!(COUNTRY_ALLOWLIST.contains(&"jp"));
    }

    #[test]
    fn allowed_and_refused_countries() {
        assert!(is_generative_ai_allowed_for_country("us"));
        assert!(is_generative_ai_allowed_for_country("gb"));
        assert!(is_generative_ai_allowed_for_country("jp"));
        assert!(is_generative_ai_allowed_for_country("zw"));
        // Not on the list.
        assert!(!is_generative_ai_allowed_for_country("cn"));
        assert!(!is_generative_ai_allowed_for_country("ru"));
        assert!(!is_generative_ai_allowed_for_country("kp"));
        // The codes are lowercase, and the empty code is not recognized.
        assert!(!is_generative_ai_allowed_for_country("US"));
        assert!(!is_generative_ai_allowed_for_country(""));
        assert!(!is_generative_ai_allowed_for_country("u"));
    }

    #[test]
    fn allowlist_matches_the_constant() {
        let list = get_generative_ai_country_allowlist();
        assert_eq!(list.len(), COUNTRY_ALLOWLIST.len());
        assert_eq!(list.first().map(String::as_str), Some("ae"));
        for code in &list {
            assert!(is_generative_ai_allowed_for_country(code));
        }
    }
}

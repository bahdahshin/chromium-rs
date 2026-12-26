// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/geo/state_names.h` and `.cc`.
//!
//! The C++ functions take `std::u16string_view`. The port takes `&str`. The
//! ASCII case folding is the same, because `base::ToLowerASCII` changes only
//! ASCII letters.

/// The state names and their abbreviations, sorted by name. The names are
/// lowercase.
const STATE_DATA: &[(&str, &str)] = &[
    ("alabama", "al"),
    ("alaska", "ak"),
    ("arizona", "az"),
    ("arkansas", "ar"),
    ("california", "ca"),
    ("colorado", "co"),
    ("connecticut", "ct"),
    ("delaware", "de"),
    ("district of columbia", "dc"),
    ("florida", "fl"),
    ("georgia", "ga"),
    ("hawaii", "hi"),
    ("idaho", "id"),
    ("illinois", "il"),
    ("indiana", "in"),
    ("iowa", "ia"),
    ("kansas", "ks"),
    ("kentucky", "ky"),
    ("louisiana", "la"),
    ("maine", "me"),
    ("maryland", "md"),
    ("massachusetts", "ma"),
    ("michigan", "mi"),
    ("minnesota", "mn"),
    ("mississippi", "ms"),
    ("missouri", "mo"),
    ("montana", "mt"),
    ("nebraska", "ne"),
    ("nevada", "nv"),
    ("new hampshire", "nh"),
    ("new jersey", "nj"),
    ("new mexico", "nm"),
    ("new york", "ny"),
    ("north carolina", "nc"),
    ("north dakota", "nd"),
    ("ohio", "oh"),
    ("oklahoma", "ok"),
    ("oregon", "or"),
    ("pennsylvania", "pa"),
    ("puerto rico", "pr"),
    ("rhode island", "ri"),
    ("south carolina", "sc"),
    ("south dakota", "sd"),
    ("tennessee", "tn"),
    ("texas", "tx"),
    ("utah", "ut"),
    ("vermont", "vt"),
    ("virginia", "va"),
    ("washington", "wa"),
    ("west virginia", "wv"),
    ("wisconsin", "wi"),
    ("wyoming", "wy"),
];

/// `GetAbbreviationForName`: the abbreviation of a state name, or "" if the
/// name is unknown. The lookup ignores ASCII case.
pub fn get_abbreviation_for_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    STATE_DATA
        .iter()
        .find(|(full, _)| *full == lower)
        .map_or("", |(_, abbr)| abbr)
}

/// `GetNameForAbbreviation`: the lowercase state name of an abbreviation, or ""
/// if the abbreviation is unknown. The lookup ignores ASCII case.
pub fn get_name_for_abbreviation(abbreviation: &str) -> &'static str {
    let lower = abbreviation.to_ascii_lowercase();
    STATE_DATA
        .iter()
        .find(|(_, abbr)| *abbr == lower)
        .map_or("", |(full, _)| full)
}

/// `GetNameAndAbbreviation`: if `value` is an abbreviation, the name is its
/// full name and the abbreviation is `value` itself. Otherwise the name is
/// `value` itself and the abbreviation is the abbreviation of `value`, or "".
///
/// Returns `(name, abbreviation)`. The C++ out-parameters may be null. The port
/// always returns both.
pub fn get_name_and_abbreviation(value: &str) -> (String, String) {
    let full = get_name_for_abbreviation(value);
    if full.is_empty() {
        (
            value.to_owned(),
            get_abbreviation_for_name(value).to_owned(),
        )
    } else {
        (full.to_owned(), value.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviation_for_name() {
        assert_eq!(get_abbreviation_for_name("New York"), "ny");
        assert_eq!(get_abbreviation_for_name("district of columbia"), "dc");
        assert_eq!(get_abbreviation_for_name("Atlantis"), "");
    }

    #[test]
    fn name_for_abbreviation() {
        assert_eq!(get_name_for_abbreviation("CA"), "california");
        assert_eq!(get_name_for_abbreviation("wy"), "wyoming");
        assert_eq!(get_name_for_abbreviation("zz"), "");
    }

    #[test]
    fn name_and_abbreviation() {
        assert_eq!(
            get_name_and_abbreviation("NY"),
            ("new york".to_owned(), "NY".to_owned())
        );
        assert_eq!(
            get_name_and_abbreviation("Texas"),
            ("Texas".to_owned(), "tx".to_owned())
        );
        assert_eq!(
            get_name_and_abbreviation("Unknown"),
            ("Unknown".to_owned(), String::new())
        );
    }
}

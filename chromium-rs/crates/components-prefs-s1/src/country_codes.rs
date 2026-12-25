// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `country_codes::CountryId` and `GetCurrentCountryID`, from
//! `components/country_codes/country_codes.h` and `.cc`.
//!
//! The Linux side reads the locale from the environment, as
//! `setlocale(LC_MESSAGES, nullptr)` returns it after `setlocale(LC_ALL, "")`.
//! The Windows, Apple and Android versions are not ported.

/// A two-letter ISO 3166 country code. Anything else is the unknown code "ZZ".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryId {
    country_code: [u8; 2],
}

const UNKNOWN_COUNTRY_CODE: [u8; 2] = *b"ZZ";

impl Default for CountryId {
    /// The unknown country.
    fn default() -> Self {
        Self {
            country_code: UNKNOWN_COUNTRY_CODE,
        }
    }
}

impl CountryId {
    /// The code is kept only if it is exactly two uppercase ASCII letters.
    pub fn new(code: &str) -> Self {
        match code.as_bytes() {
            [first @ b'A'..=b'Z', second @ b'A'..=b'Z'] => Self {
                country_code: [*first, *second],
            },
            _ => Self::default(),
        }
    }

    /// Reads a value made by `serialize`. Values outside 1 to 0xffff are unknown.
    pub fn deserialize(code: i32) -> Self {
        if !(1..=0xffff).contains(&code) {
            return Self::default();
        }
        let high = u8::try_from(code >> 8).unwrap_or(0);
        let low = u8::try_from(code & 0xff).unwrap_or(0);
        Self::new(&String::from_utf8_lossy(&[high, low]))
    }

    /// Packs the code into an integer, the first letter in the high byte.
    pub fn serialize(&self) -> i32 {
        (i32::from(self.country_code[0]) << 8) | i32::from(self.country_code[1])
    }

    pub fn is_valid(&self) -> bool {
        self.country_code() != "ZZ"
    }

    /// The two letters of the code.
    pub fn country_code(&self) -> &str {
        std::str::from_utf8(&self.country_code).unwrap_or("ZZ")
    }
}

/// The locale for messages, as `setlocale(LC_MESSAGES, nullptr)` gives after
/// `setlocale(LC_ALL, "")`. That is the first set of `LC_ALL`, `LC_MESSAGES`
/// and `LANG`. Without one, the locale is "C".
pub fn current_messages_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_else(|| "C".to_string())
}

/// The country from a locale name of the form `language_TERRITORY.codeset@modifier`.
/// Returns the unknown country when there is no territory.
pub fn country_id_from_locale(locale: &str) -> CountryId {
    let Some((_, rest)) = locale.split_once('_') else {
        return CountryId::default();
    };
    let end = rest.find(['.', '@']).unwrap_or(rest.len());
    let territory = rest.get(..end).unwrap_or("");
    CountryId::new(&territory.to_ascii_uppercase())
}

/// `GetCurrentCountryID()` for POSIX systems.
pub fn get_current_country_id() -> CountryId {
    country_id_from_locale(&current_messages_locale())
}

#[cfg(test)]
mod tests {
    use super::*;

    const COUNTRY_CODE_LIST: [&str; 16] = [
        "AE", "AU", "BR", "CA", "CN", "DE", "FR", "GB", "IN", "JP", "MX", "NZ", "PL", "US", "VI",
        "ZA",
    ];

    #[test]
    fn convert_to_and_from_country_code() {
        for code in COUNTRY_CODE_LIST {
            // Lowercase values are not valid.
            assert!(!CountryId::new(&code.to_ascii_lowercase()).is_valid());
            // Uppercase values are valid and properly reflected.
            assert!(CountryId::new(code).is_valid());
            assert_eq!(code, CountryId::new(code).country_code());
        }
    }

    #[test]
    fn invalid_country_code() {
        assert!(!CountryId::new("Z").is_valid());
        assert!(!CountryId::new("ZZZ").is_valid());
        assert!(!CountryId::new("A1").is_valid());
        assert!(!CountryId::new("1A").is_valid());
        assert!(!CountryId::new("12").is_valid());
    }

    #[test]
    fn deserialize_invalid_codes() {
        assert!(!CountryId::deserialize(1 << 16).is_valid());
        assert!(!CountryId::deserialize(-5).is_valid());
        assert!(!CountryId::deserialize(0x1234).is_valid());
        assert!(!CountryId::deserialize(i32::from(b'0') << 8 | i32::from(b'1')).is_valid());
    }

    #[test]
    fn deserialize_valid_codes() {
        for code in COUNTRY_CODE_LIST {
            assert_eq!(
                CountryId::new(code),
                CountryId::deserialize(CountryId::new(code).serialize())
            );
        }
    }

    #[test]
    fn only_two_uppercase_letters_are_kept() {
        assert_eq!("US", CountryId::new("US").country_code());
        assert_eq!(CountryId::default(), CountryId::new(""));
    }

    #[test]
    fn out_of_range_values_are_unknown() {
        assert_eq!(CountryId::default(), CountryId::deserialize(0));
        assert_eq!(CountryId::default(), CountryId::deserialize(0x10000));
    }

    #[test]
    fn territory_is_taken_from_the_locale() {
        assert_eq!("GB", country_id_from_locale("en_gb.UTF-8").country_code());
        assert_eq!("DE", country_id_from_locale("de_DE@euro").country_code());
        assert!(!country_id_from_locale("C").is_valid());
        assert!(!country_id_from_locale("C.UTF-8").is_valid());
    }
}

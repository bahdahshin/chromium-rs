// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/effective_connection_type.h` and `.cc`.

/// `kEffectiveConnectionTypeUnknown`.
pub const EFFECTIVE_CONNECTION_TYPE_UNKNOWN_NAME: &str = "Unknown";
/// `kEffectiveConnectionTypeOffline`.
pub const EFFECTIVE_CONNECTION_TYPE_OFFLINE_NAME: &str = "Offline";
/// `kEffectiveConnectionTypeSlow2G`.
pub const EFFECTIVE_CONNECTION_TYPE_SLOW_2G_NAME: &str = "Slow-2G";
/// `kEffectiveConnectionType2G`.
pub const EFFECTIVE_CONNECTION_TYPE_2G_NAME: &str = "2G";
/// `kEffectiveConnectionType3G`.
pub const EFFECTIVE_CONNECTION_TYPE_3G_NAME: &str = "3G";
/// `kEffectiveConnectionType4G`.
pub const EFFECTIVE_CONNECTION_TYPE_4G_NAME: &str = "4G";

/// The name of the slow 2G type in the deprecated representation. It is
/// `kDeprectedEffectiveConnectionTypeSlow2G` in the C++ anonymous namespace.
const DEPRECATED_EFFECTIVE_CONNECTION_TYPE_SLOW_2G_NAME: &str = "Slow2G";

/// `EFFECTIVE_CONNECTION_TYPE_LAST`: the number of effective connection types.
/// The C++ value `EFFECTIVE_CONNECTION_TYPE_LAST` is not a variant of
/// [`EffectiveConnectionType`], so no value can be passed that the C++
/// `NOTREACHED()` case would reject.
pub const EFFECTIVE_CONNECTION_TYPE_LAST: usize = 6;

/// `EffectiveConnectionType`: the connection type whose typical performance is
/// most similar to the measured performance of the network in use. The values
/// are in increasing order of quality.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum EffectiveConnectionType {
    /// The network quality is unknown.
    #[default]
    Unknown = 0,
    /// The Internet is unreachable because the device has no connection.
    Offline = 1,
    /// The network has the quality of a poor 2G connection.
    Slow2G = 2,
    /// The network has the quality of a faster 2G connection.
    TwoG = 3,
    /// The network has the quality of a 3G connection.
    ThreeG = 4,
    /// The network has the quality of a 4G connection.
    FourG = 5,
}

impl EffectiveConnectionType {
    /// The index of this type, as in the C++ enum value.
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// `GetNameForEffectiveConnectionType`: returns the string equivalent of
/// `type`.
pub fn get_name_for_effective_connection_type(type_: EffectiveConnectionType) -> &'static str {
    match type_ {
        EffectiveConnectionType::Unknown => EFFECTIVE_CONNECTION_TYPE_UNKNOWN_NAME,
        EffectiveConnectionType::Offline => EFFECTIVE_CONNECTION_TYPE_OFFLINE_NAME,
        EffectiveConnectionType::Slow2G => EFFECTIVE_CONNECTION_TYPE_SLOW_2G_NAME,
        EffectiveConnectionType::TwoG => EFFECTIVE_CONNECTION_TYPE_2G_NAME,
        EffectiveConnectionType::ThreeG => EFFECTIVE_CONNECTION_TYPE_3G_NAME,
        EffectiveConnectionType::FourG => EFFECTIVE_CONNECTION_TYPE_4G_NAME,
    }
}

/// `GetEffectiveConnectionTypeForName`: returns the effective connection type
/// that corresponds to `connection_type_name`, or `None` if the name is not a
/// known effective connection type. The deprecated name "Slow2G" is accepted.
pub fn get_effective_connection_type_for_name(
    connection_type_name: &str,
) -> Option<EffectiveConnectionType> {
    if connection_type_name == EFFECTIVE_CONNECTION_TYPE_UNKNOWN_NAME {
        return Some(EffectiveConnectionType::Unknown);
    }
    if connection_type_name == EFFECTIVE_CONNECTION_TYPE_OFFLINE_NAME {
        return Some(EffectiveConnectionType::Offline);
    }
    if connection_type_name == EFFECTIVE_CONNECTION_TYPE_SLOW_2G_NAME {
        return Some(EffectiveConnectionType::Slow2G);
    }
    // Return Slow2G if the deprecated string representation is in use.
    if connection_type_name == DEPRECATED_EFFECTIVE_CONNECTION_TYPE_SLOW_2G_NAME {
        return Some(EffectiveConnectionType::Slow2G);
    }
    if connection_type_name == EFFECTIVE_CONNECTION_TYPE_2G_NAME {
        return Some(EffectiveConnectionType::TwoG);
    }
    if connection_type_name == EFFECTIVE_CONNECTION_TYPE_3G_NAME {
        return Some(EffectiveConnectionType::ThreeG);
    }
    if connection_type_name == EFFECTIVE_CONNECTION_TYPE_4G_NAME {
        return Some(EffectiveConnectionType::FourG);
    }
    None
}

/// `DeprecatedGetNameForEffectiveConnectionType`: returns the string
/// equivalent of `type` in the deprecated representation, which spells the
/// slow 2G type "Slow2G".
pub fn deprecated_get_name_for_effective_connection_type(
    type_: EffectiveConnectionType,
) -> &'static str {
    match type_ {
        EffectiveConnectionType::Slow2G => DEPRECATED_EFFECTIVE_CONNECTION_TYPE_SLOW_2G_NAME,
        _ => get_name_for_effective_connection_type(type_),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_name_for_effective_connection_type_returns_names() {
        assert_eq!(
            get_name_for_effective_connection_type(EffectiveConnectionType::Unknown),
            "Unknown"
        );
        assert_eq!(
            get_name_for_effective_connection_type(EffectiveConnectionType::Offline),
            "Offline"
        );
        assert_eq!(
            get_name_for_effective_connection_type(EffectiveConnectionType::Slow2G),
            "Slow-2G"
        );
        assert_eq!(
            get_name_for_effective_connection_type(EffectiveConnectionType::TwoG),
            "2G"
        );
        assert_eq!(
            get_name_for_effective_connection_type(EffectiveConnectionType::ThreeG),
            "3G"
        );
        assert_eq!(
            get_name_for_effective_connection_type(EffectiveConnectionType::FourG),
            "4G"
        );
    }

    #[test]
    fn get_effective_connection_type_for_name_round_trips() {
        for type_ in [
            EffectiveConnectionType::Unknown,
            EffectiveConnectionType::Offline,
            EffectiveConnectionType::Slow2G,
            EffectiveConnectionType::TwoG,
            EffectiveConnectionType::ThreeG,
            EffectiveConnectionType::FourG,
        ] {
            let name = get_name_for_effective_connection_type(type_);
            assert_eq!(get_effective_connection_type_for_name(name), Some(type_));
        }
    }

    #[test]
    fn get_effective_connection_type_for_name_accepts_deprecated_slow_2g() {
        assert_eq!(
            get_effective_connection_type_for_name("Slow2G"),
            Some(EffectiveConnectionType::Slow2G)
        );
    }

    #[test]
    fn get_effective_connection_type_for_name_rejects_unknown_names() {
        assert_eq!(get_effective_connection_type_for_name(""), None);
        assert_eq!(get_effective_connection_type_for_name("slow-2g"), None);
        assert_eq!(get_effective_connection_type_for_name("5G"), None);
        assert_eq!(get_effective_connection_type_for_name("unknown"), None);
    }

    #[test]
    fn deprecated_name_only_differs_for_slow_2g() {
        assert_eq!(
            deprecated_get_name_for_effective_connection_type(EffectiveConnectionType::Slow2G),
            "Slow2G"
        );
        assert_eq!(
            deprecated_get_name_for_effective_connection_type(EffectiveConnectionType::FourG),
            "4G"
        );
        assert_eq!(
            deprecated_get_name_for_effective_connection_type(EffectiveConnectionType::Unknown),
            "Unknown"
        );
    }

    #[test]
    fn enum_order_is_quality_order() {
        assert!(EffectiveConnectionType::Unknown < EffectiveConnectionType::Offline);
        assert!(EffectiveConnectionType::Offline < EffectiveConnectionType::Slow2G);
        assert!(EffectiveConnectionType::Slow2G < EffectiveConnectionType::TwoG);
        assert!(EffectiveConnectionType::TwoG < EffectiveConnectionType::ThreeG);
        assert!(EffectiveConnectionType::ThreeG < EffectiveConnectionType::FourG);
        assert_eq!(EFFECTIVE_CONNECTION_TYPE_LAST, 6);
        assert_eq!(
            EffectiveConnectionType::FourG.index() + 1,
            EFFECTIVE_CONNECTION_TYPE_LAST
        );
    }
}

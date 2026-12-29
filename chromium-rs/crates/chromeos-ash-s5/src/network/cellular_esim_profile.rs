// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/cellular_esim_profile.h` and `.cc`.

use chromium_base::value::{Dict, Value};
use dbus_s1::object_path::ObjectPath;

// Keys used by to_dictionary_value() and from_dictionary_value().
const KEY_STATE: &str = "State";
const KEY_PATH: &str = "Path";
const KEY_EID: &str = "Eid";
const KEY_ICCID: &str = "Iccid";
const KEY_NAME: &str = "Name";
const KEY_NICKNAME: &str = "Nickname";
const KEY_SERVICE_PROVIDER: &str = "ServiceProvider";
const KEY_ACTIVATION_CODE: &str = "ActivationCode";

/// `CellularESimProfile::State`. The numbers are stored in prefs, so they must
/// not be changed or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The profile is not installed on the device. This likely means that it was
    /// discovered via SMDS.
    Pending = 0,
    /// The profile is being installed (loaded into the EIUCC).
    Installing = 1,
    /// The profile is installed but inactive.
    Inactive = 2,
    /// The profile is installed and active.
    Active = 3,
}

impl State {
    /// Converts a stored number to a state. The C++ casts any number to the enum;
    /// a Rust enum cannot hold other numbers, so they give `None`.
    fn from_number(value: i32) -> Option<State> {
        match value {
            0 => Some(State::Pending),
            1 => Some(State::Installing),
            2 => Some(State::Inactive),
            3 => Some(State::Active),
            _ => None,
        }
    }
}

/// Metadata representing an eSIM profile.
#[derive(Clone, Debug, PartialEq)]
pub struct CellularESimProfile {
    state: State,
    // Dbus path to the Hermes eSIM profile object.
    path: ObjectPath,
    // EID of the Euicc in which this profile is installed or available for
    // installation.
    eid: String,
    // A 19-20 character long numeric id that uniquely identifies this profile.
    iccid: String,
    // Service provider's name for this profile. e.g. "Verizon Plan 1".
    name: Vec<u16>,
    // A user configurable nickname for this profile. e.g. "My Personal SIM".
    nickname: Vec<u16>,
    // Name of the service provider. e.g. "Verizon Wireless".
    service_provider: Vec<u16>,
    // An alphanumeric code that can be used to install this profile.
    activation_code: String,
}

impl CellularESimProfile {
    /// The name and nickname fields are UTF-16, as `std::u16string` is in C++.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: State,
        path: &ObjectPath,
        eid: &str,
        iccid: &str,
        name: &[u16],
        nickname: &[u16],
        service_provider: &[u16],
        activation_code: &str,
    ) -> Self {
        Self {
            state,
            path: path.clone(),
            eid: eid.to_owned(),
            iccid: iccid.to_owned(),
            name: name.to_vec(),
            nickname: nickname.to_vec(),
            service_provider: service_provider.to_vec(),
            activation_code: activation_code.to_owned(),
        }
    }

    /// Returns `None` if the dictionary does not have the required properties.
    /// It should be a dictionary made by [`CellularESimProfile::to_dictionary_value`].
    pub fn from_dictionary_value(value: &Dict) -> Option<Self> {
        let string = |key: &str| value.get(key).and_then(Value::as_str);
        let path = string(KEY_PATH)?;
        let state = value.get(KEY_STATE).and_then(Value::as_int)?;
        let eid = string(KEY_EID)?;
        let iccid = string(KEY_ICCID)?;
        let name = string(KEY_NAME)?;
        let nickname = string(KEY_NICKNAME)?;
        let service_provider = string(KEY_SERVICE_PROVIDER)?;
        let activation_code = string(KEY_ACTIVATION_CODE)?;

        Some(Self::new(
            State::from_number(state)?,
            &ObjectPath::new(path),
            eid,
            iccid,
            &name.encode_utf16().collect::<Vec<u16>>(),
            &nickname.encode_utf16().collect::<Vec<u16>>(),
            &service_provider.encode_utf16().collect::<Vec<u16>>(),
            activation_code,
        ))
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn path(&self) -> &ObjectPath {
        &self.path
    }

    pub fn eid(&self) -> &str {
        &self.eid
    }

    pub fn iccid(&self) -> &str {
        &self.iccid
    }

    pub fn name(&self) -> &[u16] {
        &self.name
    }

    pub fn nickname(&self) -> &[u16] {
        &self.nickname
    }

    pub fn service_provider(&self) -> &[u16] {
        &self.service_provider
    }

    pub fn activation_code(&self) -> &str {
        &self.activation_code
    }

    /// The UTF-16 fields are stored as UTF-8. Unpaired surrogates become U+FFFD,
    /// as in `base::UTF16ToUTF8`.
    pub fn to_dictionary_value(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(KEY_STATE.to_owned(), Value::Int(self.state as i32));
        dict.insert(KEY_PATH.to_owned(), Value::from(self.path.value()));
        dict.insert(KEY_EID.to_owned(), Value::from(self.eid.as_str()));
        dict.insert(KEY_ICCID.to_owned(), Value::from(self.iccid.as_str()));
        dict.insert(
            KEY_NAME.to_owned(),
            Value::from(String::from_utf16_lossy(&self.name)),
        );
        dict.insert(
            KEY_NICKNAME.to_owned(),
            Value::from(String::from_utf16_lossy(&self.nickname)),
        );
        dict.insert(
            KEY_SERVICE_PROVIDER.to_owned(),
            Value::from(String::from_utf16_lossy(&self.service_provider)),
        );
        dict.insert(
            KEY_ACTIVATION_CODE.to_owned(),
            Value::from(self.activation_code.as_str()),
        );
        dict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn convert_to_and_from_dictionary() {
        let profile = CellularESimProfile::new(
            State::Pending,
            &ObjectPath::new("/test/path/123"),
            "eid",
            "iccid",
            &utf16("name"),
            &utf16("nickname"),
            &utf16("serviceProvider"),
            "activationCode",
        );

        let dictionary = profile.to_dictionary_value();
        let from_dictionary = CellularESimProfile::from_dictionary_value(&dictionary);

        let from_dictionary = from_dictionary.expect("the dictionary has all keys");
        assert_eq!(State::Pending, from_dictionary.state());
        assert_eq!(&ObjectPath::new("/test/path/123"), from_dictionary.path());
        assert_eq!("eid", from_dictionary.eid());
        assert_eq!("iccid", from_dictionary.iccid());
        assert_eq!(utf16("name"), from_dictionary.name());
        assert_eq!(utf16("nickname"), from_dictionary.nickname());
        assert_eq!(utf16("serviceProvider"), from_dictionary.service_provider());
        assert_eq!("activationCode", from_dictionary.activation_code());
    }

    #[test]
    fn invalid_dictionary() {
        // Try to convert a dictionary without the required keys.
        let mut dictionary = Dict::new();
        dictionary.insert("sampleKey".to_owned(), Value::from("sampleValue"));

        assert!(CellularESimProfile::from_dictionary_value(&dictionary).is_none());
    }
}

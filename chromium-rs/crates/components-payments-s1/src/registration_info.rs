// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Registration information of GCM and Instance ID tokens, from
//! `components/gcm_driver/registration_info.h` and `.cc`.
//!
//! The C++ `RegistrationInfo` is a reference-counted base class with two
//! subclasses. Here it is the enum [`RegistrationInfo`] with one variant for
//! each subclass, and the virtual functions are `match`es.
//!
//! The keys and values are `std::string` in C++, which may hold any bytes, so
//! they are byte slices and `Vec<u8>` here.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};

/// C++ `RegistrationInfo::RegistrationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistrationType {
    /// `GCM_REGISTRATION`.
    GcmRegistration,
    /// `INSTANCE_ID_TOKEN`.
    InstanceIdToken,
}

/// C++ `kInstanceIDSerializationPrefix`.
const INSTANCE_ID_SERIALIZATION_PREFIX: &[u8] = b"iid-";
/// C++ `kSerializedValidationTimeSeparator`.
const SERIALIZED_VALIDATION_TIME_SEPARATOR: u8 = b'#';
/// C++ `kSerializedKeySeparator`.
const SERIALIZED_KEY_SEPARATOR: u8 = b',';

/// C++ `GCMRegistrationInfo`: a legacy GCM registration, with its senders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GcmRegistrationInfo {
    /// C++ `app_id`: the application the registration belongs to.
    pub app_id: Vec<u8>,
    /// C++ `last_validated`.
    pub last_validated: Time,
    /// IDs of the servers that are allowed to send the messages to the
    /// application. These IDs are assigned by the Google API Console.
    pub sender_ids: Vec<Vec<u8>>,
}

/// C++ `InstanceIDTokenInfo`: an Instance ID token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceIdTokenInfo {
    /// C++ `app_id`: the application the registration belongs to.
    pub app_id: Vec<u8>,
    /// C++ `last_validated`.
    pub last_validated: Time,
    /// Entity that is authorized to access resources associated with the
    /// Instance ID. It can be another Instance ID or a project ID assigned by
    /// the Google API Console.
    pub authorized_entity: Vec<u8>,
    /// Authorized actions that the authorized entity can take. E.g. for
    /// sending GCM messages, 'GCM' scope should be used.
    pub scope: Vec<u8>,
    /// Specifies TTL of retrievable token, zero value means unlimited TTL.
    /// Not serialized or deserialized.
    pub time_to_live: TimeDelta,
}

/// C++ `RegistrationInfo`: a GCM or an Instance ID registration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistrationInfo {
    Gcm(GcmRegistrationInfo),
    InstanceIdToken(InstanceIdTokenInfo),
}

/// The bytes up to the first NUL, as C++ `c_str()` gives them to `%s`.
fn c_str(bytes: &[u8]) -> &[u8] {
    bytes.split(|&byte| byte == 0).next().unwrap_or(&[])
}

/// The part of `bytes` from `pos` with at most `len` bytes, as C++
/// `std::string::substr`. A `pos` past the end gives an empty slice here, and
/// the callers never pass one.
fn substr(bytes: &[u8], pos: usize, len: Option<usize>) -> &[u8] {
    let start = pos.min(bytes.len());
    let end = match len {
        None => bytes.len(),
        Some(len) => start.saturating_add(len).min(bytes.len()),
    };
    bytes.get(start..end).unwrap_or(&[])
}

/// The index of the first `byte`, as `std::string::find`.
fn find_byte(bytes: &[u8], byte: u8) -> Option<usize> {
    bytes.iter().position(|&b| b == byte)
}

/// `base::SplitString` with `KEEP_WHITESPACE` and `SPLIT_WANT_NONEMPTY`.
fn split_nonempty(bytes: &[u8], separator: u8) -> Vec<Vec<u8>> {
    bytes
        .split(|&byte| byte == separator)
        .filter(|part| !part.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// `base::StringToInt64`. Bytes that are not text do not parse.
fn string_to_int64(bytes: &[u8]) -> Option<i64> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(string_to_int::<i64>)
}

/// Writes the registration ID to `registration_id`, if the caller wants it.
fn set_registration_id(registration_id: Option<&mut Vec<u8>>, value: &[u8]) {
    if let Some(out) = registration_id {
        out.clear();
        out.extend_from_slice(value);
    }
}

impl GcmRegistrationInfo {
    /// C++ `GCMRegistrationInfo::GetType`.
    pub fn get_type(&self) -> RegistrationType {
        RegistrationType::GcmRegistration
    }

    /// C++ `GCMRegistrationInfo::GetSerializedKey`. Multiple registrations are
    /// not supported for legacy GCM, so the key is the application ID.
    pub fn get_serialized_key(&self) -> Vec<u8> {
        self.app_id.clone()
    }

    /// C++ `GCMRegistrationInfo::GetSerializedValue`: the senders joined by
    /// commas, then `=`, the registration ID, `#` and the time of the last
    /// validation in microseconds. Empty when there are no senders or no
    /// registration ID.
    pub fn get_serialized_value(&self, registration_id: &[u8]) -> Vec<u8> {
        if self.sender_ids.is_empty() || registration_id.is_empty() {
            return Vec::new();
        }
        let mut value: Vec<u8> = Vec::new();
        for sender in &self.sender_ids {
            debug_assert!(!sender.is_empty() && !sender.contains(&b',') && !sender.contains(&b'='));
            if !value.is_empty() {
                value.push(b',');
            }
            value.extend_from_slice(sender);
        }
        // The C++ formats the senders and the registration ID with `%s`, which
        // stops at a NUL byte.
        let mut out = c_str(&value).to_vec();
        out.push(b'=');
        out.extend_from_slice(c_str(registration_id));
        out.push(SERIALIZED_VALIDATION_TIME_SEPARATOR);
        out.extend_from_slice(
            self.last_validated
                .since_origin()
                .in_micros()
                .to_string()
                .as_bytes(),
        );
        out
    }

    /// C++ `GCMRegistrationInfo::Deserialize`. Fields are set in the order of
    /// the C++ code, so a failure can leave the application ID set.
    pub fn deserialize(
        &mut self,
        serialized_key: &[u8],
        serialized_value: &[u8],
        registration_id: Option<&mut Vec<u8>>,
    ) -> bool {
        if serialized_key.is_empty() || serialized_value.is_empty() {
            return false;
        }
        // The application ID is the serialized key.
        self.app_id = serialized_key.to_vec();

        // The sender IDs and the registration ID come from the serialized
        // value.
        let Some(pos_equals) = find_byte(serialized_value, b'=') else {
            return false;
        };
        // It is valid for there to be no timestamp.
        let pos_hash = find_byte(serialized_value, SERIALIZED_VALIDATION_TIME_SEPARATOR);
        let senders = substr(serialized_value, 0, Some(pos_equals));
        let (registration_id_str, last_validated_str) = match pos_hash {
            Some(pos_hash) => {
                // C++ `pos_hash - pos_equals - 1` wraps around when the hash is
                // before the equals sign, and then the rest of the value is
                // taken.
                let count = if pos_hash > pos_equals {
                    Some(pos_hash - pos_equals - 1)
                } else {
                    None
                };
                (
                    substr(serialized_value, pos_equals + 1, count),
                    substr(serialized_value, pos_hash + 1, None),
                )
            }
            None => (substr(serialized_value, pos_equals + 1, None), &[][..]),
        };

        self.sender_ids = split_nonempty(senders, b',');
        if self.sender_ids.is_empty() || registration_id_str.is_empty() {
            self.sender_ids.clear();
            return false;
        }

        set_registration_id(registration_id, registration_id_str);

        // It is valid for the time to be missing: the default time is kept.
        if let Some(last_validated_ms) = string_to_int64(last_validated_str) {
            self.last_validated = Time::default() + TimeDelta::from_micros(last_validated_ms);
        }
        true
    }
}

impl InstanceIdTokenInfo {
    /// C++ `InstanceIDTokenInfo::GetType`.
    pub fn get_type(&self) -> RegistrationType {
        RegistrationType::InstanceIdToken
    }

    /// C++ `InstanceIDTokenInfo::GetSerializedKey`: the prefix `iid-`, then the
    /// application ID, the authorized entity and the scope, separated by
    /// commas. Multiple registrations are supported for Instance ID, so the key
    /// is based on all three.
    pub fn get_serialized_key(&self) -> Vec<u8> {
        debug_assert!(
            !self.app_id.contains(&SERIALIZED_KEY_SEPARATOR)
                && !self.authorized_entity.contains(&SERIALIZED_KEY_SEPARATOR)
                && !self.scope.contains(&SERIALIZED_KEY_SEPARATOR)
        );
        let mut out = INSTANCE_ID_SERIALIZATION_PREFIX.to_vec();
        out.extend_from_slice(c_str(&self.app_id));
        out.push(SERIALIZED_KEY_SEPARATOR);
        out.extend_from_slice(c_str(&self.authorized_entity));
        out.push(SERIALIZED_KEY_SEPARATOR);
        out.extend_from_slice(c_str(&self.scope));
        out
    }

    /// C++ `InstanceIDTokenInfo::GetSerializedValue`: the registration ID, `#`
    /// and the time of the last validation in microseconds.
    pub fn get_serialized_value(&self, registration_id: &[u8]) -> Vec<u8> {
        let mut out = registration_id.to_vec();
        out.push(SERIALIZED_VALIDATION_TIME_SEPARATOR);
        out.extend_from_slice(
            self.last_validated
                .since_origin()
                .in_micros()
                .to_string()
                .as_bytes(),
        );
        out
    }

    /// C++ `InstanceIDTokenInfo::Deserialize`. The time of the last validation
    /// is added to the current value, as in C++.
    pub fn deserialize(
        &mut self,
        serialized_key: &[u8],
        serialized_value: &[u8],
        registration_id: Option<&mut Vec<u8>>,
    ) -> bool {
        if serialized_key.is_empty() || serialized_value.is_empty() {
            return false;
        }
        if !serialized_key.starts_with(INSTANCE_ID_SERIALIZATION_PREFIX) {
            return false;
        }
        let fields = split_nonempty(
            substr(serialized_key, INSTANCE_ID_SERIALIZATION_PREFIX.len(), None),
            SERIALIZED_KEY_SEPARATOR,
        );
        let (app_id, authorized_entity, scope) = match fields.as_slice() {
            [app_id, authorized_entity, scope] => (app_id, authorized_entity, scope),
            _ => return false,
        };
        self.app_id = app_id.clone();
        self.authorized_entity = authorized_entity.clone();
        self.scope = scope.clone();

        // The registration ID and the last validation time come from the
        // serialized value.
        let (registration_id_str, last_validated_str) =
            match find_byte(serialized_value, SERIALIZED_VALIDATION_TIME_SEPARATOR) {
                Some(pos_hash) => (
                    substr(serialized_value, 0, Some(pos_hash)),
                    substr(serialized_value, pos_hash + 1, None),
                ),
                None => (serialized_value, &[][..]),
            };
        set_registration_id(registration_id, registration_id_str);

        // It is valid for the time to be missing: the current value is kept.
        if let Some(last_validated_ms) = string_to_int64(last_validated_str) {
            self.last_validated = self.last_validated + TimeDelta::from_micros(last_validated_ms);
        }
        true
    }
}

impl RegistrationInfo {
    /// C++ `RegistrationInfo::BuildFromString`: the registration for the
    /// serialized key and value, or `None` if they do not parse. The registration
    /// ID is written to `registration_id` if it is given.
    pub fn build_from_string(
        serialized_key: &[u8],
        serialized_value: &[u8],
        registration_id: Option<&mut Vec<u8>>,
    ) -> Option<RegistrationInfo> {
        let mut registration = if serialized_key.starts_with(INSTANCE_ID_SERIALIZATION_PREFIX) {
            RegistrationInfo::InstanceIdToken(InstanceIdTokenInfo::default())
        } else {
            RegistrationInfo::Gcm(GcmRegistrationInfo::default())
        };
        if !registration.deserialize(serialized_key, serialized_value, registration_id) {
            return None;
        }
        Some(registration)
    }

    /// The type of the registration. C++ `GetType`.
    pub fn get_type(&self) -> RegistrationType {
        match self {
            RegistrationInfo::Gcm(info) => info.get_type(),
            RegistrationInfo::InstanceIdToken(info) => info.get_type(),
        }
    }

    /// C++ `GetSerializedKey`.
    pub fn get_serialized_key(&self) -> Vec<u8> {
        match self {
            RegistrationInfo::Gcm(info) => info.get_serialized_key(),
            RegistrationInfo::InstanceIdToken(info) => info.get_serialized_key(),
        }
    }

    /// C++ `GetSerializedValue`.
    pub fn get_serialized_value(&self, registration_id: &[u8]) -> Vec<u8> {
        match self {
            RegistrationInfo::Gcm(info) => info.get_serialized_value(registration_id),
            RegistrationInfo::InstanceIdToken(info) => info.get_serialized_value(registration_id),
        }
    }

    /// C++ `Deserialize`.
    pub fn deserialize(
        &mut self,
        serialized_key: &[u8],
        serialized_value: &[u8],
        registration_id: Option<&mut Vec<u8>>,
    ) -> bool {
        match self {
            RegistrationInfo::Gcm(info) => {
                info.deserialize(serialized_key, serialized_value, registration_id)
            }
            RegistrationInfo::InstanceIdToken(info) => {
                info.deserialize(serialized_key, serialized_value, registration_id)
            }
        }
    }

    /// The application ID, the C++ `app_id` field of the base class.
    pub fn app_id(&self) -> &[u8] {
        match self {
            RegistrationInfo::Gcm(info) => &info.app_id,
            RegistrationInfo::InstanceIdToken(info) => &info.app_id,
        }
    }

    /// The time of the last validation, the C++ `last_validated` field of the
    /// base class.
    pub fn last_validated(&self) -> Time {
        match self {
            RegistrationInfo::Gcm(info) => info.last_validated,
            RegistrationInfo::InstanceIdToken(info) => info.last_validated,
        }
    }
}

impl GcmRegistrationInfo {
    /// C++ `GCMRegistrationInfo::FromRegistrationInfo`: the GCM registration,
    /// or `None` if the registration is of another type or absent.
    pub fn from_registration_info(info: Option<&RegistrationInfo>) -> Option<&GcmRegistrationInfo> {
        match info {
            Some(RegistrationInfo::Gcm(gcm)) => Some(gcm),
            _ => None,
        }
    }
}

impl InstanceIdTokenInfo {
    /// C++ `InstanceIDTokenInfo::FromRegistrationInfo`: the Instance ID token,
    /// or `None` if the registration is of another type or absent.
    pub fn from_registration_info(info: Option<&RegistrationInfo>) -> Option<&InstanceIdTokenInfo> {
        match info {
            Some(RegistrationInfo::InstanceIdToken(token)) => Some(token),
            _ => None,
        }
    }
}

/// C++ `RegistrationInfoComparer::operator()`: whether `a` sorts before `b`.
///
/// GCM registrations are sorted by application ID, and Instance ID tokens come
/// after GCM registrations with the same application ID. Instance ID tokens are
/// then sorted by authorized entity and scope.
pub fn registration_info_less(a: &RegistrationInfo, b: &RegistrationInfo) -> bool {
    match a.app_id().cmp(b.app_id()) {
        Ordering::Less => return true,
        Ordering::Greater => return false,
        Ordering::Equal => {}
    }
    match (a, b) {
        // Neither is an Instance ID token.
        (RegistrationInfo::Gcm(_), RegistrationInfo::Gcm(_)) => false,
        // A GCM registration sorts before an Instance ID token.
        (RegistrationInfo::Gcm(_), RegistrationInfo::InstanceIdToken(_)) => true,
        (RegistrationInfo::InstanceIdToken(_), RegistrationInfo::Gcm(_)) => false,
        (RegistrationInfo::InstanceIdToken(a), RegistrationInfo::InstanceIdToken(b)) => {
            match a.authorized_entity.cmp(&b.authorized_entity) {
                Ordering::Less => true,
                Ordering::Greater => false,
                Ordering::Equal => a.scope < b.scope,
            }
        }
    }
}

/// A [`RegistrationInfo`] as a key of [`RegistrationInfoMap`], ordered by
/// [`registration_info_less`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistrationInfoKey(pub RegistrationInfo);

impl Ord for RegistrationInfoKey {
    fn cmp(&self, other: &Self) -> Ordering {
        if registration_info_less(&self.0, &other.0) {
            Ordering::Less
        } else if registration_info_less(&other.0, &self.0) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl PartialOrd for RegistrationInfoKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// C++ `RegistrationInfoMap`: registrations and their registration IDs.
pub type RegistrationInfoMap = BTreeMap<RegistrationInfoKey, Vec<u8>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn gcm(app_id: &[u8], senders: &[&[u8]]) -> RegistrationInfo {
        RegistrationInfo::Gcm(GcmRegistrationInfo {
            app_id: app_id.to_vec(),
            last_validated: Time::default(),
            sender_ids: senders.iter().map(|s| s.to_vec()).collect(),
        })
    }

    fn iid(app_id: &[u8], entity: &[u8], scope: &[u8]) -> RegistrationInfo {
        RegistrationInfo::InstanceIdToken(InstanceIdTokenInfo {
            app_id: app_id.to_vec(),
            last_validated: Time::default(),
            authorized_entity: entity.to_vec(),
            scope: scope.to_vec(),
            time_to_live: TimeDelta::ZERO,
        })
    }

    #[test]
    fn gcm_round_trip() {
        let info = gcm(b"app", &[b"s1", b"s2"]);
        assert_eq!(RegistrationType::GcmRegistration, info.get_type());
        assert_eq!(b"app".to_vec(), info.get_serialized_key());
        let value = info.get_serialized_value(b"reg");
        assert_eq!(b"s1,s2=reg#0".to_vec(), value);
        let mut registration_id = Vec::new();
        let parsed =
            RegistrationInfo::build_from_string(b"app", &value, Some(&mut registration_id));
        assert_eq!(b"reg".to_vec(), registration_id);
        assert_eq!(Some(info), parsed);
    }

    #[test]
    fn gcm_serialized_value_needs_senders_and_id() {
        let no_senders = gcm(b"app", &[]);
        assert!(no_senders.get_serialized_value(b"reg").is_empty());
        let with_senders = gcm(b"app", &[b"s1"]);
        assert!(with_senders.get_serialized_value(b"").is_empty());
    }

    #[test]
    fn gcm_deserialize_rejects_bad_input() {
        assert!(RegistrationInfo::build_from_string(b"", b"s=r", None).is_none());
        assert!(RegistrationInfo::build_from_string(b"app", b"", None).is_none());
        assert!(RegistrationInfo::build_from_string(b"app", b"no-equals", None).is_none());
        assert!(RegistrationInfo::build_from_string(b"app", b"=reg", None).is_none());
        assert!(RegistrationInfo::build_from_string(b"app", b"s=", None).is_none());
    }

    #[test]
    fn gcm_timestamp_is_parsed() {
        let parsed = RegistrationInfo::build_from_string(b"app", b"s=reg#2000", None).unwrap();
        assert_eq!(
            Time::default() + TimeDelta::from_micros(2000),
            parsed.last_validated()
        );
        // A timestamp that is not a number keeps the default time.
        let parsed = RegistrationInfo::build_from_string(b"app", b"s=reg#x", None).unwrap();
        assert_eq!(Time::default(), parsed.last_validated());
    }

    #[test]
    fn gcm_hash_before_equals_takes_rest_of_value() {
        // C++ substr with a wrapped count takes the rest of the value.
        let parsed = RegistrationInfo::build_from_string(b"app", b"a#b=c", None).unwrap();
        match parsed {
            RegistrationInfo::Gcm(info) => {
                assert_eq!(vec![b"a#b".to_vec()], info.sender_ids);
            }
            RegistrationInfo::InstanceIdToken(_) => panic!("expected GCM"),
        }
    }

    #[test]
    fn iid_round_trip() {
        let info = iid(b"app", b"entity", b"GCM");
        assert_eq!(RegistrationType::InstanceIdToken, info.get_type());
        assert_eq!(b"iid-app,entity,GCM".to_vec(), info.get_serialized_key());
        let value = info.get_serialized_value(b"reg");
        assert_eq!(b"reg#0".to_vec(), value);
        let mut registration_id = Vec::new();
        let parsed = RegistrationInfo::build_from_string(
            &info.get_serialized_key(),
            &value,
            Some(&mut registration_id),
        );
        assert_eq!(b"reg".to_vec(), registration_id);
        assert_eq!(Some(info), parsed);
    }

    #[test]
    fn iid_key_needs_three_fields() {
        assert!(RegistrationInfo::build_from_string(b"iid-app,entity", b"r", None).is_none());
        assert!(RegistrationInfo::build_from_string(b"iid-app,entity,scope", b"r", None).is_some());
        // Empty fields are dropped, so this has only two.
        assert!(RegistrationInfo::build_from_string(b"iid-app,,scope", b"r", None).is_none());
    }

    #[test]
    fn comparer_orders_gcm_before_iid() {
        let gcm_a = gcm(b"a", &[b"s"]);
        let iid_a = iid(b"a", b"e", b"scope");
        assert!(registration_info_less(&gcm_a, &iid_a));
        assert!(!registration_info_less(&iid_a, &gcm_a));
        assert!(!registration_info_less(&gcm_a, &gcm(b"a", &[b"t"])));
        assert!(registration_info_less(
            &iid(b"a", b"e", b"x"),
            &iid(b"a", b"e", b"y")
        ));
        assert!(registration_info_less(
            &iid(b"a", b"d", b"z"),
            &iid(b"a", b"e", b"a")
        ));
        assert!(registration_info_less(
            &gcm(b"a", &[b"s"]),
            &gcm(b"b", &[b"s"])
        ));
    }

    #[test]
    fn map_keys_are_ordered_by_comparer() {
        let mut map: RegistrationInfoMap = RegistrationInfoMap::new();
        map.insert(RegistrationInfoKey(iid(b"a", b"e", b"s")), b"2".to_vec());
        map.insert(RegistrationInfoKey(gcm(b"a", &[b"s"])), b"1".to_vec());
        let values: Vec<Vec<u8>> = map.values().cloned().collect();
        assert_eq!(vec![b"1".to_vec(), b"2".to_vec()], values);
    }

    #[test]
    fn from_registration_info_checks_type() {
        let gcm_info = gcm(b"a", &[b"s"]);
        assert!(GcmRegistrationInfo::from_registration_info(Some(&gcm_info)).is_some());
        assert!(InstanceIdTokenInfo::from_registration_info(Some(&gcm_info)).is_none());
        assert!(GcmRegistrationInfo::from_registration_info(None).is_none());
    }
}

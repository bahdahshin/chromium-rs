// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/bio/enrollment.h` and `device/fido/bio/enrollment.cc`:
//! the requests and the responses of an authenticator that supports
//! authenticatorBioEnrollment (0x09, or the vendor command 0x40).
//!
//! The types of the response and the enums of the modality, the fingerprint
//! kind and the sample status are in `device_fido_s7::bio_enrollment`, which
//! the other slices use. This module adds the keys, the sub-commands, the
//! request builders, the parser and the encoder.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{CtapRequestCommand, PinUvAuthProtocol};
use device_fido_s3::pin::{PinEnvironment, TokenResponse};
use device_fido_s7::bio_enrollment::{
    BioEnrollmentFingerprintKind, BioEnrollmentModality, BioEnrollmentResponse,
    BioEnrollmentSampleStatus,
};

use crate::ctap2_device_operation::{cbor_bytes, AsCtapRequestValuePair};

/// `BioEnrollmentRequestKey`: the keys of the request map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BioEnrollmentRequestKey {
    Modality = 0x01,
    SubCommand = 0x02,
    SubCommandParams = 0x03,
    PinProtocol = 0x04,
    PinAuth = 0x05,
    GetModality = 0x06,
}

/// `BioEnrollmentSubCommand`: the sub-commands of the authenticatorBioEnrollment
/// command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BioEnrollmentSubCommand {
    EnrollBegin = 0x01,
    EnrollCaptureNextSample = 0x02,
    CancelCurrentEnrollment = 0x03,
    EnumerateEnrollments = 0x04,
    SetFriendlyName = 0x05,
    RemoveEnrollment = 0x06,
    GetFingerprintSensorInfo = 0x07,
}

/// `BioEnrollmentSubCommandParam`: the keys of the sub-command parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BioEnrollmentSubCommandParam {
    TemplateId = 0x01,
    TemplateFriendlyName = 0x02,
    TimeoutMilliseconds = 0x03,
}

/// `BioEnrollmentResponseKey`: the keys of the response map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BioEnrollmentResponseKey {
    Modality = 0x01,
    FingerprintKind = 0x02,
    MaxCaptureSamplesRequiredForEnroll = 0x03,
    TemplateId = 0x04,
    LastEnrollSampleStatus = 0x05,
    RemainingSamples = 0x06,
    TemplateInfos = 0x07,
    MaxTemplateFriendlyName = 0x08,
}

/// `BioEnrollmentTemplateInfoParam`: the keys of an enrolled template's map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BioEnrollmentTemplateInfoParam {
    TemplateId = 0x01,
    TemplateFriendlyName = 0x02,
}

/// `BioEnrollmentRequest::Version`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// `kDefault`: the standard command.
    Default,
    /// `kPreview`: the vendor command.
    Preview,
}

/// The enums of `device::BioEnrollmentModality`, `BioEnrollmentFingerprintKind`
/// and `BioEnrollmentSampleStatus`, from a byte as `ToBioEnrollmentEnum` does.
pub trait BioEnrollmentEnum: Sized {
    /// `ToBioEnrollmentEnum<T>(v)`: the enum with the value `v`, or `None` if
    /// `v` is out of range.
    fn from_byte(value: u8) -> Option<Self>;
}

impl BioEnrollmentEnum for BioEnrollmentModality {
    fn from_byte(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(BioEnrollmentModality::Fingerprint),
            _ => None,
        }
    }
}

impl BioEnrollmentEnum for BioEnrollmentFingerprintKind {
    fn from_byte(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(BioEnrollmentFingerprintKind::Touch),
            0x02 => Some(BioEnrollmentFingerprintKind::Swipe),
            _ => None,
        }
    }
}

impl BioEnrollmentEnum for BioEnrollmentSampleStatus {
    /// The C++ range is 0 to `kNoUserPresenceTransition`, and accepts the
    /// value 0x0C, which is not an enumerator. This type has no value for it,
    /// so it is rejected here.
    fn from_byte(value: u8) -> Option<Self> {
        match value {
            0x00 => Some(BioEnrollmentSampleStatus::Good),
            0x01 => Some(BioEnrollmentSampleStatus::TooHigh),
            0x02 => Some(BioEnrollmentSampleStatus::TooLow),
            0x03 => Some(BioEnrollmentSampleStatus::TooLeft),
            0x04 => Some(BioEnrollmentSampleStatus::TooRight),
            0x05 => Some(BioEnrollmentSampleStatus::TooFast),
            0x06 => Some(BioEnrollmentSampleStatus::TooSlow),
            0x07 => Some(BioEnrollmentSampleStatus::PoorQuality),
            0x08 => Some(BioEnrollmentSampleStatus::TooSkewed),
            0x09 => Some(BioEnrollmentSampleStatus::TooShort),
            0x0A => Some(BioEnrollmentSampleStatus::MergeFailure),
            0x0B => Some(BioEnrollmentSampleStatus::Exists),
            0x0D => Some(BioEnrollmentSampleStatus::NoUserActivity),
            0x0E => Some(BioEnrollmentSampleStatus::NoUserPresenceTransition),
            _ => None,
        }
    }
}

/// `ToBioEnrollmentEnum<T>(uint8_t v)`.
pub fn to_bio_enrollment_enum<T: BioEnrollmentEnum>(value: u8) -> Option<T> {
    T::from_byte(value)
}

/// `BioEnrollmentRequest`: a request to the authenticatorBioEnrollment command.
/// The requests are built with the `for_*` functions.
#[derive(Clone, Debug, PartialEq)]
pub struct BioEnrollmentRequest {
    pub version: Version,
    pub modality: Option<BioEnrollmentModality>,
    pub subcommand: Option<BioEnrollmentSubCommand>,
    pub params: Option<MapValue>,
    pub pin_protocol: Option<PinUvAuthProtocol>,
    pub pin_auth: Option<Vec<u8>>,
    pub get_modality: Option<bool>,
}

impl BioEnrollmentRequest {
    /// `BioEnrollmentRequest(Version)`: a request with no fields set.
    fn new(version: Version) -> Self {
        Self {
            version,
            modality: None,
            subcommand: None,
            params: None,
            pin_protocol: None,
            pin_auth: None,
            get_modality: None,
        }
    }

    /// `ForGetModality()`.
    pub fn for_get_modality(version: Version) -> Self {
        let mut request = Self::new(version);
        request.get_modality = Some(true);
        request
    }

    /// `ForGetSensorInfo()`.
    pub fn for_get_sensor_info(version: Version) -> Self {
        let mut request = Self::new(version);
        request.modality = Some(BioEnrollmentModality::Fingerprint);
        request.subcommand = Some(BioEnrollmentSubCommand::GetFingerprintSensorInfo);
        request
    }

    /// `ForEnrollBegin()`.
    pub fn for_enroll_begin<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
    ) -> Self {
        let mut request = Self::new(version);
        request.subcommand = Some(BioEnrollmentSubCommand::EnrollBegin);
        set_pin_auth(&mut request, env, token);
        request
    }

    /// `ForEnrollNextSample()`.
    pub fn for_enroll_next_sample<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        template_id: Vec<u8>,
    ) -> Self {
        let mut request = Self::new(version);
        request.subcommand = Some(BioEnrollmentSubCommand::EnrollCaptureNextSample);
        let mut params = MapValue::new();
        params.insert(
            Value::Integer(i64::from(BioEnrollmentSubCommandParam::TemplateId as u8)),
            Value::ByteString(template_id),
        );
        request.params = Some(params);
        set_pin_auth(&mut request, env, token);
        request
    }

    /// `ForCancel()`.
    pub fn for_cancel(version: Version) -> Self {
        let mut request = Self::new(version);
        request.modality = Some(BioEnrollmentModality::Fingerprint);
        request.subcommand = Some(BioEnrollmentSubCommand::CancelCurrentEnrollment);
        request
    }

    /// `ForEnumerate()`.
    pub fn for_enumerate<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
    ) -> Self {
        let mut request = Self::new(version);
        request.subcommand = Some(BioEnrollmentSubCommand::EnumerateEnrollments);
        set_pin_auth(&mut request, env, token);
        request
    }

    /// `ForRename()`: sets the friendly name of the template `id`.
    pub fn for_rename<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        id: Vec<u8>,
        name: String,
    ) -> Self {
        let mut request = Self::new(version);
        request.subcommand = Some(BioEnrollmentSubCommand::SetFriendlyName);
        let mut params = MapValue::new();
        params.insert(
            Value::Integer(i64::from(BioEnrollmentSubCommandParam::TemplateId as u8)),
            Value::ByteString(id),
        );
        params.insert(
            Value::Integer(i64::from(
                BioEnrollmentSubCommandParam::TemplateFriendlyName as u8,
            )),
            Value::String(name),
        );
        request.params = Some(params);
        set_pin_auth(&mut request, env, token);
        request
    }

    /// `ForDelete()`: removes the template `id`.
    pub fn for_delete<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        id: Vec<u8>,
    ) -> Self {
        let mut request = Self::new(version);
        request.subcommand = Some(BioEnrollmentSubCommand::RemoveEnrollment);
        let mut params = MapValue::new();
        params.insert(
            Value::Integer(i64::from(BioEnrollmentSubCommandParam::TemplateId as u8)),
            Value::ByteString(id),
        );
        request.params = Some(params);
        set_pin_auth(&mut request, env, token);
        request
    }
}

/// `SetPinAuth()`: sets the modality, and signs the modality, the sub-command
/// and the parameters with the PIN token.
fn set_pin_auth<K>(
    request: &mut BioEnrollmentRequest,
    env: &dyn PinEnvironment<K>,
    token: &TokenResponse,
) {
    request.modality = Some(BioEnrollmentModality::Fingerprint);

    let mut pin_auth = match &request.params {
        Some(params) => cbor_bytes(&Value::Map(params.clone())).unwrap_or_default(),
        None => Vec::new(),
    };
    if let Some(subcommand) = request.subcommand {
        pin_auth.insert(0, subcommand as u8);
    }
    pin_auth.insert(0, BioEnrollmentModality::Fingerprint as u8);

    let (protocol, auth) = token.pin_auth(env, &pin_auth);
    request.pin_protocol = Some(protocol);
    request.pin_auth = Some(auth);
}

/// `BioEnrollmentResponse::Parse()`: parses the response map. A response that
/// is absent is an empty response, as the C++ comment says, and a value that
/// is not of the expected type or range makes the whole response invalid.
pub fn parse_bio_enrollment_response(
    cbor_response: Option<&Value>,
) -> Option<BioEnrollmentResponse> {
    let mut response = BioEnrollmentResponse::default();

    // This is expected for subcommands that do not return a CBOR object.
    let Some(cbor_response) = cbor_response else {
        return Some(response);
    };
    if !cbor_response.is_map() {
        return None;
    }
    let response_map = cbor_response.get_map();
    let key = |k: BioEnrollmentResponseKey| Value::Integer(i64::from(k as u8));

    // modality
    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::Modality)) {
        if !value.is_unsigned() {
            return None;
        }
        response.modality = Some(to_bio_enrollment_enum(value.get_unsigned() as u8)?);
    }

    // fingerprint kind
    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::FingerprintKind)) {
        if !value.is_unsigned() {
            return None;
        }
        response.fingerprint_kind = Some(to_bio_enrollment_enum(value.get_unsigned() as u8)?);
    }

    // max captures required for enroll
    if let Some(value) = response_map.get(&key(
        BioEnrollmentResponseKey::MaxCaptureSamplesRequiredForEnroll,
    )) {
        if !value.is_unsigned() {
            return None;
        }
        response.max_samples_for_enroll = Some(u8::try_from(value.get_unsigned()).ok()?);
    }

    // template id
    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::TemplateId)) {
        if !value.is_bytestring() {
            return None;
        }
        response.template_id = Some(value.get_bytestring().to_vec());
    }

    // last enroll sample status
    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::LastEnrollSampleStatus)) {
        if !value.is_unsigned() {
            return None;
        }
        response.last_status = Some(to_bio_enrollment_enum(value.get_unsigned() as u8)?);
    }

    // remaining samples
    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::RemainingSamples)) {
        if !value.is_unsigned() {
            return None;
        }
        response.remaining_samples = Some(u8::try_from(value.get_unsigned()).ok()?);
    }

    // enumerated template infos
    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::TemplateInfos)) {
        if !value.is_array() {
            return None;
        }
        let mut template_infos = std::collections::BTreeMap::new();
        for bio_template in value.get_array() {
            if !bio_template.is_map() {
                return None;
            }
            let template_map = bio_template.get_map();

            // id (required)
            let id_key =
                Value::Integer(i64::from(BioEnrollmentTemplateInfoParam::TemplateId as u8));
            let id = match template_map.get(&id_key) {
                Some(id) if id.is_bytestring() => id.get_bytestring().to_vec(),
                _ => return None,
            };
            if template_infos.contains_key(&id) {
                // Found an existing ID, so the response is invalid.
                return None;
            }

            // name (optional)
            let name_key = Value::Integer(i64::from(
                BioEnrollmentTemplateInfoParam::TemplateFriendlyName as u8,
            ));
            let name = match template_map.get(&name_key) {
                None => String::new(),
                Some(name) if name.is_string() => name.get_string().to_string(),
                Some(_) => return None,
            };
            template_infos.insert(id, name);
        }
        response.template_infos = Some(template_infos);
    }

    if let Some(value) = response_map.get(&key(BioEnrollmentResponseKey::MaxTemplateFriendlyName)) {
        if !value.is_unsigned() {
            return None;
        }
        response.max_template_friendly_name = Some(u32::try_from(value.get_unsigned()).ok()?);
    }

    Some(response)
}

/// `BioEnrollmentResponse::operator==`. It compares the fields that the C++
/// operator compares, which leaves out `max_template_friendly_name`.
pub fn bio_enrollment_response_eq(a: &BioEnrollmentResponse, b: &BioEnrollmentResponse) -> bool {
    a.modality == b.modality
        && a.fingerprint_kind == b.fingerprint_kind
        && a.max_samples_for_enroll == b.max_samples_for_enroll
        && a.template_id == b.template_id
        && a.last_status == b.last_status
        && a.remaining_samples == b.remaining_samples
        && a.template_infos == b.template_infos
}

/// `AsCTAPRequestValuePair(const BioEnrollmentRequest&)`: the command, and the
/// CBOR map of the fields that are set.
pub fn as_ctap_request_value_pair(
    request: &BioEnrollmentRequest,
) -> (CtapRequestCommand, Option<Value>) {
    let mut map = MapValue::new();
    let key = |k: BioEnrollmentRequestKey| Value::Integer(i64::from(k as u8));
    let int = |v: u8| Value::Integer(i64::from(v));

    if let Some(modality) = request.modality {
        map.insert(key(BioEnrollmentRequestKey::Modality), int(modality as u8));
    }
    if let Some(subcommand) = request.subcommand {
        map.insert(
            key(BioEnrollmentRequestKey::SubCommand),
            int(subcommand as u8),
        );
    }
    if let Some(params) = &request.params {
        map.insert(
            key(BioEnrollmentRequestKey::SubCommandParams),
            Value::Map(params.clone()),
        );
    }
    if let Some(pin_protocol) = request.pin_protocol {
        map.insert(
            key(BioEnrollmentRequestKey::PinProtocol),
            int(pin_protocol as u8),
        );
    }
    if let Some(pin_auth) = &request.pin_auth {
        map.insert(
            key(BioEnrollmentRequestKey::PinAuth),
            Value::ByteString(pin_auth.clone()),
        );
    }
    if let Some(get_modality) = request.get_modality {
        map.insert(
            key(BioEnrollmentRequestKey::GetModality),
            Value::Bool(get_modality),
        );
    }

    let command = match request.version {
        Version::Default => CtapRequestCommand::AuthenticatorBioEnrollment,
        Version::Preview => CtapRequestCommand::AuthenticatorBioEnrollmentPreview,
    };
    (command, Some(Value::Map(map)))
}

impl AsCtapRequestValuePair for BioEnrollmentRequest {
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>) {
        as_ctap_request_value_pair(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(v: i64) -> Value {
        Value::Integer(v)
    }

    fn map(entries: Vec<(i64, Value)>) -> Value {
        let mut map = MapValue::new();
        for (key, value) in entries {
            map.insert(Value::Integer(key), value);
        }
        Value::Map(map)
    }

    #[test]
    fn absent_response_is_empty() {
        assert_eq!(
            parse_bio_enrollment_response(None),
            Some(BioEnrollmentResponse::default())
        );
    }

    #[test]
    fn non_map_response_is_rejected() {
        assert_eq!(parse_bio_enrollment_response(Some(&int(1))), None);
    }

    #[test]
    fn modality_and_remaining_samples_are_read() {
        let value = map(vec![(0x01, int(1)), (0x06, int(3))]);
        let response =
            parse_bio_enrollment_response(Some(&value)).expect("the response should parse");
        assert_eq!(response.modality, Some(BioEnrollmentModality::Fingerprint));
        assert_eq!(response.remaining_samples, Some(3));
        assert_eq!(response.last_status, None);
    }

    #[test]
    fn unknown_modality_is_rejected() {
        let value = map(vec![(0x01, int(2))]);
        assert_eq!(parse_bio_enrollment_response(Some(&value)), None);
    }

    #[test]
    fn remaining_samples_above_255_are_rejected() {
        let value = map(vec![(0x06, int(256))]);
        assert_eq!(parse_bio_enrollment_response(Some(&value)), None);
    }

    #[test]
    fn sample_status_zero_x0c_is_rejected() {
        let value = map(vec![(0x05, int(0x0C))]);
        assert_eq!(parse_bio_enrollment_response(Some(&value)), None);
    }

    #[test]
    fn template_name_defaults_to_empty_and_duplicate_ids_are_rejected() {
        let template = map(vec![(0x01, Value::ByteString(vec![1, 2]))]);
        let value = map(vec![(0x07, Value::Array(vec![template.clone()]))]);
        let response =
            parse_bio_enrollment_response(Some(&value)).expect("the response should parse");
        let infos = response.template_infos.expect("template infos");
        assert_eq!(infos.get(&vec![1u8, 2u8]).map(String::as_str), Some(""));

        let duplicated = map(vec![(0x07, Value::Array(vec![template.clone(), template]))]);
        assert_eq!(parse_bio_enrollment_response(Some(&duplicated)), None);
    }

    #[test]
    fn sensor_info_request_encodes_modality_and_subcommand() {
        let request = BioEnrollmentRequest::for_get_sensor_info(Version::Default);
        let (command, payload) = as_ctap_request_value_pair(&request);
        assert_eq!(command, CtapRequestCommand::AuthenticatorBioEnrollment);
        assert_eq!(payload, Some(map(vec![(0x01, int(1)), (0x02, int(7))])));
    }

    #[test]
    fn cancel_request_uses_preview_command_in_preview_version() {
        let request = BioEnrollmentRequest::for_cancel(Version::Preview);
        let (command, payload) = as_ctap_request_value_pair(&request);
        assert_eq!(
            command,
            CtapRequestCommand::AuthenticatorBioEnrollmentPreview
        );
        assert_eq!(payload, Some(map(vec![(0x01, int(1)), (0x02, int(3))])));
    }
}

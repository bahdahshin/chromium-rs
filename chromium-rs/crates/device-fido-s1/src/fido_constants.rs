// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/public/fido_constants.h` and `fido_constants.cc`: the
//! CTAP, U2F, HID, BLE and caBLE constants, the enums of the protocols, and
//! the string keys of their CBOR maps.
//!
//! The C++ `enum class` values are Rust enums with the C++ names, without the
//! leading `k`. Where C++ gives two names the same value (`kMinValue` and the
//! like), the second name is an associated constant. The C++ spelling is kept
//! in names that are misspelt in the C++, such as `Ctap2ErrProcesssing`.
//!
//! `operator<<` is [`fmt::Display`]. The C++ `std::hex` output is the same
//! as the `{:x}` format.

use std::fmt;

use chromium_base::time::TimeDelta;

use crate::fido_types::{CredentialType, Ctap2Version};

/// `kU2fChallengeParamLength`.
pub const U2F_CHALLENGE_PARAM_LENGTH: usize = 32;
/// `kU2fApplicationParamLength`.
pub const U2F_APPLICATION_PARAM_LENGTH: usize = 32;
/// `kU2fKeyHandleLengthOffset`.
pub const U2F_KEY_HANDLE_LENGTH_OFFSET: usize = 66;
/// `kU2fKeyHandleOffset`.
pub const U2F_KEY_HANDLE_OFFSET: usize = 67;
/// `kClientDataHashLength`: the SHA-256 hash of the client data JSON.
pub const CLIENT_DATA_HASH_LENGTH: usize = 32;
/// `kRpIdHashLength`: the SHA-256 hash of the RP ID.
pub const RP_ID_HASH_LENGTH: usize = 32;
/// `kMaxPRFInputSize`.
pub const MAX_PRF_INPUT_SIZE: usize = 256;
/// `kLargeBlobKeyLength`.
pub const LARGE_BLOB_KEY_LENGTH: usize = 32;
/// `kMaxLargeBlobReadSize`: 1 MiB, the maximum uncompressed large blob that
/// is read from an authenticator.
pub const MAX_LARGE_BLOB_READ_SIZE: usize = 1024 * 1024;
/// `kUserHandleMaxLength`.
pub const USER_HANDLE_MAX_LENGTH: usize = 64;

// `static_assert(kU2fApplicationParamLength == kRpIdHashLength)`.
const _: () = assert!(U2F_APPLICATION_PARAM_LENGTH == RP_ID_HASH_LENGTH);

/// `kFlagsLength`.
pub const FLAGS_LENGTH: usize = 1;
/// `kSignCounterLength`: a 32-bit big-endian counter.
pub const SIGN_COUNTER_LENGTH: usize = 4;
/// `kAaguidLength`.
pub const AAGUID_LENGTH: usize = 16;
/// `kCredentialIdLengthLength`: a 16-bit big-endian length.
pub const CREDENTIAL_ID_LENGTH_LENGTH: usize = 2;
/// `kP256X962Length`: the type byte, and the x and y coordinates.
pub const P256_X962_LENGTH: usize = 1 + 32 + 32;
/// `kMinPinLength`.
pub const MIN_PIN_LENGTH: u32 = 4;
/// `kDefaultMaxTemplateFriendlyName`.
pub const DEFAULT_MAX_TEMPLATE_FRIENDLY_NAME: u32 = 64;

/// `CtapDeviceResponseCode`. The C++ `kCtap2ErrExtensionFirst` has the same
/// value as `kCtap2ErrFallbackUrlProcessed`, so it is the constant
/// [`CTAP2_ERR_EXTENSION_FIRST`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CtapDeviceResponseCode {
    Success = 0x00,
    Ctap1ErrInvalidCommand = 0x01,
    Ctap1ErrInvalidParameter = 0x02,
    Ctap1ErrInvalidLength = 0x03,
    Ctap1ErrInvalidSeq = 0x04,
    Ctap1ErrTimeout = 0x05,
    Ctap1ErrChannelBusy = 0x06,
    Ctap1ErrLockRequired = 0x0A,
    Ctap1ErrInvalidChannel = 0x0B,
    Ctap2ErrCborUnexpectedType = 0x11,
    Ctap2ErrInvalidCbor = 0x12,
    Ctap2ErrMissingParameter = 0x14,
    Ctap2ErrLimitExceeded = 0x15,
    Ctap2ErrUnsupportedExtension = 0x16,
    Ctap2ErrFpDatabaseFull = 0x17,
    Ctap2ErrLargeBlobStorageFull = 0x18,
    Ctap2ErrCredentialExcluded = 0x19,
    Ctap2ErrProcesssing = 0x21,
    Ctap2ErrInvalidCredential = 0x22,
    Ctap2ErrUserActionPending = 0x23,
    Ctap2ErrOperationPending = 0x24,
    Ctap2ErrNoOperations = 0x25,
    Ctap2ErrUnsupportedAlgorithm = 0x26,
    Ctap2ErrOperationDenied = 0x27,
    Ctap2ErrKeyStoreFull = 0x28,
    Ctap2ErrNotBusy = 0x29,
    Ctap2ErrNoOperationPending = 0x2A,
    Ctap2ErrUnsupportedOption = 0x2B,
    Ctap2ErrInvalidOption = 0x2C,
    Ctap2ErrKeepAliveCancel = 0x2D,
    Ctap2ErrNoCredentials = 0x2E,
    Ctap2ErrUserActionTimeout = 0x2F,
    Ctap2ErrNotAllowed = 0x30,
    Ctap2ErrPinInvalid = 0x31,
    Ctap2ErrPinBlocked = 0x32,
    Ctap2ErrPinAuthInvalid = 0x33,
    Ctap2ErrPinAuthBlocked = 0x34,
    Ctap2ErrPinNotSet = 0x35,
    Ctap2ErrPinRequired = 0x36,
    Ctap2ErrPinPolicyViolation = 0x37,
    Ctap2ErrPinTokenExpired = 0x38,
    Ctap2ErrRequestTooLarge = 0x39,
    Ctap2ErrActionTimeout = 0x3A,
    Ctap2ErrUpRequired = 0x3B,
    Ctap2ErrUvBlocked = 0x3C,
    Ctap2ErrIntegrityFailure = 0x3D,
    Ctap2ErrInvalidSubcommand = 0x3E,
    Ctap2ErrUvInvalid = 0x3F,
    Ctap2ErrUnauthorizedPermission = 0x40,
    Ctap2ErrOther = 0x7F,
    Ctap2ErrSpecLast = 0xDF,
    /// `kCtap2ErrFallbackUrlProcessed`, which is also `kCtap2ErrExtensionFirst`.
    Ctap2ErrFallbackUrlProcessed = 0xE0,
    Ctap2ErrExtensionLast = 0xEF,
    Ctap2ErrVendorFirst = 0xF0,
    Ctap2ErrVendorLast = 0xFF,
}

/// `kCtap2ErrExtensionFirst`. Equal to `Ctap2ErrFallbackUrlProcessed`.
pub const CTAP2_ERR_EXTENSION_FIRST: CtapDeviceResponseCode =
    CtapDeviceResponseCode::Ctap2ErrFallbackUrlProcessed;

/// `kCtapResponseCodeList`: the response codes that the protocol defines.
pub const CTAP_RESPONSE_CODE_LIST: &[u8] = &[
    CtapDeviceResponseCode::Success as u8,
    CtapDeviceResponseCode::Ctap1ErrInvalidCommand as u8,
    CtapDeviceResponseCode::Ctap1ErrInvalidParameter as u8,
    CtapDeviceResponseCode::Ctap1ErrInvalidLength as u8,
    CtapDeviceResponseCode::Ctap1ErrInvalidSeq as u8,
    CtapDeviceResponseCode::Ctap1ErrTimeout as u8,
    CtapDeviceResponseCode::Ctap1ErrChannelBusy as u8,
    CtapDeviceResponseCode::Ctap1ErrLockRequired as u8,
    CtapDeviceResponseCode::Ctap1ErrInvalidChannel as u8,
    CtapDeviceResponseCode::Ctap2ErrCborUnexpectedType as u8,
    CtapDeviceResponseCode::Ctap2ErrInvalidCbor as u8,
    CtapDeviceResponseCode::Ctap2ErrMissingParameter as u8,
    CtapDeviceResponseCode::Ctap2ErrLimitExceeded as u8,
    CtapDeviceResponseCode::Ctap2ErrUnsupportedExtension as u8,
    CtapDeviceResponseCode::Ctap2ErrFpDatabaseFull as u8,
    CtapDeviceResponseCode::Ctap2ErrLargeBlobStorageFull as u8,
    CtapDeviceResponseCode::Ctap2ErrCredentialExcluded as u8,
    CtapDeviceResponseCode::Ctap2ErrProcesssing as u8,
    CtapDeviceResponseCode::Ctap2ErrInvalidCredential as u8,
    CtapDeviceResponseCode::Ctap2ErrUserActionPending as u8,
    CtapDeviceResponseCode::Ctap2ErrOperationPending as u8,
    CtapDeviceResponseCode::Ctap2ErrNoOperations as u8,
    CtapDeviceResponseCode::Ctap2ErrUnsupportedAlgorithm as u8,
    CtapDeviceResponseCode::Ctap2ErrOperationDenied as u8,
    CtapDeviceResponseCode::Ctap2ErrKeyStoreFull as u8,
    CtapDeviceResponseCode::Ctap2ErrNotBusy as u8,
    CtapDeviceResponseCode::Ctap2ErrNoOperationPending as u8,
    CtapDeviceResponseCode::Ctap2ErrUnsupportedOption as u8,
    CtapDeviceResponseCode::Ctap2ErrInvalidOption as u8,
    CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel as u8,
    CtapDeviceResponseCode::Ctap2ErrNoCredentials as u8,
    CtapDeviceResponseCode::Ctap2ErrUserActionTimeout as u8,
    CtapDeviceResponseCode::Ctap2ErrNotAllowed as u8,
    CtapDeviceResponseCode::Ctap2ErrPinInvalid as u8,
    CtapDeviceResponseCode::Ctap2ErrPinBlocked as u8,
    CtapDeviceResponseCode::Ctap2ErrPinAuthInvalid as u8,
    CtapDeviceResponseCode::Ctap2ErrPinAuthBlocked as u8,
    CtapDeviceResponseCode::Ctap2ErrPinNotSet as u8,
    CtapDeviceResponseCode::Ctap2ErrPinRequired as u8,
    CtapDeviceResponseCode::Ctap2ErrPinPolicyViolation as u8,
    CtapDeviceResponseCode::Ctap2ErrPinTokenExpired as u8,
    CtapDeviceResponseCode::Ctap2ErrRequestTooLarge as u8,
    CtapDeviceResponseCode::Ctap2ErrActionTimeout as u8,
    CtapDeviceResponseCode::Ctap2ErrUpRequired as u8,
    CtapDeviceResponseCode::Ctap2ErrUvBlocked as u8,
    CtapDeviceResponseCode::Ctap2ErrIntegrityFailure as u8,
    CtapDeviceResponseCode::Ctap2ErrInvalidSubcommand as u8,
    CtapDeviceResponseCode::Ctap2ErrUvInvalid as u8,
    CtapDeviceResponseCode::Ctap2ErrUnauthorizedPermission as u8,
    CtapDeviceResponseCode::Ctap2ErrOther as u8,
    CtapDeviceResponseCode::Ctap2ErrSpecLast as u8,
    CTAP2_ERR_EXTENSION_FIRST as u8,
    CtapDeviceResponseCode::Ctap2ErrExtensionLast as u8,
    CtapDeviceResponseCode::Ctap2ErrVendorFirst as u8,
    CtapDeviceResponseCode::Ctap2ErrVendorLast as u8,
];

/// `CtapDeviceResponseCodeName`: the C++ name of a response code.
fn ctap_device_response_code_name(code: CtapDeviceResponseCode) -> &'static str {
    match code {
        CtapDeviceResponseCode::Success => "kSuccess",
        CtapDeviceResponseCode::Ctap1ErrInvalidCommand => "kCtap1ErrInvalidCommand",
        CtapDeviceResponseCode::Ctap1ErrInvalidParameter => "kCtap1ErrInvalidParameter",
        CtapDeviceResponseCode::Ctap1ErrInvalidLength => "kCtap1ErrInvalidLength",
        CtapDeviceResponseCode::Ctap1ErrInvalidSeq => "kCtap1ErrInvalidSeq",
        CtapDeviceResponseCode::Ctap1ErrTimeout => "kCtap1ErrTimeout",
        CtapDeviceResponseCode::Ctap1ErrChannelBusy => "kCtap1ErrChannelBusy",
        CtapDeviceResponseCode::Ctap1ErrLockRequired => "kCtap1ErrLockRequired",
        CtapDeviceResponseCode::Ctap1ErrInvalidChannel => "kCtap1ErrInvalidChannel",
        CtapDeviceResponseCode::Ctap2ErrCborUnexpectedType => "kCtap2ErrCBORUnexpectedType",
        CtapDeviceResponseCode::Ctap2ErrInvalidCbor => "kCtap2ErrInvalidCBOR",
        CtapDeviceResponseCode::Ctap2ErrMissingParameter => "kCtap2ErrMissingParameter",
        CtapDeviceResponseCode::Ctap2ErrLimitExceeded => "kCtap2ErrLimitExceeded",
        CtapDeviceResponseCode::Ctap2ErrUnsupportedExtension => "kCtap2ErrUnsupportedExtension",
        CtapDeviceResponseCode::Ctap2ErrFpDatabaseFull => "kCtap2ErrFpDatabaseFull",
        CtapDeviceResponseCode::Ctap2ErrLargeBlobStorageFull => "kCtap2ErrLargeBlobStorageFull",
        CtapDeviceResponseCode::Ctap2ErrCredentialExcluded => "kCtap2ErrCredentialExcluded",
        CtapDeviceResponseCode::Ctap2ErrProcesssing => "kCtap2ErrProcesssing",
        CtapDeviceResponseCode::Ctap2ErrInvalidCredential => "kCtap2ErrInvalidCredential",
        CtapDeviceResponseCode::Ctap2ErrUserActionPending => "kCtap2ErrUserActionPending",
        CtapDeviceResponseCode::Ctap2ErrOperationPending => "kCtap2ErrOperationPending",
        CtapDeviceResponseCode::Ctap2ErrNoOperations => "kCtap2ErrNoOperations",
        CtapDeviceResponseCode::Ctap2ErrUnsupportedAlgorithm => "kCtap2ErrUnsupportedAlgorithm",
        CtapDeviceResponseCode::Ctap2ErrOperationDenied => "kCtap2ErrOperationDenied",
        CtapDeviceResponseCode::Ctap2ErrKeyStoreFull => "kCtap2ErrKeyStoreFull",
        CtapDeviceResponseCode::Ctap2ErrNotBusy => "kCtap2ErrNotBusy",
        CtapDeviceResponseCode::Ctap2ErrNoOperationPending => "kCtap2ErrNoOperationPending",
        CtapDeviceResponseCode::Ctap2ErrUnsupportedOption => "kCtap2ErrUnsupportedOption",
        CtapDeviceResponseCode::Ctap2ErrInvalidOption => "kCtap2ErrInvalidOption",
        CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel => "kCtap2ErrKeepAliveCancel",
        CtapDeviceResponseCode::Ctap2ErrNoCredentials => "kCtap2ErrNoCredentials",
        CtapDeviceResponseCode::Ctap2ErrUserActionTimeout => "kCtap2ErrUserActionTimeout",
        CtapDeviceResponseCode::Ctap2ErrNotAllowed => "kCtap2ErrNotAllowed",
        CtapDeviceResponseCode::Ctap2ErrPinInvalid => "kCtap2ErrPinInvalid",
        CtapDeviceResponseCode::Ctap2ErrPinBlocked => "kCtap2ErrPinBlocked",
        CtapDeviceResponseCode::Ctap2ErrPinAuthInvalid => "kCtap2ErrPinAuthInvalid",
        CtapDeviceResponseCode::Ctap2ErrPinAuthBlocked => "kCtap2ErrPinAuthBlocked",
        CtapDeviceResponseCode::Ctap2ErrPinNotSet => "kCtap2ErrPinNotSet",
        CtapDeviceResponseCode::Ctap2ErrPinRequired => "kCtap2ErrPinRequired",
        CtapDeviceResponseCode::Ctap2ErrPinPolicyViolation => "kCtap2ErrPinPolicyViolation",
        CtapDeviceResponseCode::Ctap2ErrPinTokenExpired => "kCtap2ErrPinTokenExpired",
        CtapDeviceResponseCode::Ctap2ErrRequestTooLarge => "kCtap2ErrRequestTooLarge",
        CtapDeviceResponseCode::Ctap2ErrActionTimeout => "kCtap2ErrActionTimeout",
        CtapDeviceResponseCode::Ctap2ErrUpRequired => "kCtap2ErrUpRequired",
        CtapDeviceResponseCode::Ctap2ErrUvBlocked => "kCtap2ErrUvBlocked",
        CtapDeviceResponseCode::Ctap2ErrIntegrityFailure => "kCtap2ErrIntegrityFailure",
        CtapDeviceResponseCode::Ctap2ErrInvalidSubcommand => "kCtap2ErrInvalidSubcommand",
        CtapDeviceResponseCode::Ctap2ErrUvInvalid => "kCtap2ErrUvInvalid",
        CtapDeviceResponseCode::Ctap2ErrUnauthorizedPermission => "kCtap2ErrUnauthorizedPermission",
        CtapDeviceResponseCode::Ctap2ErrOther => "kCtap2ErrOther",
        CtapDeviceResponseCode::Ctap2ErrSpecLast => "kCtap2ErrSpecLast",
        CtapDeviceResponseCode::Ctap2ErrFallbackUrlProcessed => "kCtap2ErrFallbackUrlProcessed",
        CtapDeviceResponseCode::Ctap2ErrExtensionLast => "kCtap2ErrExtensionLast",
        CtapDeviceResponseCode::Ctap2ErrVendorFirst => "kCtap2ErrVendorFirst",
        CtapDeviceResponseCode::Ctap2ErrVendorLast => "kCtap2ErrVendorLast",
    }
}

impl fmt::Display for CtapDeviceResponseCode {
    /// `operator<<(std::ostream&, CtapDeviceResponseCode)`: `0x<hex> (<name>)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "0x{:x} ({})",
            *self as u8,
            ctap_device_response_code_name(*self)
        )
    }
}

/// `GetFidoHidDeviceCommandList`: the HID commands, in the order of the C++.
pub const fn get_fido_hid_device_command_list() -> [FidoHidDeviceCommand; 9] {
    [
        FidoHidDeviceCommand::Msg,
        FidoHidDeviceCommand::Cbor,
        FidoHidDeviceCommand::Init,
        FidoHidDeviceCommand::Ping,
        FidoHidDeviceCommand::Cancel,
        FidoHidDeviceCommand::Error,
        FidoHidDeviceCommand::KeepAlive,
        FidoHidDeviceCommand::Wink,
        FidoHidDeviceCommand::Lock,
    ]
}

/// `FidoHidDeviceCommand`: the CTAPHID commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FidoHidDeviceCommand {
    Msg = 0x03,
    Cbor = 0x10,
    Init = 0x06,
    Ping = 0x01,
    Cancel = 0x11,
    Error = 0x3F,
    KeepAlive = 0x3B,
    Wink = 0x08,
    Lock = 0x04,
}

/// `FidoBleDeviceCommand`. The U2F BLE device has no cancel command, but
/// the value is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FidoBleDeviceCommand {
    Ping = 0x81,
    KeepAlive = 0x82,
    Msg = 0x83,
    Control = 0x84,
    Cancel = 0xBE,
    Error = 0xBF,
}

/// `kLeLimitedDiscoverableModeBit`.
pub const LE_LIMITED_DISCOVERABLE_MODE_BIT: u8 = 0;
/// `kLeGeneralDiscoverableModeBit`.
pub const LE_GENERAL_DISCOVERABLE_MODE_BIT: u8 = 1;

/// `FidoServiceDataFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FidoServiceDataFlags {
    PairingMode = 0x80,
    PasskeyEntry = 0x40,
}

/// `CtapRequestCommand`: the authenticator API commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CtapRequestCommand {
    AuthenticatorMakeCredential = 0x01,
    AuthenticatorGetAssertion = 0x02,
    AuthenticatorGetNextAssertion = 0x08,
    AuthenticatorGetInfo = 0x04,
    AuthenticatorClientPin = 0x06,
    AuthenticatorReset = 0x07,
    AuthenticatorBioEnrollment = 0x09,
    AuthenticatorSelection = 0x0B,
    AuthenticatorLargeBlobs = 0x0C,
    AuthenticatorBioEnrollmentPreview = 0x40,
    AuthenticatorCredentialManagement = 0x0a,
    AuthenticatorCredentialManagementPreview = 0x41,
}

/// `CtapRequestCommandName`: the C++ name of a command.
fn ctap_request_command_name(command: CtapRequestCommand) -> &'static str {
    match command {
        CtapRequestCommand::AuthenticatorMakeCredential => "kAuthenticatorMakeCredential",
        CtapRequestCommand::AuthenticatorGetAssertion => "kAuthenticatorGetAssertion",
        CtapRequestCommand::AuthenticatorGetNextAssertion => "kAuthenticatorGetNextAssertion",
        CtapRequestCommand::AuthenticatorGetInfo => "kAuthenticatorGetInfo",
        CtapRequestCommand::AuthenticatorClientPin => "kAuthenticatorClientPin",
        CtapRequestCommand::AuthenticatorReset => "kAuthenticatorReset",
        CtapRequestCommand::AuthenticatorBioEnrollment => "kAuthenticatorBioEnrollment",
        CtapRequestCommand::AuthenticatorSelection => "kAuthenticatorSelection",
        CtapRequestCommand::AuthenticatorLargeBlobs => "kAuthenticatorLargeBlobs",
        CtapRequestCommand::AuthenticatorBioEnrollmentPreview => {
            "kAuthenticatorBioEnrollmentPreview"
        }
        CtapRequestCommand::AuthenticatorCredentialManagement => {
            "kAuthenticatorCredentialManagement"
        }
        CtapRequestCommand::AuthenticatorCredentialManagementPreview => {
            "kAuthenticatorCredentialManagementPreview"
        }
    }
}

impl fmt::Display for CtapRequestCommand {
    /// `operator<<(std::ostream&, CtapRequestCommand)`: `0x<hex> (<name>)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "0x{:x} ({})",
            *self as u8,
            ctap_request_command_name(*self)
        )
    }
}

/// `CoseKeyKey`. The C++ enum has values that are the same, so each key is an
/// associated constant of this wrapper of the `int` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CoseKeyKey(pub i32);

impl CoseKeyKey {
    /// `kAlg`.
    pub const ALG: Self = Self(3);
    /// `kKty`.
    pub const KTY: Self = Self(1);
    /// `kRSAModulus`.
    pub const RSA_MODULUS: Self = Self(-1);
    /// `kRSAPublicExponent`.
    pub const RSA_PUBLIC_EXPONENT: Self = Self(-2);
    /// `kEllipticCurve`. Equal to `RSA_MODULUS`.
    pub const ELLIPTIC_CURVE: Self = Self(-1);
    /// `kEllipticX`. Equal to `RSA_PUBLIC_EXPONENT`.
    pub const ELLIPTIC_X: Self = Self(-2);
    /// `kEllipticY`.
    pub const ELLIPTIC_Y: Self = Self(-3);
    /// `kAkpPublicKey`. Equal to `RSA_MODULUS`.
    pub const AKP_PUBLIC_KEY: Self = Self(-1);
}

/// `CoseKeyTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CoseKeyTypes {
    Okp = 1,
    Ec2 = 2,
    Rsa = 3,
    Akp = 7,
    /// A random number, used to test unknown key types.
    InvalidForTesting = 146919568,
}

/// `CoseCurves`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CoseCurves {
    P256 = 1,
    P384 = 2,
    Ed25519 = 6,
}

/// `CoseAlgorithmIdentifier`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CoseAlgorithmIdentifier {
    Es256 = -7,
    EdDsa = -8,
    Es384 = -35,
    Es512 = -36,
    MlDsa44 = -48,
    MlDsa65 = -49,
    MlDsa87 = -50,
    Rs256 = -257,
    /// A random number, used to test unknown algorithms.
    InvalidForTesting = 146919568,
}

/// `U2fApduInstruction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum U2fApduInstruction {
    Register = 0x01,
    Sign = 0x02,
    Version = 0x03,
    VendorFirst = 0x40,
    /// The C++ name `kVenderLast` keeps its spelling.
    VenderLast = 0xBF,
}

/// `ApplicationParameterType`: the primary value is the hash of the RP ID,
/// and the alternative value is the hash of a U2F AppID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ApplicationParameterType {
    Primary,
    Alternative,
}

/// `kBogusAppParam`: the fake application parameter for user presence checks.
pub const BOGUS_APP_PARAM: [u8; 32] = [0x41; 32];
/// `kBogusChallenge`: the fake challenge for user presence checks.
pub const BOGUS_CHALLENGE: [u8; 32] = [0x42; 32];

/// `kDummyRpID`: the RP ID used to check for user presence.
pub const DUMMY_RP_ID: &str = ".dummy";

/// `kResidentKeyMapKey`.
pub const RESIDENT_KEY_MAP_KEY: &str = "rk";
/// `kUserVerificationMapKey`.
pub const USER_VERIFICATION_MAP_KEY: &str = "uv";
/// `kUserPresenceMapKey`.
pub const USER_PRESENCE_MAP_KEY: &str = "up";
/// `kClientPinMapKey`.
pub const CLIENT_PIN_MAP_KEY: &str = "clientPin";
/// `kPlatformDeviceMapKey`.
pub const PLATFORM_DEVICE_MAP_KEY: &str = "plat";
/// `kEntityIdMapKey`.
pub const ENTITY_ID_MAP_KEY: &str = "id";
/// `kEntityNameMapKey`.
pub const ENTITY_NAME_MAP_KEY: &str = "name";
/// `kDisplayNameMapKey`.
pub const DISPLAY_NAME_MAP_KEY: &str = "displayName";
/// `kCredentialTypeMapKey`.
pub const CREDENTIAL_TYPE_MAP_KEY: &str = "type";
/// `kCredentialAlgorithmMapKey`.
pub const CREDENTIAL_ALGORITHM_MAP_KEY: &str = "alg";
/// `kCredentialManagementMapKey`.
pub const CREDENTIAL_MANAGEMENT_MAP_KEY: &str = "credMgmt";
/// `kCredentialManagementPreviewMapKey`.
pub const CREDENTIAL_MANAGEMENT_PREVIEW_MAP_KEY: &str = "credentialMgmtPreview";
/// `kBioEnrollmentMapKey`.
pub const BIO_ENROLLMENT_MAP_KEY: &str = "bioEnroll";
/// `kBioEnrollmentPreviewMapKey`.
pub const BIO_ENROLLMENT_PREVIEW_MAP_KEY: &str = "userVerificationMgmtPreview";
/// `kPinUvTokenMapKey`.
pub const PIN_UV_TOKEN_MAP_KEY: &str = "pinUvAuthToken";
/// `kDefaultCredProtectKey`.
pub const DEFAULT_CRED_PROTECT_KEY: &str = "defaultCredProtect";
/// `kEnterpriseAttestationKey`.
pub const ENTERPRISE_ATTESTATION_KEY: &str = "ep";
/// `kLargeBlobsKey`.
pub const LARGE_BLOBS_KEY: &str = "largeBlobs";
/// `kAlwaysUvKey`.
pub const ALWAYS_UV_KEY: &str = "alwaysUv";
/// `kMakeCredUvNotRqdKey`.
pub const MAKE_CRED_UV_NOT_RQD_KEY: &str = "makeCredUvNotRqd";
/// `kCleanUpAllowedMapKey`.
pub const CLEAN_UP_ALLOWED_MAP_KEY: &str = "cleanUpAllowed";

/// `kHidBroadcastChannel`.
pub const HID_BROADCAST_CHANNEL: u32 = 0xffff_ffff;
/// `kHidInitPacketHeaderSize`.
pub const HID_INIT_PACKET_HEADER_SIZE: usize = 7;
/// `kHidContinuationPacketHeaderSize`.
pub const HID_CONTINUATION_PACKET_HEADER_SIZE: usize = 5;
/// `kHidMaxPacketSize`.
pub const HID_MAX_PACKET_SIZE: usize = 64;
/// `kHidMaxLockSeconds`.
pub const HID_MAX_LOCK_SECONDS: u8 = 10;
/// `kHidMaxMessageSize`: an initiation packet and 128 continuation packets.
pub const HID_MAX_MESSAGE_SIZE: usize = 7609;

/// `kU2fMaxResponseSize`.
pub const U2F_MAX_RESPONSE_SIZE: usize = 65536;
/// `kP1TupRequired`.
pub const P1_TUP_REQUIRED: u8 = 0x01;
/// `kP1TupConsumed`.
pub const P1_TUP_CONSUMED: u8 = 0x02;
/// `kP1TupRequiredConsumed`.
pub const P1_TUP_REQUIRED_CONSUMED: u8 = P1_TUP_REQUIRED | P1_TUP_CONSUMED;
/// `kP1CheckOnly`: the check-only setting.
pub const P1_CHECK_ONLY: u8 = 0x07;
/// `kP1IndividualAttestation`.
pub const P1_INDIVIDUAL_ATTESTATION: u8 = 0x80;
/// `kMaxKeyHandleLength`.
pub const MAX_KEY_HANDLE_LENGTH: usize = 255;

/// `kCableEphemeralIdSize`.
pub const CABLE_EPHEMERAL_ID_SIZE: usize = 16;
/// `CableEidArray`.
pub type CableEidArray = [u8; CABLE_EPHEMERAL_ID_SIZE];
/// `CableAuthenticatorIdentityKey`: a P-256 public value.
pub type CableAuthenticatorIdentityKey = [u8; P256_X962_LENGTH];

/// `kCableWebSocketProtocol`.
pub const CABLE_WEB_SOCKET_PROTOCOL: &str = "fido.cable";
/// `kCableShardIdHeader`.
pub const CABLE_SHARD_ID_HEADER: &str = "X-caBLE-Shard";
/// `kCableRoutingIdHeader`.
pub const CABLE_ROUTING_ID_HEADER: &str = "X-caBLE-Routing-ID";
/// `kCableClientPayloadHeader`.
pub const CABLE_CLIENT_PAYLOAD_HEADER: &str = "X-caBLE-Client-Payload";
/// `kCableSignalConnectionHeader`.
pub const CABLE_SIGNAL_CONNECTION_HEADER: &str = "X-caBLE-Signal-Connection";

/// `kDeviceTimeout`: the longest a client waits on a device.
pub const DEVICE_TIMEOUT: TimeDelta = TimeDelta::from_secs(20);
/// `kU2fRetryDelay`.
pub const U2F_RETRY_DELAY: TimeDelta = TimeDelta::from_millis(200);

/// `kFormatKey`.
pub const FORMAT_KEY: &str = "fmt";
/// `kAttestationStatementKey`.
pub const ATTESTATION_STATEMENT_KEY: &str = "attStmt";
/// `kAuthDataKey`.
pub const AUTH_DATA_KEY: &str = "authData";
/// `kNoneAttestationValue`.
pub const NONE_ATTESTATION_VALUE: &str = "none";

/// `kPublicKey`: the string form of `CredentialType::kPublicKey`.
pub const PUBLIC_KEY: &str = "public-key";

/// `CredentialTypeToString`.
pub fn credential_type_to_string(credential_type: CredentialType) -> &'static str {
    match credential_type {
        CredentialType::PublicKey => PUBLIC_KEY,
    }
}

/// `kCableHandshakeKeyInfo`.
pub const CABLE_HANDSHAKE_KEY_INFO: &str = "FIDO caBLE v1 handshakeKey";
/// `kCableDeviceEncryptionKeyInfo`.
pub const CABLE_DEVICE_ENCRYPTION_KEY_INFO: [u8; 24] = *b"FIDO caBLE v1 sessionKey";
/// `kCableAuthenticatorHelloMessage`.
pub const CABLE_AUTHENTICATOR_HELLO_MESSAGE: &str = "caBLE v1 authenticator hello";
/// `kCableClientHelloMessage`.
pub const CABLE_CLIENT_HELLO_MESSAGE: &str = "caBLE v1 client hello";

/// `kCtap2Versions2_0`.
pub const CTAP2_VERSIONS_2_0: &[Ctap2Version] = &[Ctap2Version::Ctap20];
/// `kCtap2Versions2_1`.
pub const CTAP2_VERSIONS_2_1: &[Ctap2Version] = &[Ctap2Version::Ctap20, Ctap2Version::Ctap21];
/// `kCtap2Versions2_2`.
pub const CTAP2_VERSIONS_2_2: &[Ctap2Version] = &[
    Ctap2Version::Ctap20,
    Ctap2Version::Ctap21,
    Ctap2Version::Ctap22,
];

/// `kCtap2Version`.
pub const CTAP2_VERSION: &str = "FIDO_2_0";
/// `kU2fVersion`.
pub const U2F_VERSION: &str = "U2F_V2";
/// `kCtap2_1Version`.
pub const CTAP2_1_VERSION: &str = "FIDO_2_1";
/// `kCtap2_2Version`.
pub const CTAP2_2_VERSION: &str = "FIDO_2_2";

/// `kExtensionHmacSecret`.
pub const EXTENSION_HMAC_SECRET: &str = "hmac-secret";
/// `kExtensionCrossDeviceFallbackUrl`.
pub const EXTENSION_CROSS_DEVICE_FALLBACK_URL: &str = "crossDeviceFallbackUrl";
/// `kExtensionHmacSecretMc`.
pub const EXTENSION_HMAC_SECRET_MC: &str = "hmac-secret-mc";
/// `kExtensionCredProtect`.
pub const EXTENSION_CRED_PROTECT: &str = "credProtect";
/// `kExtensionLargeBlob`.
pub const EXTENSION_LARGE_BLOB: &str = "largeBlob";
/// `kExtensionLargeBlobKey`.
pub const EXTENSION_LARGE_BLOB_KEY: &str = "largeBlobKey";
/// `kExtensionCredBlob`.
pub const EXTENSION_CRED_BLOB: &str = "credBlob";
/// `kExtensionMinPINLength`.
pub const EXTENSION_MIN_PIN_LENGTH: &str = "minPinLength";
/// `kExtensionPRF`.
pub const EXTENSION_PRF: &str = "prf";
/// `kExtensionReplacedCredentials`.
pub const EXTENSION_REPLACED_CREDENTIALS: &str = "replacedCredentials";

/// `kExtensionPRFOutputSize`.
pub const EXTENSION_PRF_OUTPUT_SIZE: usize = 32;
/// `kExtensionPRFEnabled`.
pub const EXTENSION_PRF_ENABLED: &str = "enabled";
/// `kExtensionPRFEval`.
pub const EXTENSION_PRF_EVAL: &str = "eval";
/// `kExtensionPRFEvalByCredential`.
pub const EXTENSION_PRF_EVAL_BY_CREDENTIAL: &str = "evalByCredential";
/// `kExtensionPRFFirst`.
pub const EXTENSION_PRF_FIRST: &str = "first";
/// `kExtensionPRFResults`.
pub const EXTENSION_PRF_RESULTS: &str = "results";
/// `kExtensionPRFSecond`.
pub const EXTENSION_PRF_SECOND: &str = "second";
/// `kExtensionCmtgKeys`.
pub const EXTENSION_CMTG_KEYS: &str = "cmtgKeys";

/// `kExtensionLargeBlobBlob`.
pub const EXTENSION_LARGE_BLOB_BLOB: &str = "blob";
/// `kExtensionLargeBlobOriginalSize`.
pub const EXTENSION_LARGE_BLOB_ORIGINAL_SIZE: &str = "originalSize";
/// `kExtensionLargeBlobRead`.
pub const EXTENSION_LARGE_BLOB_READ: &str = "read";
/// `kExtensionLargeBlobSupport`.
pub const EXTENSION_LARGE_BLOB_SUPPORT: &str = "support";
/// `kExtensionLargeBlobSupportPreferred`.
pub const EXTENSION_LARGE_BLOB_SUPPORT_PREFERRED: &str = "preferred";
/// `kExtensionLargeBlobSupportRequired`.
pub const EXTENSION_LARGE_BLOB_SUPPORT_REQUIRED: &str = "required";
/// `kExtensionLargeBlobSupported`.
pub const EXTENSION_LARGE_BLOB_SUPPORTED: &str = "supported";
/// `kExtensionLargeBlobWrite`.
pub const EXTENSION_LARGE_BLOB_WRITE: &str = "write";
/// `kExtensionLargeBlobWritten`.
pub const EXTENSION_LARGE_BLOB_WRITTEN: &str = "written";

/// `kMinRequestTimeout`.
pub const MIN_REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_minutes(3);
/// `kMaxRequestTimeout`.
pub const MAX_REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_hours(20);
/// `kBleDevicePairingModeWaitingInterval`.
pub const BLE_DEVICE_PAIRING_MODE_WAITING_INTERVAL: TimeDelta = TimeDelta::from_secs(2);

/// `CredProtect`: the levels of the `credProtect` extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CredProtect {
    UvOptional = 1,
    UvOrCredIdRequired = 2,
    UvRequired = 3,
}

/// `CredProtectRequest`: a level, or a request for the level or better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CredProtectRequest {
    UvOptional = 1,
    UvOrCredIdRequired = 2,
    UvRequired = 3,
    UvOrCredIdRequiredOrBetter = 255,
}

/// `PINUVAuthProtocol`: the version of a PIN/UV auth protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PinUvAuthProtocol {
    V1 = 1,
    V2 = 2,
}

/// `FidoRequestType`: the top-level requests, `create()` and `get()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum FidoRequestType {
    MakeCredential = 0,
    GetAssertion = 1,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Converts a [`TimeDelta`] to a [`Duration`], for comparing with the
    /// values in C++ (`base::Seconds(20)` and the like).
    fn as_std(delta: TimeDelta) -> Duration {
        Duration::from_micros(u64::try_from(delta.in_micros()).unwrap_or(0))
    }

    #[test]
    fn hid_command_list_has_nine_commands_in_cpp_order() {
        let list = get_fido_hid_device_command_list();
        assert_eq!(list.len(), 9);
        assert_eq!(list[0], FidoHidDeviceCommand::Msg);
        assert_eq!(list[8], FidoHidDeviceCommand::Lock);
        assert_eq!(list[0] as u8, 0x03);
    }

    #[test]
    fn response_code_display_matches_cpp_stream_output() {
        assert_eq!(
            CtapDeviceResponseCode::Success.to_string(),
            "0x0 (kSuccess)"
        );
        assert_eq!(
            CtapDeviceResponseCode::Ctap2ErrCborUnexpectedType.to_string(),
            "0x11 (kCtap2ErrCBORUnexpectedType)"
        );
        assert_eq!(
            CtapDeviceResponseCode::Ctap2ErrVendorLast.to_string(),
            "0xff (kCtap2ErrVendorLast)"
        );
    }

    #[test]
    fn extension_first_is_the_fallback_url_value() {
        assert_eq!(CTAP2_ERR_EXTENSION_FIRST as u8, 0xE0);
        assert_eq!(
            CTAP2_ERR_EXTENSION_FIRST.to_string(),
            "0xe0 (kCtap2ErrFallbackUrlProcessed)"
        );
    }

    #[test]
    fn response_code_list_holds_the_defined_codes() {
        assert_eq!(CTAP_RESPONSE_CODE_LIST.len(), 55);
        assert!(CTAP_RESPONSE_CODE_LIST.contains(&0x00));
        assert!(CTAP_RESPONSE_CODE_LIST.contains(&0xE0));
        assert!(!CTAP_RESPONSE_CODE_LIST.contains(&0x20));
        assert!(!CTAP_RESPONSE_CODE_LIST.contains(&0x80));
    }

    #[test]
    fn request_command_display() {
        assert_eq!(
            CtapRequestCommand::AuthenticatorMakeCredential.to_string(),
            "0x1 (kAuthenticatorMakeCredential)"
        );
        assert_eq!(
            CtapRequestCommand::AuthenticatorCredentialManagementPreview.to_string(),
            "0x41 (kAuthenticatorCredentialManagementPreview)"
        );
    }

    #[test]
    fn credential_type_string() {
        assert_eq!(
            credential_type_to_string(CredentialType::PublicKey),
            "public-key"
        );
    }

    #[test]
    fn cose_key_key_aliases_share_values() {
        assert_eq!(CoseKeyKey::ELLIPTIC_CURVE, CoseKeyKey::RSA_MODULUS);
        assert_eq!(CoseKeyKey::ELLIPTIC_X, CoseKeyKey::RSA_PUBLIC_EXPONENT);
        assert_eq!(CoseKeyKey::ELLIPTIC_Y.0, -3);
    }

    #[test]
    fn sizes_and_masks() {
        assert_eq!(P256_X962_LENGTH, 65);
        assert_eq!(CABLE_EPHEMERAL_ID_SIZE, 16);
        assert_eq!(P1_TUP_REQUIRED_CONSUMED, 0x03);
        assert_eq!(MAX_LARGE_BLOB_READ_SIZE, 1 << 20);
    }

    #[test]
    fn timeouts_match_the_cpp_values() {
        assert_eq!(as_std(DEVICE_TIMEOUT), Duration::from_secs(20));
        assert_eq!(as_std(U2F_RETRY_DELAY), Duration::from_millis(200));
        assert_eq!(as_std(MIN_REQUEST_TIMEOUT), Duration::from_secs(180));
        assert_eq!(as_std(MAX_REQUEST_TIMEOUT), Duration::from_secs(20 * 3600));
        assert_eq!(
            as_std(BLE_DEVICE_PAIRING_MODE_WAITING_INTERVAL),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn key_info_is_the_cpp_bytes() {
        assert_eq!(CABLE_DEVICE_ENCRYPTION_KEY_INFO.len(), 24);
        assert_eq!(&CABLE_DEVICE_ENCRYPTION_KEY_INFO[..4], b"FIDO");
        assert_eq!(CABLE_DEVICE_ENCRYPTION_KEY_INFO[23], b'y');
    }

    #[test]
    fn bogus_values() {
        assert!(BOGUS_APP_PARAM.iter().all(|&b| b == 0x41));
        assert!(BOGUS_CHALLENGE.iter().all(|&b| b == 0x42));
    }

    #[test]
    fn version_lists() {
        assert_eq!(CTAP2_VERSIONS_2_0.len(), 1);
        assert_eq!(CTAP2_VERSIONS_2_1.len(), 2);
        assert_eq!(CTAP2_VERSIONS_2_2.last(), Some(&Ctap2Version::Ctap22));
    }
}

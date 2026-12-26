// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/auth_factor.h` and `.cc`.
//!
//! An [`AuthFactor`] has a reference, common metadata, factor-specific metadata
//! and, for PIN and password factors, a status. The status is a snapshot taken
//! when the object is built.
//!
//! The C++ `Time::Now()` is the wall clock, read here with `SystemTime`. The
//! constructor of [`AuthFactorCommonMetadata`] that reads `version_info` takes
//! the version number as a parameter, because `version_info::GetVersionNumber()`,
//! declared in `base/version_info/version_info.h`, is not ported by any crate.

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

use crate::cryptohome_common_types::{
    ComponentVersion, KeyLabel, KnowledgeFactorHashAlgorithmWrapper, PinSalt, SystemSalt,
};

/// `kFallbackFactorVersion`: the version of a factor created before the AuthFactor
/// API was launched. It must not be passed back to cryptohome.
pub const FALLBACK_FACTOR_VERSION: &str = "0.0.0.0";

/// `AuthFactorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthFactorType {
    /// Kiosk keys and passwords of regular users on old ChromeOS versions, which
    /// have no metadata that tells them apart. Not included in [`AuthFactorsSet`].
    UnknownLegacy,
    /// A synthetic factor that marks a fingerprint authentication mode. Not
    /// included in [`AuthFactorsSet`].
    LegacyFingerprint,
    Password,
    Pin,
    Recovery,
    SmartCard,
    Kiosk,
    Fingerprint,
}

/// `LockoutPolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LockoutPolicy {
    /// Default value.
    #[default]
    Unknown = 0,
    /// Multiple attempts are allowed without any repercussions.
    None,
    /// Not available for a user after a number of wrong attempts.
    AttemptLimited,
    /// Locked out for a time after a number of wrong attempts.
    TimeLimited,
}

/// `AuthFactorsSet`: the factor types from `kPassword` to `kKiosk`.
///
/// Here it is a `BTreeSet`, which can hold any [`AuthFactorType`].
pub type AuthFactorsSet = BTreeSet<AuthFactorType>;

/// Reference to a particular AuthFactor. `label` identifies the factor across all
/// factor types, and the type is kept with it.
#[derive(Clone, Debug)]
pub struct AuthFactorRef {
    r#type: AuthFactorType,
    label: KeyLabel,
}

impl AuthFactorRef {
    /// `AuthFactorRef(AuthFactorType type, KeyLabel label)`.
    pub fn new(r#type: AuthFactorType, label: KeyLabel) -> Self {
        debug_assert!(!label.value().is_empty());
        Self { r#type, label }
    }

    /// `type()`.
    pub fn r#type(&self) -> AuthFactorType {
        self.r#type
    }

    /// `label()`.
    pub fn label(&self) -> &KeyLabel {
        &self.label
    }
}

/// `AuthFactorRef::operator==`: two references are equal when their labels are
/// equal. The types are not compared.
///
/// # Panics
///
/// Panics when the labels are equal but the types differ, as the C++ `CHECK` does.
impl PartialEq for AuthFactorRef {
    fn eq(&self, other: &Self) -> bool {
        let equal = self.label.value() == other.label.value();
        assert!(!equal || self.r#type == other.r#type);
        equal
    }
}

impl Eq for AuthFactorRef {}

/// Common metadata that should be defined for each auth factor.
#[derive(Clone, Debug)]
pub struct AuthFactorCommonMetadata {
    chrome_version_last_updated: ComponentVersion,
    chromeos_version_last_updated: ComponentVersion,
    lockout_policy: LockoutPolicy,
}

impl AuthFactorCommonMetadata {
    /// The constructor for AuthFactors created on the Chrome side: it fills in the
    /// Chrome version, leaving the ChromeOS version empty. `version_number` is
    /// `version_info::GetVersionNumber()`. The lockout policy is
    /// [`LockoutPolicy::Unknown`].
    pub fn with_chrome_version(version_number: &str) -> Self {
        Self {
            chrome_version_last_updated: ComponentVersion::new(version_number.to_string()),
            chromeos_version_last_updated: ComponentVersion::default(),
            lockout_policy: LockoutPolicy::Unknown,
        }
    }

    /// `AuthFactorCommonMetadata(ComponentVersion chrome, ComponentVersion chromeos,
    /// LockoutPolicy lockout_policy)`.
    pub fn new(
        chrome: ComponentVersion,
        chromeos: ComponentVersion,
        lockout_policy: LockoutPolicy,
    ) -> Self {
        Self {
            chrome_version_last_updated: chrome,
            chromeos_version_last_updated: chromeos,
            lockout_policy,
        }
    }

    /// `chrome_version_last_updated()`.
    pub fn chrome_version_last_updated(&self) -> &ComponentVersion {
        &self.chrome_version_last_updated
    }

    /// `chromeos_version_last_updated()`.
    pub fn chromeos_version_last_updated(&self) -> &ComponentVersion {
        &self.chromeos_version_last_updated
    }

    /// `lockout_policy()`.
    pub fn lockout_policy(&self) -> &LockoutPolicy {
        &self.lockout_policy
    }
}

/// `AuthFactorCommonMetadata::operator==`. Only the two versions are compared,
/// not the lockout policy. It is for tests.
impl PartialEq for AuthFactorCommonMetadata {
    fn eq(&self, other: &Self) -> bool {
        self.chrome_version_last_updated == other.chrome_version_last_updated
            && self.chromeos_version_last_updated == other.chromeos_version_last_updated
    }
}

/// The current wall-clock time, `base::Time::Now()`.
fn time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `PinStatus`: the PIN lockout status returned by cryptohomed, as a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinStatus {
    available_at: Time,
}

impl PinStatus {
    /// The default constructor: the PIN factor is immediately available.
    pub fn new() -> Self {
        Self {
            available_at: time_now(),
        }
    }

    /// The constructor with `available_in`: the time after which the factor is
    /// available. Zero means immediately available, `TimeDelta::MAX` means locked
    /// out indefinitely.
    pub fn from_available_in(available_in: TimeDelta) -> Self {
        Self {
            available_at: time_now() + available_in,
        }
    }

    /// `AvailableAt()`: the time when the PIN factor will be available. Time::MAX
    /// when locked out indefinitely.
    pub fn available_at(&self) -> Time {
        self.available_at
    }

    /// `IsLockedFactor()`.
    pub fn is_locked_factor(&self) -> bool {
        time_now() < self.available_at
    }
}

impl Default for PinStatus {
    fn default() -> Self {
        Self::new()
    }
}

/// `PasswordStatus`: the lockout status of a password factor, as a snapshot.
/// Passwords backed by PinWeaver have the same time-based lockout as PINs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasswordStatus {
    available_at: Time,
}

impl PasswordStatus {
    /// The default constructor: the password factor is immediately available.
    pub fn new() -> Self {
        Self {
            available_at: time_now(),
        }
    }

    /// The constructor with `available_in`. See [`PinStatus::from_available_in`].
    pub fn from_available_in(available_in: TimeDelta) -> Self {
        Self {
            available_at: time_now() + available_in,
        }
    }

    /// `AvailableAt()`: the time when the password factor will be available.
    /// Time::MAX when locked out indefinitely.
    pub fn available_at(&self) -> Time {
        self.available_at
    }

    /// `IsLockedFactor()`.
    pub fn is_locked_factor(&self) -> bool {
        time_now() < self.available_at
    }
}

impl Default for PasswordStatus {
    fn default() -> Self {
        Self::new()
    }
}

/// `PinLockAvailability`: when the PIN is available. `None` if the PIN is enabled
/// or disabled permanently.
pub type PinLockAvailability = Option<Time>;

/// `PasswordLockAvailability`: when the password is available. `None` if the
/// password is not locked out.
pub type PasswordLockAvailability = Option<Time>;

/// `KnowledgeFactorHashInfo`: the hash information that is used to generate the
/// secret of an auth factor, and the recoverable key store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeFactorHashInfo {
    pub algorithm: KnowledgeFactorHashAlgorithmWrapper,
    pub salt: String,
    pub should_generate_key_store: bool,
}

/// `SmartCardMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmartCardMetadata {
    /// The public key, as DER-encoded SubjectPublicKeyInfo bytes.
    pub public_key_spki_der: Vec<u8>,
}

/// `CryptohomeRecoveryMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CryptohomeRecoveryMetadata {
    /// The mediator public key, as the bytes that cryptohome stores.
    pub mediator_pub_key: Vec<u8>,
}

/// `PasswordMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasswordMetadata {
    hash_info: Option<KnowledgeFactorHashInfo>,
}

impl PasswordMetadata {
    /// Metadata without a hash info field.
    pub fn create_without_salt() -> Self {
        Self::from_hash_info(None)
    }

    /// Metadata for an online (GAIA) password. It does not generate a recoverable
    /// key store.
    pub fn create_for_online_password(salt: SystemSalt) -> Self {
        Self::from_hash_info(Some(KnowledgeFactorHashInfo {
            algorithm: KnowledgeFactorHashAlgorithmWrapper::Sha256TopHalf,
            salt: salt.into_inner(),
            should_generate_key_store: false,
        }))
    }

    /// Metadata for a local password. It generates a recoverable key store, which
    /// makes the password a sync recovery factor.
    pub fn create_for_local_password(salt: SystemSalt) -> Self {
        Self::from_hash_info(Some(KnowledgeFactorHashInfo {
            algorithm: KnowledgeFactorHashAlgorithmWrapper::Sha256TopHalf,
            salt: salt.into_inner(),
            should_generate_key_store: true,
        }))
    }

    fn from_hash_info(hash_info: Option<KnowledgeFactorHashInfo>) -> Self {
        Self { hash_info }
    }

    /// `hash_info()`.
    pub fn hash_info(&self) -> Option<&KnowledgeFactorHashInfo> {
        self.hash_info.as_ref()
    }
}

/// `PinMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinMetadata {
    hash_info: Option<KnowledgeFactorHashInfo>,
}

impl PinMetadata {
    /// Metadata without a hash info field.
    pub fn create_without_salt() -> Self {
        Self::from_hash_info(None)
    }

    /// Metadata for a PIN with the PBKDF2 algorithm, which generates a recoverable
    /// key store.
    pub fn create(salt: PinSalt) -> Self {
        Self::from_hash_info(Some(KnowledgeFactorHashInfo {
            algorithm: KnowledgeFactorHashAlgorithmWrapper::Pbkdf2Aes2561234,
            salt: salt.into_inner(),
            should_generate_key_store: true,
        }))
    }

    fn from_hash_info(hash_info: Option<KnowledgeFactorHashInfo>) -> Self {
        Self { hash_info }
    }

    /// `hash_info()`.
    pub fn hash_info(&self) -> Option<&KnowledgeFactorHashInfo> {
        self.hash_info.as_ref()
    }
}

/// `FingerprintMetadata`: it has no fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FingerprintMetadata;

/// The factor-specific metadata of an [`AuthFactor`]. `None` is the `std::monostate`
/// of the C++ variant.
#[derive(Clone, Debug, PartialEq, Eq)]
enum FactorMetadata {
    None,
    SmartCard(SmartCardMetadata),
    CryptohomeRecovery(CryptohomeRecoveryMetadata),
    Password(PasswordMetadata),
    Pin(PinMetadata),
    Fingerprint(FingerprintMetadata),
}

/// The factor-specific status of an [`AuthFactor`]. `None` is the `std::monostate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FactorStatus {
    None,
    Pin(PinStatus),
    Password(PasswordStatus),
}

/// `AuthFactor`. It has the metadata, and the status when cryptohome reported one.
#[derive(Clone, Debug)]
pub struct AuthFactor {
    r#ref: AuthFactorRef,
    common_metadata: AuthFactorCommonMetadata,
    factor_metadata: FactorMetadata,
    factor_status: FactorStatus,
}

impl AuthFactor {
    /// `AuthFactor(AuthFactorRef ref, AuthFactorCommonMetadata metadata)`.
    pub fn new(r#ref: AuthFactorRef, metadata: AuthFactorCommonMetadata) -> Self {
        Self {
            r#ref,
            common_metadata: metadata,
            factor_metadata: FactorMetadata::None,
            factor_status: FactorStatus::None,
        }
    }

    /// The constructor for a smart card factor.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `SmartCard`.
    pub fn with_smart_card_metadata(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        smart_card_metadata: SmartCardMetadata,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::SmartCard);
        Self {
            factor_metadata: FactorMetadata::SmartCard(smart_card_metadata),
            ..Self::new(r#ref, metadata)
        }
    }

    /// The constructor for a recovery factor.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `Recovery`.
    pub fn with_recovery_metadata(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        recovery_metadata: CryptohomeRecoveryMetadata,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::Recovery);
        Self {
            factor_metadata: FactorMetadata::CryptohomeRecovery(recovery_metadata),
            ..Self::new(r#ref, metadata)
        }
    }

    /// The constructor for a password factor without a status.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `Password`.
    pub fn with_password_metadata(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        password_metadata: PasswordMetadata,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::Password);
        Self {
            factor_metadata: FactorMetadata::Password(password_metadata),
            ..Self::new(r#ref, metadata)
        }
    }

    /// The constructor for a password factor with a status.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `Password`.
    pub fn with_password_status(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        password_metadata: PasswordMetadata,
        status: PasswordStatus,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::Password);
        Self {
            factor_metadata: FactorMetadata::Password(password_metadata),
            factor_status: FactorStatus::Password(status),
            ..Self::new(r#ref, metadata)
        }
    }

    /// The constructor for a PIN factor without a status.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `Pin`.
    pub fn with_pin_metadata(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        pin_metadata: PinMetadata,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::Pin);
        Self {
            factor_metadata: FactorMetadata::Pin(pin_metadata),
            ..Self::new(r#ref, metadata)
        }
    }

    /// The constructor for a PIN factor with a status.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `Pin`.
    pub fn with_pin_status(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        pin_metadata: PinMetadata,
        status: PinStatus,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::Pin);
        Self {
            factor_metadata: FactorMetadata::Pin(pin_metadata),
            factor_status: FactorStatus::Pin(status),
            ..Self::new(r#ref, metadata)
        }
    }

    /// The constructor for a fingerprint factor.
    ///
    /// # Panics
    ///
    /// Panics if the type of `ref` is not `Fingerprint`.
    pub fn with_fingerprint_metadata(
        r#ref: AuthFactorRef,
        metadata: AuthFactorCommonMetadata,
        fingerprint_metadata: FingerprintMetadata,
    ) -> Self {
        assert_eq!(r#ref.r#type(), AuthFactorType::Fingerprint);
        Self {
            factor_metadata: FactorMetadata::Fingerprint(fingerprint_metadata),
            ..Self::new(r#ref, metadata)
        }
    }

    /// `ref()`.
    pub fn r#ref(&self) -> &AuthFactorRef {
        &self.r#ref
    }

    /// `GetCommonMetadata()`.
    pub fn get_common_metadata(&self) -> &AuthFactorCommonMetadata {
        &self.common_metadata
    }

    /// `GetPinStatus()`. Returns `None` where the C++ `std::get` fails: the factor
    /// has no PIN status.
    pub fn get_pin_status(&self) -> Option<&PinStatus> {
        match &self.factor_status {
            FactorStatus::Pin(status) => Some(status),
            _ => None,
        }
    }

    /// `GetPasswordStatus()`: the status of a password factor. If cryptohome did
    /// not report one, the factor is immediately available.
    ///
    /// # Panics
    ///
    /// Panics if the type of the factor is not `Password`.
    pub fn get_password_status(&self) -> PasswordStatus {
        assert_eq!(self.r#ref.r#type(), AuthFactorType::Password);
        match self.factor_status {
            FactorStatus::Password(status) => status,
            _ => PasswordStatus::new(),
        }
    }

    /// `GetSmartCardMetadata()`. Returns `None` where the C++ `std::get` fails.
    pub fn get_smart_card_metadata(&self) -> Option<&SmartCardMetadata> {
        match &self.factor_metadata {
            FactorMetadata::SmartCard(metadata) => Some(metadata),
            _ => None,
        }
    }

    /// `GetCryptohomeRecoveryMetadata()`. Returns `None` where the C++ `std::get`
    /// fails.
    pub fn get_cryptohome_recovery_metadata(&self) -> Option<&CryptohomeRecoveryMetadata> {
        match &self.factor_metadata {
            FactorMetadata::CryptohomeRecovery(metadata) => Some(metadata),
            _ => None,
        }
    }

    /// `GetPasswordMetadata()`. Returns `None` where the C++ `std::get` fails.
    pub fn get_password_metadata(&self) -> Option<&PasswordMetadata> {
        match &self.factor_metadata {
            FactorMetadata::Password(metadata) => Some(metadata),
            _ => None,
        }
    }

    /// `GetPinMetadata()`. Returns `None` where the C++ `std::get` fails.
    pub fn get_pin_metadata(&self) -> Option<&PinMetadata> {
        match &self.factor_metadata {
            FactorMetadata::Pin(metadata) => Some(metadata),
            _ => None,
        }
    }

    /// `GetFingerprintMetadata()`. Returns `None` where the C++ `std::get` fails.
    pub fn get_fingerprint_metadata(&self) -> Option<&FingerprintMetadata> {
        match &self.factor_metadata {
            FactorMetadata::Fingerprint(metadata) => Some(metadata),
            _ => None,
        }
    }
}

/// `AuthFactor::operator==`: the references and the common metadata are compared.
/// It is for tests.
impl PartialEq for AuthFactor {
    fn eq(&self, other: &Self) -> bool {
        self.r#ref == other.r#ref && self.common_metadata == other.common_metadata
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(value: &str) -> KeyLabel {
        KeyLabel::new(value.to_string())
    }

    #[test]
    fn fallback_factor_version_is_zero_version() {
        assert_eq!(FALLBACK_FACTOR_VERSION, "0.0.0.0");
    }

    #[test]
    fn ref_equality_compares_labels() {
        let a = AuthFactorRef::new(AuthFactorType::Password, label("a"));
        let b = AuthFactorRef::new(AuthFactorType::Password, label("a"));
        let c = AuthFactorRef::new(AuthFactorType::Password, label("c"));
        assert!(a == b);
        assert!(a != c);
        assert_eq!(a.r#type(), AuthFactorType::Password);
        assert_eq!(a.label(), &label("a"));
    }

    #[test]
    #[should_panic]
    fn ref_equality_with_same_label_and_other_type_panics() {
        let a = AuthFactorRef::new(AuthFactorType::Password, label("a"));
        let b = AuthFactorRef::new(AuthFactorType::Pin, label("a"));
        let _ = a == b;
    }

    #[test]
    fn common_metadata_equality_ignores_lockout_policy() {
        let a = AuthFactorCommonMetadata::new(
            ComponentVersion::new("1".into()),
            ComponentVersion::new("2".into()),
            LockoutPolicy::None,
        );
        let b = AuthFactorCommonMetadata::new(
            ComponentVersion::new("1".into()),
            ComponentVersion::new("2".into()),
            LockoutPolicy::TimeLimited,
        );
        assert!(a == b);
        let c = AuthFactorCommonMetadata::with_chrome_version("1");
        assert_eq!(c.chrome_version_last_updated().value(), "1");
        assert!(c.chromeos_version_last_updated().value().is_empty());
        assert_eq!(*c.lockout_policy(), LockoutPolicy::Unknown);
    }

    #[test]
    fn pin_status_locked_until_available_at() {
        let locked = PinStatus::from_available_in(TimeDelta::MAX);
        assert!(locked.is_locked_factor());
        assert_eq!(locked.available_at(), Time::MAX);
        let free = PinStatus::from_available_in(TimeDelta::from_secs(0));
        assert!(!free.is_locked_factor());
    }

    #[test]
    fn password_status_locked_until_available_at() {
        let locked = PasswordStatus::from_available_in(TimeDelta::from_hours(1));
        assert!(locked.is_locked_factor());
        let free = PasswordStatus::new();
        assert!(!free.is_locked_factor());
    }

    #[test]
    fn password_metadata_hash_info_depends_on_constructor() {
        assert!(PasswordMetadata::create_without_salt()
            .hash_info()
            .is_none());
        let online = PasswordMetadata::create_for_online_password(SystemSalt::new("s".into()));
        let local = PasswordMetadata::create_for_local_password(SystemSalt::new("s".into()));
        let online = online.hash_info().map(|h| h.should_generate_key_store);
        let local = local.hash_info().map(|h| h.should_generate_key_store);
        assert_eq!(online, Some(false));
        assert_eq!(local, Some(true));
    }

    #[test]
    fn pin_metadata_uses_pbkdf2_and_key_store() {
        let pin = PinMetadata::create(PinSalt::new("salt".into()));
        let info = pin.hash_info();
        assert_eq!(
            info.map(|h| h.algorithm),
            Some(KnowledgeFactorHashAlgorithmWrapper::Pbkdf2Aes2561234)
        );
        assert_eq!(info.map(|h| h.salt.as_str()), Some("salt"));
        assert_eq!(info.map(|h| h.should_generate_key_store), Some(true));
        assert!(PinMetadata::create_without_salt().hash_info().is_none());
    }

    #[test]
    fn auth_factor_getters_return_none_for_other_kinds() {
        let factor = AuthFactor::with_pin_metadata(
            AuthFactorRef::new(AuthFactorType::Pin, label("pin")),
            AuthFactorCommonMetadata::with_chrome_version("1"),
            PinMetadata::create_without_salt(),
        );
        assert!(factor.get_pin_status().is_none());
        assert!(factor.get_pin_metadata().is_some());
        assert!(factor.get_password_metadata().is_none());
        assert!(factor.get_smart_card_metadata().is_none());
        assert_eq!(factor.r#ref().label(), &label("pin"));
    }

    #[test]
    fn password_status_defaults_when_not_reported() {
        let factor = AuthFactor::with_password_metadata(
            AuthFactorRef::new(AuthFactorType::Password, label("pw")),
            AuthFactorCommonMetadata::with_chrome_version("1"),
            PasswordMetadata::create_without_salt(),
        );
        assert!(!factor.get_password_status().is_locked_factor());
    }

    #[test]
    #[should_panic]
    fn password_status_panics_for_other_type() {
        let factor = AuthFactor::new(
            AuthFactorRef::new(AuthFactorType::Pin, label("pin")),
            AuthFactorCommonMetadata::with_chrome_version("1"),
        );
        let _ = factor.get_password_status();
    }

    #[test]
    fn auth_factor_equality_uses_ref_and_common_metadata() {
        let a = AuthFactor::new(
            AuthFactorRef::new(AuthFactorType::Kiosk, label("k")),
            AuthFactorCommonMetadata::with_chrome_version("1"),
        );
        let b = AuthFactor::new(
            AuthFactorRef::new(AuthFactorType::Kiosk, label("k")),
            AuthFactorCommonMetadata::with_chrome_version("1"),
        );
        let c = AuthFactor::new(
            AuthFactorRef::new(AuthFactorType::Kiosk, label("k")),
            AuthFactorCommonMetadata::with_chrome_version("2"),
        );
        assert!(a == b);
        assert!(a != c);
    }

    #[test]
    fn auth_factors_set_holds_types() {
        let mut set = AuthFactorsSet::new();
        set.insert(AuthFactorType::Password);
        set.insert(AuthFactorType::Kiosk);
        assert_eq!(set.len(), 2);
    }
}

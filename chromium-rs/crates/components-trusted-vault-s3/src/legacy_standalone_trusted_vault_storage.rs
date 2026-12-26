// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/legacy_standalone_trusted_vault_storage.{h,cc}`.
//!
//! The storage keeps the `LocalTrustedVault` proto of one security domain in a
//! file, with a checksum of the serialized data, and upgrades data written by
//! older versions (data versions 0 to 4).
//!
//! The C++ class returns references into its data, and takes callbacks as
//! `FunctionRef`. Here the methods take `&self` and return copies, because the
//! data sits in a `RefCell`, so that a batch can call the storage from inside
//! itself. A mutator must not call the storage, as in C++.
//!
//! The digests (MD5 and SHA-256) are supplied through [`FileDigests`]: no
//! crate has them in a form this module can call directly.
//!
//! The protos are read with [`LocalTrustedVaultFileContent`], which is defined
//! here, not the generated type: the generated type checks its serialized
//! field as UTF-8, while the C++ `string` field holds any bytes.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

use chromium_base::strings::base64_encode;
use chromium_proto::components::trusted_vault::proto::local_trusted_vault::{
    ICloudKeychainRegistrationInfo, LocalDeviceRegistrationInfo, LocalTrustedVault,
    LocalTrustedVaultKey, LocalTrustedVaultPerUser,
};
use chromium_proto::wire::{self, Message};
use components_trusted_vault_s1::proto_string_bytes_conversion::{
    assign_bytes_to_proto_string, proto_string_to_bytes,
};
use components_trusted_vault_s1::standalone_trusted_vault_server_constants::get_constant_trusted_vault_key;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::trusted_vault_histograms::{
    record_trusted_vault_file_read_status_for_security_domain,
    record_trusted_vault_file_write_success_for_security_domain, TrustedVaultFileReadStatusForUma,
};

/// `UserVault`.
pub type UserVault = LocalTrustedVaultPerUser;

const CHROME_SYNC_TRUSTED_VAULT_FILENAME: &str = "trusted_vault.pb";
const PASSKEYS_TRUSTED_VAULT_FILENAME: &str = "passkeys_trusted_vault.pb";
const CURRENT_LOCAL_TRUSTED_VAULT_VERSION: i32 = 4;

/// The digests of the file format. The MD5 digest is an obsolete hash, kept
/// for files that were written before.
pub trait FileDigests {
    /// `crypto::obsolete::Md5::Hash`.
    fn md5(&self, data: &[u8]) -> [u8; 16];

    /// `crypto::hash::Sha256`.
    fn sha256(&self, data: &[u8]) -> [u8; 32];
}

/// `trusted_vault_pb::LocalTrustedVaultFileContent`. The serialized data and
/// the digests are byte strings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalTrustedVaultFileContent {
    pub serialized_local_trusted_vault: Option<Vec<u8>>,
    pub md5_digest_hex_string: Option<Vec<u8>>,
    pub sha256_digest_hex_string: Option<Vec<u8>>,
    /// Fields that this version does not know, as they were read.
    pub unknown_fields: Vec<u8>,
}

impl Message for LocalTrustedVaultFileContent {
    fn merge_field(
        &mut self,
        number: u32,
        tag_wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Bytes>(
                &mut self.serialized_local_trusted_vault,
                1,
                tag_wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Bytes>(
                &mut self.md5_digest_hex_string,
                2,
                tag_wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Bytes>(
                &mut self.sha256_digest_hex_string,
                3,
                tag_wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Bytes>(w, 1, &self.serialized_local_trusted_vault);
        wire::put_opt::<wire::Bytes>(w, 2, &self.md5_digest_hex_string);
        wire::put_opt::<wire::Bytes>(w, 3, &self.sha256_digest_hex_string);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<LocalTrustedVaultFileContent> =
            LazyLock::new(<LocalTrustedVaultFileContent as Default>::default);
        &DEFAULT
    }
}

/// `LegacyPhysicalDeviceStorage`.
pub trait LegacyPhysicalDeviceStorage {
    /// Returns the local device registration info for `gaia_id`. Panics if the
    /// user vault does not exist.
    fn get_local_device_registration_info(&self, gaia_id: &GaiaId) -> LocalDeviceRegistrationInfo;

    /// Runs `mutator` on the local device registration info for `gaia_id`,
    /// creating the user vault if needed, and commits changes to disk once.
    fn mutate_local_device_registration_info(
        &self,
        gaia_id: &GaiaId,
        mutator: &mut dyn FnMut(&mut LocalDeviceRegistrationInfo),
    );

    /// Returns whether the last registration returned local data obsolete.
    fn get_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId) -> bool;

    /// Sets whether the last registration returned local data obsolete.
    fn set_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId, obsolete: bool);
}

/// `LegacyICloudKeychainStorage`.
pub trait LegacyICloudKeychainStorage {
    /// Returns the iCloud Keychain registration info for `gaia_id`. Panics if
    /// the user vault does not exist.
    fn get_icloud_keychain_registration_info(
        &self,
        gaia_id: &GaiaId,
    ) -> ICloudKeychainRegistrationInfo;

    /// Runs `mutator` on the iCloud Keychain registration info for `gaia_id`,
    /// creating the user vault if needed, and commits changes to disk once.
    fn mutate_icloud_keychain_registration_info(
        &self,
        gaia_id: &GaiaId,
        mutator: &mut dyn FnMut(&mut ICloudKeychainRegistrationInfo),
    );

    /// Returns whether the last registration returned local data obsolete.
    fn get_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId) -> bool;

    /// Sets whether the last registration returned local data obsolete.
    fn set_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId, obsolete: bool);
}

/// `LegacyKeyStorage`.
pub trait LegacyKeyStorage {
    /// Returns all vault keys for `gaia_id`, or none if the vault does not exist.
    fn get_vault_keys(&self, gaia_id: &GaiaId) -> Vec<Vec<u8>>;

    /// Returns the version of the last vault key, or 0 if the vault does not exist.
    fn get_last_key_version(&self, gaia_id: &GaiaId) -> i32;

    /// Replaces all vault keys and the last key version for `gaia_id`.
    fn set_vault_keys(&self, gaia_id: &GaiaId, keys: &[Vec<u8>], last_key_version: i32);

    /// Returns whether the keys are marked as stale by the consumer.
    fn get_keys_marked_as_stale_by_consumer(&self, gaia_id: &GaiaId) -> bool;

    /// Sets whether the keys are marked as stale by the consumer.
    fn set_keys_marked_as_stale_by_consumer(&self, gaia_id: &GaiaId, stale: bool);

    /// Returns whether there is any key other than the constant key.
    fn has_non_constant_key(&self, gaia_id: &GaiaId) -> bool;
}

/// `LegacyConnectionThrottlingStorage`.
pub trait LegacyConnectionThrottlingStorage {
    /// Returns the time, in milliseconds since the Unix epoch, of the last
    /// failed request, or 0.
    fn get_last_failed_request_millis(&self, gaia_id: &GaiaId) -> i64;

    /// Sets the time, in milliseconds since the Unix epoch, of the last failed request.
    fn set_last_failed_request_millis(&self, gaia_id: &GaiaId, last_failed_request_millis: i64);
}

/// `LegacyStandaloneTrustedVaultStorage::FileAccess`: the access to the file.
pub trait FileAccess {
    /// Reads the data. Upgrades it if needed and writes the upgrade.
    fn read_from_disk(&mut self) -> LocalTrustedVault;

    /// Writes the data.
    fn write_to_disk(&mut self, data: &LocalTrustedVault);
}

/// `GetBackendFilePath`'s file name for a security domain.
fn backend_file_name(security_domain_id: SecurityDomainId) -> &'static str {
    match security_domain_id {
        SecurityDomainId::ChromeSync => CHROME_SYNC_TRUSTED_VAULT_FILENAME,
        SecurityDomainId::Passkeys => PASSKEYS_TRUSTED_VAULT_FILENAME,
    }
}

/// `MD5StringForTrustedVault`: the lower-case hexadecimal MD5 digest.
fn md5_string_for_trusted_vault(digests: &dyn FileDigests, local_trusted_value: &[u8]) -> String {
    digests
        .md5(local_trusted_value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The `base::Base64Encode` of the SHA-256 digest, as the file stores it.
fn sha256_string_for_trusted_vault(digests: &dyn FileDigests, data: &[u8]) -> String {
    base64_encode(&digests.sha256(data))
}

/// `ReadDataFromDiskImpl`. Records the outcome, and returns the data if the
/// file is valid.
fn read_data_from_disk_impl(
    file_path: &Path,
    security_domain_id: SecurityDomainId,
    digests: &dyn FileDigests,
) -> Option<LocalTrustedVault> {
    let record = |status: TrustedVaultFileReadStatusForUma| {
        record_trusted_vault_file_read_status_for_security_domain(security_domain_id, status);
    };
    if !file_path.exists() {
        record(TrustedVaultFileReadStatusForUma::NotFound);
        return None;
    }
    let Ok(file_content) = std::fs::read(file_path) else {
        record(TrustedVaultFileReadStatusForUma::FileReadFailed);
        return None;
    };
    let Ok(file_proto) = LocalTrustedVaultFileContent::decode(&file_content) else {
        record(TrustedVaultFileReadStatusForUma::FileProtoDeserializationFailed);
        return None;
    };
    let serialized = file_proto
        .serialized_local_trusted_vault
        .as_deref()
        .unwrap_or(&[]);
    let md5_digest = file_proto.md5_digest_hex_string.as_deref().unwrap_or(&[]);
    if md5_string_for_trusted_vault(digests, serialized).as_bytes() != md5_digest {
        record(TrustedVaultFileReadStatusForUma::Md5DigestMismatch);
        return None;
    }
    // Both digests only guard against accidental disk corruption. The SHA-256
    // digest is checked only when the file has it, for files written before it
    // was added.
    if let Some(sha256_digest) = file_proto.sha256_digest_hex_string.as_deref() {
        if sha256_string_for_trusted_vault(digests, serialized).as_bytes() != sha256_digest {
            record(TrustedVaultFileReadStatusForUma::Sha256DigestMismatch);
            return None;
        }
    }
    let Ok(data_proto) = LocalTrustedVault::decode(serialized) else {
        record(TrustedVaultFileReadStatusForUma::DataProtoDeserializationFailed);
        return None;
    };
    record(TrustedVaultFileReadStatusForUma::Success);
    Some(data_proto)
}

/// Makes the temporary file names of this process unique.
static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes `contents` to `path` through a new temporary file, as
/// `ImportantFileWriter::WriteFileAtomically` does. The temporary file is
/// created with mode 0600 and synced before it is renamed into place, because
/// the file holds vault keys.
fn write_file_atomically(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut temp_name = path.as_os_str().to_owned();
    temp_name.push(format!(".{}.{counter}.tmp", std::process::id()));
    let temp_path = PathBuf::from(temp_name);
    let result =
        write_new_file(&temp_path, contents).and_then(|()| std::fs::rename(&temp_path, path));
    if result.is_err() {
        // Best effort: the temporary file is not used any more.
        let _ = std::fs::remove_file(&temp_path);
    }
    result
}

/// Creates `path`, which must not exist, with owner-only permissions, and
/// writes and syncs `contents`.
fn write_new_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

/// `WriteDataToDiskImpl`. Returns whether the write succeeded, and records it.
fn write_data_to_disk_impl(
    data: &LocalTrustedVault,
    file_path: &Path,
    security_domain_id: SecurityDomainId,
    digests: &dyn FileDigests,
) {
    let serialized = data.encode();
    let file_proto = LocalTrustedVaultFileContent {
        md5_digest_hex_string: Some(
            md5_string_for_trusted_vault(digests, &serialized).into_bytes(),
        ),
        sha256_digest_hex_string: Some(
            sha256_string_for_trusted_vault(digests, &serialized).into_bytes(),
        ),
        serialized_local_trusted_vault: Some(serialized),
        unknown_fields: Vec::new(),
    };
    let success = write_file_atomically(file_path, &file_proto.encode()).is_ok();
    // The C++ code logs a failure with DLOG(ERROR).
    record_trusted_vault_file_write_success_for_security_domain(security_domain_id, success);
}

/// The data version of the file is not one that this code can upgrade to the
/// current version.
#[derive(Debug, PartialEq, Eq)]
pub struct UnsupportedDataVersion;

/// `UpgradeToVersion1`.
fn upgrade_to_version1(local_trusted_vault: &mut LocalTrustedVault) {
    let constant_key = get_constant_trusted_vault_key();
    for per_user_vault in &mut local_trusted_vault.user {
        let needs_constant_key = matches!(
            per_user_vault.vault_key.as_slice(),
            [only] if only.key_material() != constant_key.as_slice()
        );
        if needs_constant_key {
            // Add constant key in the beginning: the existing key is copied to
            // the end, and the first key becomes the constant.
            if let Some(first) = per_user_vault.vault_key.first().cloned() {
                per_user_vault.vault_key.push(first);
            }
            if let Some(first) = per_user_vault.vault_key.first_mut() {
                first.key_material = Some(constant_key.clone());
            }
        }
    }
    local_trusted_vault.data_version = Some(1);
}

/// `UpgradeToVersion2`.
fn upgrade_to_version2(local_trusted_vault: &mut LocalTrustedVault) {
    for per_user_vault in &mut local_trusted_vault.user {
        per_user_vault.keys_marked_as_stale_by_consumer = Some(false);
    }
    local_trusted_vault.data_version = Some(2);
}

/// `UpgradeToVersion3`.
fn upgrade_to_version3(local_trusted_vault: &mut LocalTrustedVault) {
    for per_user_vault in &mut local_trusted_vault.user {
        if per_user_vault
            .local_device_registration_info()
            .device_registered_version()
            == 0
        {
            per_user_vault
                .local_device_registration_info
                .get_or_insert_with(Default::default)
                .device_registered = Some(false);
        }
    }
    local_trusted_vault.data_version = Some(3);
}

/// `UpgradeToVersion4`.
fn upgrade_to_version4(local_trusted_vault: &mut LocalTrustedVault) {
    for per_user_vault in &mut local_trusted_vault.user {
        let deprecated = per_user_vault
            .local_device_registration_info
            .as_ref()
            .and_then(|info| info.deprecated_last_registration_returned_local_data_obsolete);
        if let Some(obsolete) = deprecated {
            per_user_vault.last_registration_returned_local_data_obsolete = Some(obsolete);
        }
    }
    local_trusted_vault.data_version = Some(4);
}

/// `UpgradeDataIfNeeded`. Returns whether data was upgraded. A data version
/// that is not known is an error: the C++ `CHECK` stops the process there.
fn upgrade_data_if_needed(data: &mut LocalTrustedVault) -> Result<bool, UnsupportedDataVersion> {
    if data.user.is_empty() {
        // No data, nothing to upgrade.
        data.data_version = Some(CURRENT_LOCAL_TRUSTED_VAULT_VERSION);
        return Ok(false);
    }
    let mut upgraded = false;
    if data.data_version() == 0 {
        upgrade_to_version1(data);
        upgraded = true;
    }
    if data.data_version() == 1 {
        upgrade_to_version2(data);
        upgraded = true;
    }
    if data.data_version() == 2 {
        upgrade_to_version3(data);
        upgraded = true;
    }
    if data.data_version() == 3 {
        upgrade_to_version4(data);
        upgraded = true;
    }
    if data.data_version() != CURRENT_LOCAL_TRUSTED_VAULT_VERSION {
        return Err(UnsupportedDataVersion);
    }
    Ok(upgraded)
}

/// `DefaultFileAccess`: the file of one security domain in a directory.
struct DefaultFileAccess {
    file_path: PathBuf,
    security_domain_id: SecurityDomainId,
    digests: Rc<dyn FileDigests>,
}

impl FileAccess for DefaultFileAccess {
    fn read_from_disk(&mut self) -> LocalTrustedVault {
        let mut data = read_data_from_disk_impl(
            &self.file_path,
            self.security_domain_id,
            self.digests.as_ref(),
        )
        .unwrap_or_default();
        match upgrade_data_if_needed(&mut data) {
            // Only write the file if an upgrade was performed.
            Ok(true) => self.write_to_disk(&data),
            Ok(false) => {}
            // The C++ `CHECK` stops here. The data is treated as empty, and
            // nothing is written, so that the newer file is not overwritten.
            Err(UnsupportedDataVersion) => return LocalTrustedVault::default(),
        }
        data
    }

    fn write_to_disk(&mut self, data: &LocalTrustedVault) {
        write_data_to_disk_impl(
            data,
            &self.file_path,
            self.security_domain_id,
            self.digests.as_ref(),
        );
    }
}

/// The state, behind the `RefCell` of the storage.
struct Inner {
    file_access: Box<dyn FileAccess>,
    data: LocalTrustedVault,
    write_batch_depth: i32,
    has_pending_write: bool,
}

/// `LegacyStandaloneTrustedVaultStorage`.
pub struct LegacyStandaloneTrustedVaultStorage {
    inner: RefCell<Inner>,
}

impl LegacyStandaloneTrustedVaultStorage {
    /// Creates the storage of `security_domain_id` in `base_dir`. Call
    /// [`read_data_from_disk`](Self::read_data_from_disk) before use.
    pub fn new(
        base_dir: &Path,
        security_domain_id: SecurityDomainId,
        digests: Rc<dyn FileDigests>,
    ) -> Self {
        Self::with_file_access(Box::new(DefaultFileAccess {
            file_path: Self::get_backend_file_path(base_dir, security_domain_id),
            security_domain_id,
            digests,
        }))
    }

    /// `CreateForTesting`: creates the storage with a non-default file access.
    pub fn create_for_testing(file_access: Box<dyn FileAccess>) -> Self {
        Self::with_file_access(file_access)
    }

    fn with_file_access(file_access: Box<dyn FileAccess>) -> Self {
        Self {
            inner: RefCell::new(Inner {
                file_access,
                data: LocalTrustedVault::default(),
                write_batch_depth: 0,
                has_pending_write: false,
            }),
        }
    }

    /// `GetBackendFilePath`: the file of `security_domain_id` inside `base_dir`.
    pub fn get_backend_file_path(base_dir: &Path, security_domain_id: SecurityDomainId) -> PathBuf {
        base_dir.join(backend_file_name(security_domain_id))
    }

    /// `ReadDataForMigration`: reads the file of `security_domain_id` in
    /// `base_dir` and upgrades it, without writing. Returns `None` if the file
    /// does not exist, cannot be read or parsed, or has a version that is not
    /// known.
    pub fn read_data_for_migration(
        base_dir: &Path,
        security_domain_id: SecurityDomainId,
        digests: &dyn FileDigests,
    ) -> Option<LocalTrustedVault> {
        let mut data = read_data_from_disk_impl(
            &Self::get_backend_file_path(base_dir, security_domain_id),
            security_domain_id,
            digests,
        )?;
        upgrade_data_if_needed(&mut data).ok()?;
        Some(data)
    }

    /// `ReadDataFromDisk`. Panics if called inside a batch.
    pub fn read_data_from_disk(&self) {
        let mut inner = self.inner.borrow_mut();
        assert_eq!(
            inner.write_batch_depth, 0,
            "ReadDataFromDisk must not run inside a batch"
        );
        inner.data = inner.file_access.read_from_disk();
    }

    /// `BatchMutateStorage`: runs `mutator` and writes the data to disk once at
    /// the end of the outermost batch, if anything changed.
    pub fn batch_mutate_storage(&self, mutator: &mut dyn FnMut()) {
        self.inner.borrow_mut().write_batch_depth += 1;
        mutator();
        let flush = {
            let mut inner = self.inner.borrow_mut();
            inner.write_batch_depth -= 1;
            let flush = inner.write_batch_depth == 0 && inner.has_pending_write;
            if flush {
                inner.has_pending_write = false;
            }
            flush
        };
        if flush {
            Self::write_to_disk(&mut self.inner.borrow_mut());
        }
    }

    /// `WriteToDisk`: writes now, or at the end of the batch.
    fn write_to_disk(inner: &mut Inner) {
        if inner.write_batch_depth > 0 {
            inner.has_pending_write = true;
            return;
        }
        let Inner {
            file_access, data, ..
        } = inner;
        file_access.write_to_disk(data);
    }

    /// `AddUserVault`: adds a per-user vault for `gaia_id`, which must not
    /// exist. Returns a copy of it. Does not write to disk.
    pub fn add_user_vault(&self, gaia_id: &GaiaId) -> UserVault {
        let mut inner = self.inner.borrow_mut();
        assert!(
            Self::find_user_vault_in(&inner.data, gaia_id).is_none(),
            "the user vault must not exist"
        );
        let user_vault = UserVault {
            gaia_id: Some(gaia_id.as_str().as_bytes().to_vec()),
            ..Default::default()
        };
        inner.data.user.push(user_vault.clone());
        user_vault
    }

    fn find_user_vault_in<'a>(
        data: &'a LocalTrustedVault,
        gaia_id: &GaiaId,
    ) -> Option<&'a UserVault> {
        data.user
            .iter()
            .find(|user| user.gaia_id() == gaia_id.as_str().as_bytes())
    }

    /// `FindUserVault`: a copy of the per-user vault for `gaia_id`, if it exists.
    pub fn find_user_vault(&self, gaia_id: &GaiaId) -> Option<UserVault> {
        Self::find_user_vault_in(&self.inner.borrow().data, gaia_id).cloned()
    }

    /// `GetUserVault`: a copy of the per-user vault for `gaia_id`. Panics if it
    /// does not exist.
    pub fn get_user_vault(&self, gaia_id: &GaiaId) -> UserVault {
        let Some(user_vault) = self.find_user_vault(gaia_id) else {
            panic!("the user vault must exist");
        };
        user_vault
    }

    /// `MutateUserVault`: runs `mutator` on the per-user vault for `gaia_id`,
    /// creating it if needed, and commits to disk once. Returns a copy of it.
    pub fn mutate_user_vault(
        &self,
        gaia_id: &GaiaId,
        mutator: &mut dyn FnMut(&mut UserVault),
    ) -> UserVault {
        let mut inner = self.inner.borrow_mut();
        let index = match inner
            .data
            .user
            .iter()
            .position(|user| user.gaia_id() == gaia_id.as_str().as_bytes())
        {
            Some(index) => index,
            None => {
                inner.data.user.push(UserVault {
                    gaia_id: Some(gaia_id.as_str().as_bytes().to_vec()),
                    ..Default::default()
                });
                inner.data.user.len() - 1
            }
        };
        let user_vault = {
            let Some(user_vault) = inner.data.user.get_mut(index) else {
                panic!("the index was just found");
            };
            mutator(user_vault);
            user_vault.clone()
        };
        Self::write_to_disk(&mut inner);
        user_vault
    }

    /// `RemoveUserVaults`: removes the per-user vaults for which `predicate`
    /// is true. Writes to disk only if one was removed.
    pub fn remove_user_vaults(&self, predicate: &mut dyn FnMut(&UserVault) -> bool) {
        let mut inner = self.inner.borrow_mut();
        let before = inner.data.user.len();
        inner.data.user.retain(|user| !predicate(user));
        if inner.data.user.len() == before {
            return;
        }
        Self::write_to_disk(&mut inner);
    }

    /// `GetAllVaultKeys`: the key material of every key of the vault.
    pub fn get_all_vault_keys(per_user_vault: &UserVault) -> Vec<Vec<u8>> {
        per_user_vault
            .vault_key
            .iter()
            .map(|key| proto_string_to_bytes(key.key_material()))
            .collect()
    }
}

impl LegacyPhysicalDeviceStorage for LegacyStandaloneTrustedVaultStorage {
    fn get_local_device_registration_info(&self, gaia_id: &GaiaId) -> LocalDeviceRegistrationInfo {
        self.get_user_vault(gaia_id)
            .local_device_registration_info()
            .clone()
    }

    fn mutate_local_device_registration_info(
        &self,
        gaia_id: &GaiaId,
        mutator: &mut dyn FnMut(&mut LocalDeviceRegistrationInfo),
    ) {
        self.mutate_user_vault(gaia_id, &mut |user_vault| {
            mutator(
                user_vault
                    .local_device_registration_info
                    .get_or_insert_with(Default::default),
            );
        });
    }

    fn get_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId) -> bool {
        LegacyStandaloneTrustedVaultStorage::get_last_registration_returned_local_data_obsolete(
            self, gaia_id,
        )
    }

    fn set_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId, obsolete: bool) {
        LegacyStandaloneTrustedVaultStorage::set_last_registration_returned_local_data_obsolete(
            self, gaia_id, obsolete,
        )
    }
}

impl LegacyICloudKeychainStorage for LegacyStandaloneTrustedVaultStorage {
    fn get_icloud_keychain_registration_info(
        &self,
        gaia_id: &GaiaId,
    ) -> ICloudKeychainRegistrationInfo {
        self.get_user_vault(gaia_id)
            .icloud_keychain_registration_info()
            .clone()
    }

    fn mutate_icloud_keychain_registration_info(
        &self,
        gaia_id: &GaiaId,
        mutator: &mut dyn FnMut(&mut ICloudKeychainRegistrationInfo),
    ) {
        self.mutate_user_vault(gaia_id, &mut |user_vault| {
            mutator(
                user_vault
                    .icloud_keychain_registration_info
                    .get_or_insert_with(Default::default),
            );
        });
    }

    fn get_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId) -> bool {
        LegacyStandaloneTrustedVaultStorage::get_last_registration_returned_local_data_obsolete(
            self, gaia_id,
        )
    }

    fn set_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId, obsolete: bool) {
        LegacyStandaloneTrustedVaultStorage::set_last_registration_returned_local_data_obsolete(
            self, gaia_id, obsolete,
        )
    }
}

impl LegacyStandaloneTrustedVaultStorage {
    /// `GetLastRegistrationReturnedLocalDataObsolete`: false if the vault does
    /// not exist.
    pub fn get_last_registration_returned_local_data_obsolete(&self, gaia_id: &GaiaId) -> bool {
        Self::find_user_vault_in(&self.inner.borrow().data, gaia_id)
            .is_some_and(|user| user.last_registration_returned_local_data_obsolete())
    }

    /// `SetLastRegistrationReturnedLocalDataObsolete`.
    pub fn set_last_registration_returned_local_data_obsolete(
        &self,
        gaia_id: &GaiaId,
        obsolete: bool,
    ) {
        self.mutate_user_vault(gaia_id, &mut |user_vault| {
            user_vault.last_registration_returned_local_data_obsolete = Some(obsolete);
        });
    }
}

impl LegacyKeyStorage for LegacyStandaloneTrustedVaultStorage {
    fn get_vault_keys(&self, gaia_id: &GaiaId) -> Vec<Vec<u8>> {
        self.find_user_vault(gaia_id)
            .map_or_else(Vec::new, |user_vault| Self::get_all_vault_keys(&user_vault))
    }

    fn get_last_key_version(&self, gaia_id: &GaiaId) -> i32 {
        self.find_user_vault(gaia_id)
            .map_or(0, |user_vault| user_vault.last_vault_key_version())
    }

    fn set_vault_keys(&self, gaia_id: &GaiaId, keys: &[Vec<u8>], last_key_version: i32) {
        self.mutate_user_vault(gaia_id, &mut |user_vault| {
            user_vault.last_vault_key_version = Some(last_key_version);
            user_vault.vault_key.clear();
            for key in keys {
                let mut key_material = Vec::new();
                assign_bytes_to_proto_string(key, &mut key_material);
                user_vault.vault_key.push(LocalTrustedVaultKey {
                    key_material: Some(key_material),
                    unknown_fields: Vec::new(),
                });
            }
        });
    }

    fn get_keys_marked_as_stale_by_consumer(&self, gaia_id: &GaiaId) -> bool {
        self.find_user_vault(gaia_id)
            .is_some_and(|user_vault| user_vault.keys_marked_as_stale_by_consumer())
    }

    fn set_keys_marked_as_stale_by_consumer(&self, gaia_id: &GaiaId, stale: bool) {
        self.mutate_user_vault(gaia_id, &mut |user_vault| {
            user_vault.keys_marked_as_stale_by_consumer = Some(stale);
        });
    }

    fn has_non_constant_key(&self, gaia_id: &GaiaId) -> bool {
        let Some(user_vault) = self.find_user_vault(gaia_id) else {
            return false;
        };
        let constant_key = get_constant_trusted_vault_key();
        user_vault
            .vault_key
            .iter()
            .any(|key| key.key_material() != constant_key.as_slice())
    }
}

impl LegacyConnectionThrottlingStorage for LegacyStandaloneTrustedVaultStorage {
    fn get_last_failed_request_millis(&self, gaia_id: &GaiaId) -> i64 {
        self.find_user_vault(gaia_id).map_or(0, |user_vault| {
            user_vault.last_failed_request_millis_since_unix_epoch()
        })
    }

    fn set_last_failed_request_millis(&self, gaia_id: &GaiaId, last_failed_request_millis: i64) {
        self.mutate_user_vault(gaia_id, &mut |user_vault| {
            user_vault.last_failed_request_millis_since_unix_epoch =
                Some(last_failed_request_millis);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crypto_s1::hash::sha256;
    use crypto_s1::reference::ReferencePrimitives;

    use super::*;
    use crate::trusted_vault_histograms::histograms;

    /// The MD5 digest of `message`, from RFC 1321. Test-only: the file format
    /// needs the digest, and no crate has MD5 that tests can call.
    fn md5_reference(message: &[u8]) -> [u8; 16] {
        const SHIFTS: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20,
            5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        let constants: Vec<u32> = (0..64u32)
            .map(|i| ((f64::from(i) + 1.0).sin().abs() * 4_294_967_296.0) as u32)
            .collect();
        let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        let mut data = message.to_vec();
        let bit_length = (message.len() as u64).wrapping_mul(8);
        data.push(0x80);
        while data.len() % 64 != 56 {
            data.push(0);
        }
        data.extend_from_slice(&bit_length.to_le_bytes());
        for chunk in data.chunks_exact(64) {
            let words: Vec<u32> = chunk
                .chunks_exact(4)
                .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
                .collect();
            let [mut a, mut b, mut c, mut d] = state;
            for i in 0..64usize {
                let (f, g) = match i / 16 {
                    0 => ((b & c) | (!b & d), i),
                    1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    2 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                let (Some(&k), Some(&word), Some(&shift)) =
                    (constants.get(i), words.get(g), SHIFTS.get(i))
                else {
                    unreachable!("all tables have 64 entries");
                };
                let f = f.wrapping_add(a).wrapping_add(k).wrapping_add(word);
                a = d;
                d = c;
                c = b;
                b = b.wrapping_add(f.rotate_left(shift));
            }
            state = [
                state[0].wrapping_add(a),
                state[1].wrapping_add(b),
                state[2].wrapping_add(c),
                state[3].wrapping_add(d),
            ];
        }
        let mut digest = [0u8; 16];
        for (index, word) in state.iter().enumerate() {
            digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        digest
    }

    struct TestDigests;

    impl FileDigests for TestDigests {
        fn md5(&self, data: &[u8]) -> [u8; 16] {
            md5_reference(data)
        }

        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            sha256(&ReferencePrimitives, data)
        }
    }

    #[test]
    fn md5_reference_matches_known_digests() {
        let hex = |digest: [u8; 16]| -> String {
            digest.iter().map(|byte| format!("{byte:02x}")).collect()
        };
        assert_eq!(hex(md5_reference(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(
            hex(md5_reference(b"abc")),
            "900150983cd24fb0d6963f7d28e17f72"
        );
    }

    /// A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "legacy-trusted-vault-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::SeqCst)
            ));
            assert!(std::fs::create_dir_all(&path).is_ok());
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Fixture {
        dir: TempDir,
        storage: LegacyStandaloneTrustedVaultStorage,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = TempDir::new();
            let storage = LegacyStandaloneTrustedVaultStorage::new(
                &dir.0,
                SecurityDomainId::ChromeSync,
                Rc::new(TestDigests),
            );
            Self { dir, storage }
        }

        fn file_path(&self) -> PathBuf {
            self.dir.0.join("trusted_vault.pb")
        }
    }

    const READ_STATUS: &str = "TrustedVault.FileReadStatus.ChromeSync";
    const WRITE_SUCCESS: &str = "TrustedVault.FileWriteSuccess.ChromeSync";

    fn gaia(text: &str) -> GaiaId {
        GaiaId::new(text.to_string())
    }

    fn user_with_id(gaia_id: &str) -> UserVault {
        UserVault {
            gaia_id: Some(gaia_id.as_bytes().to_vec()),
            ..Default::default()
        }
    }

    fn key_with_material(bytes: &[u8]) -> LocalTrustedVaultKey {
        let mut key_material = Vec::new();
        assign_bytes_to_proto_string(bytes, &mut key_material);
        LocalTrustedVaultKey {
            key_material: Some(key_material),
            ..Default::default()
        }
    }

    fn key_materials(user: &UserVault) -> Vec<Vec<u8>> {
        user.vault_key
            .iter()
            .map(|key| key.key_material().to_vec())
            .collect()
    }

    /// `WriteLocalTrustedVaultFile`.
    fn write_local_trusted_vault_file(proto: &LocalTrustedVault, path: &Path) -> bool {
        let serialized = proto.encode();
        let file_proto = LocalTrustedVaultFileContent {
            md5_digest_hex_string: Some(
                md5_string_for_trusted_vault(&TestDigests, &serialized).into_bytes(),
            ),
            sha256_digest_hex_string: Some(
                sha256_string_for_trusted_vault(&TestDigests, &serialized).into_bytes(),
            ),
            serialized_local_trusted_vault: Some(serialized),
            unknown_fields: Vec::new(),
        };
        std::fs::write(path, file_proto.encode()).is_ok()
    }

    /// `ReadLocalTrustedVaultFile`: an empty proto if the file is not valid.
    fn read_local_trusted_vault_file(path: &Path) -> LocalTrustedVault {
        let Ok(file_content) = std::fs::read(path) else {
            return LocalTrustedVault::default();
        };
        let Ok(file_proto) = LocalTrustedVaultFileContent::decode(&file_content) else {
            return LocalTrustedVault::default();
        };
        let serialized = file_proto
            .serialized_local_trusted_vault
            .as_deref()
            .unwrap_or(&[]);
        if md5_string_for_trusted_vault(&TestDigests, serialized).as_bytes()
            != file_proto.md5_digest_hex_string.as_deref().unwrap_or(&[])
        {
            return LocalTrustedVault::default();
        }
        if sha256_string_for_trusted_vault(&TestDigests, serialized).as_bytes()
            != file_proto
                .sha256_digest_hex_string
                .as_deref()
                .unwrap_or(&[])
        {
            return LocalTrustedVault::default();
        }
        LocalTrustedVault::decode(serialized).unwrap_or_default()
    }

    fn assert_unique_sample(name: &str, sample: i64, count: usize) {
        assert_eq!(histograms().samples(name), vec![sample; count]);
    }

    #[test]
    fn should_record_not_found_when_reading_file() {
        let fixture = Fixture::new();
        fixture.storage.read_data_from_disk();
        assert_unique_sample(READ_STATUS, 1, 1);
    }

    #[test]
    fn should_record_md5_digest_mismatch_when_reading_file() {
        let fixture = Fixture::new();
        let file_proto = LocalTrustedVaultFileContent {
            md5_digest_hex_string: Some(b"corrupted_md5_digest".to_vec()),
            ..Default::default()
        };
        assert!(std::fs::write(fixture.file_path(), file_proto.encode()).is_ok());
        fixture.storage.read_data_from_disk();
        assert_unique_sample(READ_STATUS, 3, 1);
    }

    #[test]
    fn should_record_file_proto_deserialization_failed_when_reading_file() {
        let fixture = Fixture::new();
        assert!(std::fs::write(fixture.file_path(), b"corrupted_proto").is_ok());
        fixture.storage.read_data_from_disk();
        assert_unique_sample(READ_STATUS, 4, 1);
    }

    #[test]
    fn should_record_data_proto_deserialization_failed_when_reading_file() {
        let fixture = Fixture::new();
        let corrupted_serialized_data_proto = b"corrupted_proto".to_vec();
        let file_proto = LocalTrustedVaultFileContent {
            md5_digest_hex_string: Some(
                md5_string_for_trusted_vault(&TestDigests, &corrupted_serialized_data_proto)
                    .into_bytes(),
            ),
            serialized_local_trusted_vault: Some(corrupted_serialized_data_proto),
            ..Default::default()
        };
        assert!(std::fs::write(fixture.file_path(), file_proto.encode()).is_ok());
        fixture.storage.read_data_from_disk();
        assert_unique_sample(READ_STATUS, 5, 1);
    }

    #[test]
    fn should_record_sha256_digest_mismatch_when_reading_file() {
        let fixture = Fixture::new();
        // Set MD5 hash as normal since it takes precedence.
        let file_proto = LocalTrustedVaultFileContent {
            md5_digest_hex_string: Some(
                md5_string_for_trusted_vault(&TestDigests, &[]).into_bytes(),
            ),
            sha256_digest_hex_string: Some(b"not_correct_digest".to_vec()),
            ..Default::default()
        };
        assert!(std::fs::write(fixture.file_path(), file_proto.encode()).is_ok());
        fixture.storage.read_data_from_disk();
        assert_unique_sample(READ_STATUS, 6, 1);
    }

    #[test]
    fn should_read_and_find_user_keys() {
        let fixture = Fixture::new();
        let key1 = vec![0, 1, 2, 3, 4];
        let key2 = vec![1, 2, 3, 4];
        let key3 = vec![2, 3, 4];
        let key4 = vec![3, 4];
        let initial_data = LocalTrustedVault {
            user: vec![
                UserVault {
                    vault_key: vec![key_with_material(&key1), key_with_material(&key2)],
                    ..user_with_id("user1")
                },
                UserVault {
                    vault_key: vec![key_with_material(&key3), key_with_material(&key4)],
                    ..user_with_id("user2")
                },
            ],
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &initial_data,
            &fixture.file_path()
        ));

        fixture.storage.read_data_from_disk();
        assert_unique_sample(READ_STATUS, 0, 1);

        let stored1 = fixture.storage.find_user_vault(&gaia("user1"));
        assert_eq!(
            stored1.as_ref().map(key_materials),
            Some(vec![key1.clone(), key2.clone()])
        );
        let stored2 = fixture.storage.find_user_vault(&gaia("user2"));
        assert_eq!(stored2.as_ref().map(key_materials), Some(vec![key3, key4]));
    }

    #[test]
    fn should_add_and_store_user_keys() {
        let fixture = Fixture::new();
        let key1 = vec![0, 1, 2, 3, 4];
        let key2 = vec![1, 2, 3, 4];
        let key3 = vec![2, 3, 4];
        let storage = &fixture.storage;
        storage.mutate_user_vault(&gaia("user1"), &mut |user_data| {
            user_data.vault_key.push(key_with_material(&key1));
            user_data.last_vault_key_version = Some(7);
        });
        storage.mutate_user_vault(&gaia("user2"), &mut |user_data| {
            user_data.vault_key.push(key_with_material(&key2));
            user_data.vault_key.push(key_with_material(&key3));
            user_data.last_vault_key_version = Some(9);
        });
        assert_eq!(histograms().samples(WRITE_SUCCESS), vec![1, 1]);

        // Read the file from disk.
        let proto = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(proto.user.len(), 2);
        assert_eq!(key_materials(&proto.user[0]), vec![key1]);
        assert_eq!(proto.user[0].last_vault_key_version(), 7);
        assert_eq!(key_materials(&proto.user[1]), vec![key2, key3]);
        assert_eq!(proto.user[1].last_vault_key_version(), 9);
    }

    #[test]
    fn should_remove_user() {
        let fixture = Fixture::new();
        let key1 = vec![0, 1, 2, 3, 4];
        let key2 = vec![1, 2, 3, 4];
        let key3 = vec![2, 3, 4];
        let key4 = vec![3, 4];
        let initial_data = LocalTrustedVault {
            user: vec![
                UserVault {
                    vault_key: vec![key_with_material(&key1), key_with_material(&key2)],
                    ..user_with_id("user1")
                },
                UserVault {
                    vault_key: vec![key_with_material(&key3), key_with_material(&key4)],
                    ..user_with_id("user2")
                },
            ],
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &initial_data,
            &fixture.file_path()
        ));
        fixture.storage.read_data_from_disk();

        fixture
            .storage
            .remove_user_vaults(&mut |user_data| user_data.gaia_id() == b"user2");

        // Read the file from disk.
        let proto = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(proto.user.len(), 1);
        assert_eq!(proto.user[0].gaia_id(), b"user1");
        assert_eq!(key_materials(&proto.user[0]), vec![key1, key2]);
    }

    #[test]
    fn should_upgrade_to_version1_and_fix_missing_constant_key() {
        let fixture = Fixture::new();
        let key1 = vec![0, 1, 2, 3, 4];
        let key2 = vec![1, 2, 3, 4];
        let constant = get_constant_trusted_vault_key();
        // user1 is affected by crbug.com/1267391, user2 is not.
        let initial_data = LocalTrustedVault {
            user: vec![
                UserVault {
                    vault_key: vec![key_with_material(&key1)],
                    ..user_with_id("user1")
                },
                UserVault {
                    vault_key: vec![key_with_material(&constant), key_with_material(&key2)],
                    ..user_with_id("user2")
                },
            ],
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &initial_data,
            &fixture.file_path()
        ));

        // Storage should fix corrupted data and write new state.
        fixture.storage.read_data_from_disk();

        let proto = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(proto.user.len(), 2);
        // Constant key should be added for the first user.
        assert_eq!(key_materials(&proto.user[0]), vec![constant.clone(), key1]);
        // Sanity check that state for the second user isn't changed.
        assert_eq!(key_materials(&proto.user[1]), vec![constant, key2]);
        assert!(proto.data_version() >= 1);
    }

    #[test]
    fn should_upgrade_all_users_data_to_version2_and_reset_keys_are_stale() {
        let fixture = Fixture::new();
        let initial_data = LocalTrustedVault {
            user: vec![
                UserVault {
                    keys_marked_as_stale_by_consumer: Some(true),
                    ..user_with_id("user1")
                },
                UserVault {
                    keys_marked_as_stale_by_consumer: Some(true),
                    ..user_with_id("user2")
                },
            ],
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &initial_data,
            &fixture.file_path()
        ));

        // Storage should reset `keys_marked_as_stale_by_consumer` for both
        // accounts and write new state.
        fixture.storage.read_data_from_disk();

        let new_data = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(new_data.user.len(), 2);
        assert!(!new_data.user[0].keys_marked_as_stale_by_consumer());
        assert!(!new_data.user[1].keys_marked_as_stale_by_consumer());
        assert!(new_data.data_version() >= 2);
    }

    /// The private key material of the test devices. The upgrade does not read
    /// it, so any bytes serve.
    const TEST_PRIVATE_KEY: &[u8] = &[7u8; 32];

    fn device_info(device_registered: bool, version: i32) -> LocalDeviceRegistrationInfo {
        LocalDeviceRegistrationInfo {
            device_registered: Some(device_registered),
            device_registered_version: Some(version),
            private_key_material: Some(TEST_PRIVATE_KEY.to_vec()),
            ..Default::default()
        }
    }

    #[test]
    fn should_upgrade_to_version3() {
        let fixture = Fixture::new();
        // First user has `device_registered_version` set to 0.
        // Second user has `device_registered_version` set to 1.
        let initial_data = LocalTrustedVault {
            user: vec![
                UserVault {
                    local_device_registration_info: Some(device_info(true, 0)),
                    ..user_with_id("user1")
                },
                UserVault {
                    local_device_registration_info: Some(device_info(true, 1)),
                    keys_marked_as_stale_by_consumer: Some(true),
                    ..user_with_id("user2")
                },
            ],
            data_version: Some(2),
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &initial_data,
            &fixture.file_path()
        ));

        // Storage should reset `device_registered` for the first user (since
        // `device_registered_version` is 0), but keep it for the second user.
        fixture.storage.read_data_from_disk();

        let new_data = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(new_data.user.len(), 2);
        assert!(!new_data.user[0]
            .local_device_registration_info()
            .device_registered());
        assert!(new_data.user[1]
            .local_device_registration_info()
            .device_registered());
        assert!(new_data.data_version() >= 3);
    }

    #[test]
    fn should_upgrade_to_version4() {
        let fixture = Fixture::new();
        // First user has `last_registration_returned_local_data_obsolete` unset.
        // Second user has the deprecated field set to true.
        let initial_data = LocalTrustedVault {
            user: vec![
                UserVault {
                    local_device_registration_info: Some(LocalDeviceRegistrationInfo {
                        device_registered: Some(true),
                        private_key_material: Some(TEST_PRIVATE_KEY.to_vec()),
                        ..Default::default()
                    }),
                    ..user_with_id("user1")
                },
                UserVault {
                    local_device_registration_info: Some(LocalDeviceRegistrationInfo {
                        device_registered: Some(true),
                        private_key_material: Some(TEST_PRIVATE_KEY.to_vec()),
                        deprecated_last_registration_returned_local_data_obsolete: Some(true),
                        ..Default::default()
                    }),
                    ..user_with_id("user2")
                },
            ],
            data_version: Some(3),
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &initial_data,
            &fixture.file_path()
        ));

        // Storage should populate per-user `last_registration_returned_local_data_obsolete`
        // from the deprecated fields.
        fixture.storage.read_data_from_disk();

        let new_data = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(new_data.user.len(), 2);
        assert!(!new_data.user[0].has_last_registration_returned_local_data_obsolete());
        assert!(new_data.user[1].last_registration_returned_local_data_obsolete());
        assert!(new_data.data_version() >= 4);
    }

    #[cfg(unix)]
    #[test]
    fn should_write_file_readable_only_by_its_owner() {
        use std::os::unix::fs::PermissionsExt;

        let fixture = Fixture::new();
        let path = fixture.file_path();
        assert!(write_file_atomically(&path, b"vault data").is_ok());
        let mode = std::fs::metadata(&path).map(|meta| meta.permissions().mode() & 0o777);
        assert_eq!(mode.ok(), Some(0o600));
        assert_eq!(std::fs::read(&path).ok(), Some(b"vault data".to_vec()));
        // The temporary file is renamed, so only the target is left.
        let entries = std::fs::read_dir(&fixture.dir.0).map(|entries| entries.count());
        assert_eq!(entries.ok(), Some(1));
    }

    #[test]
    fn should_not_write_empty_data() {
        let fixture = Fixture::new();
        fixture.storage.read_data_from_disk();
        assert!(!fixture.file_path().exists());
    }

    #[test]
    fn get_user_vault() {
        let fixture = Fixture::new();
        fixture
            .storage
            .mutate_user_vault(&gaia("user1"), &mut |_| {});
        let user_vault = fixture.storage.get_user_vault(&gaia("user1"));
        assert_eq!(user_vault.gaia_id(), b"user1");
    }

    #[test]
    fn mutate_user_vault() {
        let fixture = Fixture::new();
        let mutated_vault = fixture
            .storage
            .mutate_user_vault(&gaia("user1"), &mut |user_vault| {
                user_vault.last_vault_key_version = Some(7);
            });
        assert_eq!(mutated_vault.last_vault_key_version(), 7);
        assert_eq!(
            fixture
                .storage
                .get_user_vault(&gaia("user1"))
                .last_vault_key_version(),
            7
        );

        // Verify that changes were committed to disk automatically.
        let file_proto = read_local_trusted_vault_file(&fixture.file_path());
        assert_eq!(file_proto.user.len(), 1);
        assert_eq!(file_proto.user[0].last_vault_key_version(), 7);
    }

    #[test]
    fn read_data_for_migration() {
        let fixture = Fixture::new();
        let base = fixture.dir.0.clone();
        // Missing file should return None.
        assert!(
            LegacyStandaloneTrustedVaultStorage::read_data_for_migration(
                &base,
                SecurityDomainId::ChromeSync,
                &TestDigests,
            )
            .is_none()
        );

        // Corrupted file should return None.
        assert!(std::fs::write(fixture.file_path(), b"corrupted_proto").is_ok());
        assert!(
            LegacyStandaloneTrustedVaultStorage::read_data_for_migration(
                &base,
                SecurityDomainId::ChromeSync,
                &TestDigests,
            )
            .is_none()
        );

        // Valid v0 file should be read and upgraded to v4.
        let non_constant_key = vec![1, 2, 3, 4];
        let v0_data = LocalTrustedVault {
            data_version: Some(0),
            user: vec![UserVault {
                vault_key: vec![key_with_material(&non_constant_key)],
                keys_marked_as_stale_by_consumer: Some(true),
                local_device_registration_info: Some(LocalDeviceRegistrationInfo {
                    device_registered: Some(true),
                    device_registered_version: Some(0),
                    deprecated_last_registration_returned_local_data_obsolete: Some(true),
                    ..Default::default()
                }),
                ..user_with_id("user1")
            }],
            ..Default::default()
        };
        assert!(write_local_trusted_vault_file(
            &v0_data,
            &fixture.file_path()
        ));

        let Some(migrated_data) = LegacyStandaloneTrustedVaultStorage::read_data_for_migration(
            &base,
            SecurityDomainId::ChromeSync,
            &TestDigests,
        ) else {
            panic!("the valid file must be read");
        };
        assert_eq!(migrated_data.data_version(), 4);
        assert_eq!(migrated_data.user.len(), 1);
        assert_eq!(
            key_materials(&migrated_data.user[0]),
            vec![get_constant_trusted_vault_key(), non_constant_key]
        );
        assert!(!migrated_data.user[0].keys_marked_as_stale_by_consumer());
        assert!(!migrated_data.user[0]
            .local_device_registration_info()
            .device_registered());
        assert!(migrated_data.user[0].last_registration_returned_local_data_obsolete());
    }

    #[test]
    fn should_batch_mutations_into_single_disk_write() {
        let fixture = Fixture::new();
        let storage = &fixture.storage;
        let gaia_id = gaia("user1");
        let keys = vec![vec![1u8, 2, 3]];
        storage.read_data_from_disk();

        // No-op batch must not write to disk.
        storage.batch_mutate_storage(&mut || {});
        assert_eq!(histograms().total(WRITE_SUCCESS), 0);

        // Multiple and nested mutations coalesce into a single disk write.
        storage.batch_mutate_storage(&mut || {
            storage.set_keys_marked_as_stale_by_consumer(&gaia_id, true);
            storage.batch_mutate_storage(&mut || {
                storage.set_vault_keys(&gaia_id, &keys, 4);
            });
            storage.set_last_failed_request_millis(&gaia_id, 12345);
        });
        assert_unique_sample(WRITE_SUCCESS, 1, 1);

        storage.read_data_from_disk();
        assert_eq!(storage.get_vault_keys(&gaia_id), keys);
        assert_eq!(storage.get_last_key_version(&gaia_id), 4);
        assert!(storage.get_keys_marked_as_stale_by_consumer(&gaia_id));
        assert_eq!(storage.get_last_failed_request_millis(&gaia_id), 12345);
    }
}

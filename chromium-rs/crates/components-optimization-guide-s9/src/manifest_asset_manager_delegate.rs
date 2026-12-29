// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/manifest_asset_manager_delegate.h`
//! and `.cc`.

use std::cell::Cell;
use std::path::Path;
use std::rc::Weak;

use chromium_base::strings::hex_decode;
use chromium_base::value::Dict;
use components_update_client_s1::version::Version;
use crypto_s1::sha2::SHA256_LENGTH;

use crate::byte_size::ByteSize;
use crate::manifest_provider::ManifestProvider;

/// `crx_file::id_util::GenerateIdFromHash`. The file belongs to another
/// slice, so the two lines it needs are copied here: the first 16 bytes of
/// the hash, as lowercase hex digits in the alphabet `a` to `p`.
fn generate_id_from_hash(hash: &[u8]) -> String {
    let mut id = String::with_capacity(32);
    for byte in hash.iter().take(16) {
        for nibble in [byte >> 4, byte & 0x0f] {
            id.push(char::from(b'a' + nibble));
        }
    }
    id
}

/// Converts a 64-character hex-encoded SHA256 public key hash into a 32-char
/// CRX component ID, or returns `None` if `public_key_hex` is not a valid
/// SHA256 hex string.
pub fn get_crx_id_from_public_key_hex(public_key_hex: &str) -> Option<String> {
    let public_key_hash = hex_decode(public_key_hex)?;
    if public_key_hash.len() != SHA256_LENGTH {
        return None;
    }
    Some(generate_id_from_hash(&public_key_hash))
}

/// `ManifestMonitorDelegate::DiskSpaceCheckReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskSpaceCheckReason {
    Initialization,
    AssetRegistration,
}

impl DiskSpaceCheckReason {
    fn bit(self) -> u8 {
        match self {
            DiskSpaceCheckReason::Initialization => 1,
            DiskSpaceCheckReason::AssetRegistration => 2,
        }
    }
}

/// The `base::EnumSet<DiskSpaceCheckReason>` that a delegate keeps for
/// `SetDiskSpaceCheckPriority`. Each delegate owns one.
#[derive(Debug, Default)]
pub struct DiskSpaceCheckPriorityReasons {
    bits: Cell<u8>,
}

impl DiskSpaceCheckPriorityReasons {
    fn put(&self, reason: DiskSpaceCheckReason) {
        self.bits.set(self.bits.get() | reason.bit());
    }

    fn remove(&self, reason: DiskSpaceCheckReason) {
        self.bits.set(self.bits.get() & !reason.bit());
    }

    fn is_empty(&self) -> bool {
        self.bits.get() == 0
    }
}

/// Callback for free disk space, `base::OnceCallback<void(std::optional<base::ByteSize>)>`.
pub type FreeDiskSpaceCallback = Box<dyn FnOnce(Option<ByteSize>)>;

/// Delegate for `ManifestMonitor` to avoid depending on the InstallPolicy
/// directly. The C++ base class also holds the disk space priority reasons;
/// here the delegate keeps them and returns them from
/// `disk_space_priority_reasons`.
pub trait ManifestMonitorDelegate: ManifestProvider {
    /// Gets the free disk space in the install directory, or `None` if
    /// unknown. The callback must be invoked asynchronously.
    fn get_free_disk_space(&self, callback: FreeDiskSpaceCallback);

    /// Gets the available free disk space in the component updater staging
    /// directory, or `None` if unknown. The callback may run synchronously.
    fn get_staging_free_disk_space(&self, callback: FreeDiskSpaceCallback);

    /// The reasons that are currently set by `set_disk_space_check_priority`.
    fn disk_space_priority_reasons(&self) -> &DiskSpaceCheckPriorityReasons;

    /// Applies the combined priority. Delegates without background disk work
    /// need not override this.
    fn update_disk_space_check_priority(&self, _user_visible: bool) {}

    /// Promotes queued and subsequent disk checks while any reason needs them.
    /// Each caller must clear its reason when its disk-dependent work completes.
    fn set_disk_space_check_priority(&self, reason: DiskSpaceCheckReason, user_visible: bool) {
        let reasons = self.disk_space_priority_reasons();
        let was_user_visible = !reasons.is_empty();
        if user_visible {
            reasons.put(reason);
        } else {
            reasons.remove(reason);
        }
        if was_user_visible != !reasons.is_empty() {
            self.update_disk_space_check_priority(!reasons.is_empty());
        }
    }
}

/// One installed manifest-controlled asset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledAsset {
    pub public_key_hex: String,
    /// The inferred version of the asset, or `None` if the asset directory
    /// exists on disk but has no usable version.
    pub version: Option<Version>,
}

pub mod asset_manager {
    use std::path::Path;

    use components_bookmarks_s2::crx_update_item::ComponentState;
    use components_update_client_s1::update_client_errors::{Error, ErrorCategory};
    use components_update_client_s1::version::Version;

    /// `ManifestAssetManagerDelegate::AssetManager`. Interface for callbacks
    /// from the delegate to the manager. All methods must be invoked on the
    /// `AssetManager`'s sequence.
    pub trait AssetManager {
        /// Called when a component has been successfully installed or updated,
        /// or during registration if a valid version is already present on
        /// disk. When an existing version is found on disk during registration,
        /// `on_asset_ready` and `installer_registered` must be invoked
        /// back-to-back in the same task, with no intervening tasks on the
        /// `AssetManager` sequence.
        fn on_asset_ready(&self, public_key: &str, version: &Version, install_dir: &Path);

        /// Called when a component has been completely uninstalled.
        fn on_asset_uninstalled(&self, public_key: &str);

        /// Called when the component installer has finished registering the
        /// asset. When an existing version is found on disk during
        /// registration, this must be invoked back-to-back after
        /// `on_asset_ready` in the same task.
        fn installer_registered(&self, public_key: &str, version: &str);

        /// Called once per `request_update` when the update finishes, after
        /// `on_asset_ready` if it installed the asset. Not called if a later
        /// `request_update`, `register_on_demand_component` or `uninstall` for
        /// the same key supersedes it.
        fn on_update_request_complete(&self, public_key: &str, error: Error);

        /// Called when the network connection transitions between metered and
        /// unmetered, or reconnects to an unmetered network after being offline.
        fn on_metered_connection_changed(&self);

        /// Called when a registered component reaches a terminal update state.
        fn on_asset_update_event(
            &self,
            public_key: &str,
            state: ComponentState,
            error_category: ErrorCategory,
            error_code: i32,
        );
    }
}

/// Callback for the installed assets, `base::OnceCallback<void(std::vector<InstalledAsset>)>`.
pub type InstalledAssetsCallback = Box<dyn FnOnce(Vec<InstalledAsset>)>;

/// Delegate to bridge the gap to the platform-specific download mechanism
/// (e.g., Chrome Component Updater on Desktop, AICore on Android).
pub trait ManifestAssetManagerDelegate: ManifestMonitorDelegate {
    /// Sets the manager that receives callbacks from this delegate. Must be
    /// called before any other method.
    fn set_asset_manager(&self, manager: Weak<dyn asset_manager::AssetManager>);

    /// Returns whether the current network connection is metered.
    fn is_connection_metered(&self) -> bool {
        false
    }

    /// Registers the component installer for `public_key_hex`.
    fn register_on_demand_component(
        &self,
        public_key_hex: &str,
        target_version: &str,
        component_name: &str,
    );

    /// Uninstalls a component and frees disk space.
    fn uninstall(&self, public_key_hex: &str);

    /// Triggers an immediate update check for a component. Completion is
    /// always reported asynchronously via
    /// `AssetManager::on_update_request_complete`.
    fn request_update(&self, public_key_hex: &str, is_background: bool);

    /// Lists all manifest-controlled assets currently installed on disk.
    fn get_installed_assets(&self, callback: InstalledAssetsCallback);
}

/// `ManifestAssetManagerDelegate::VerifyInstallation`. Returns whether the
/// component installation is valid.
pub fn verify_installation(install_dir: &Path, _manifest: &Dict) -> bool {
    // The C++ only checks that the directory exists, and says that proper
    // verification is still to be written (crbug.com/489511499).
    install_dir.exists()
}

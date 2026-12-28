// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_broker/override_manifest_asset_manager_delegate.h`
//! and `.cc`: a manifest delegate that takes all of its assets from a JSON
//! file, for integration tests and benchmarks.
//!
//! The C++ class posts its tasks on the current sequence
//! (`SequencedTaskRunner::GetCurrentDefault()`). Here the sequence is given to
//! the constructor as a `TaskQueue`.
//!
//! The C++ `LOG(ERROR)` lines are not written.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Weak;

use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::TaskQueue;
use chromium_base::value::{JsonOptions, Value};
use components_optimization_guide_s9::byte_size::gib;
use components_optimization_guide_s9::manifest_asset_manager_delegate::{
    asset_manager::AssetManager, DiskSpaceCheckPriorityReasons, FreeDiskSpaceCallback,
    InstalledAssetsCallback, ManifestAssetManagerDelegate, ManifestMonitorDelegate,
};
use components_optimization_guide_s9::manifest_provider::{ManifestProvider, ReadyCallback};
use components_update_client_s1::update_client_errors::Error;
use components_update_client_s1::version::Version;

/// `kOptimizationGuideManifestOverrideSwitch`: the command-line switch that
/// names the override file.
pub const OPTIMIZATION_GUIDE_MANIFEST_OVERRIDE_SWITCH: &str =
    "optimization-guide-manifest-override";

/// The free space that the override reports, in both directories.
const OVERRIDE_FREE_DISK_SPACE_GIB: i64 = 100;

/// `OverrideManifestAssetManagerDelegate`.
///
/// It reads a configuration with this structure, and takes its assets from
/// the directories that it names:
///
/// ```text
/// {
///   "manifest_path": "/path/to/manifest/dir",
///   "components": {
///     "public_key_hex_1": {
///       "1.0.0.0": "/path/to/version/1",
///       "2.0.0.0": "/path/to/version/2"
///     }
///   }
/// }
/// ```
pub struct OverrideManifestAssetManagerDelegate {
    /// The sequence that the C++ `GetCurrentDefault()` posts to.
    task_queue: TaskQueue,
    /// The `manifest_path`. Empty if there is none.
    manifest_path: PathBuf,
    /// The overrides by `public_key_hex:target_version`.
    component_overrides: BTreeMap<String, PathBuf>,
    /// The manager that receives the callbacks. `None` if it was not set.
    asset_manager: RefCell<Option<Weak<dyn AssetManager>>>,
    /// The reasons of `set_disk_space_check_priority`.
    disk_space_priority_reasons: DiskSpaceCheckPriorityReasons,
}

impl OverrideManifestAssetManagerDelegate {
    /// `OverrideManifestAssetManagerDelegate::OverrideManifestAssetManagerDelegate`.
    ///
    /// If the file cannot be read, or is not a JSON dictionary, the delegate
    /// has no manifest path and no overrides.
    pub fn new(override_path: &Path, task_queue: TaskQueue) -> Self {
        let mut delegate = Self {
            task_queue,
            manifest_path: PathBuf::new(),
            component_overrides: BTreeMap::new(),
            asset_manager: RefCell::new(None),
            disk_space_priority_reasons: DiskSpaceCheckPriorityReasons::default(),
        };

        let Ok(bytes) = std::fs::read(override_path) else {
            return delegate;
        };
        // The JSON reader takes UTF-8 text only.
        let Ok(content) = std::str::from_utf8(&bytes) else {
            return delegate;
        };
        let Some(Value::Dict(dict)) = Value::from_json_with(content, JsonOptions::default()) else {
            return delegate;
        };

        if let Some(Value::String(path)) = dict.get("manifest_path") {
            delegate.manifest_path = PathBuf::from(path);
        }

        let Some(Value::Dict(components)) = dict.get("components") else {
            return delegate;
        };
        for (component_key, component) in components {
            let Value::Dict(versions) = component else {
                continue;
            };
            for (version, path) in versions {
                if let Value::String(path_str) = path {
                    let key = format!("{component_key}:{version}");
                    delegate
                        .component_overrides
                        .insert(key, PathBuf::from(path_str));
                }
            }
        }
        delegate
    }

    /// The manager, if it was set and is still alive.
    fn live_manager(&self) -> Option<Weak<dyn AssetManager>> {
        self.asset_manager
            .borrow()
            .as_ref()
            .filter(|manager| manager.strong_count() > 0)
            .cloned()
    }
}

impl ManifestProvider for OverrideManifestAssetManagerDelegate {
    /// `OverrideManifestAssetManagerDelegate::ListenForManifestReady`. The
    /// callback runs now, with the manifest path if it is not empty. The
    /// returned subscription does nothing.
    fn listen_for_manifest_ready(&self, on_ready: ReadyCallback) -> Subscription {
        if self.manifest_path.as_os_str().is_empty() {
            on_ready(None);
        } else {
            on_ready(Some(self.manifest_path.clone()));
        }
        // `base::CallbackListSubscription()`: an empty one. A subscription of a
        // list that nothing else holds removes nothing when it is dropped.
        CallbackList::<()>::default().add(|_| {})
    }
}

impl ManifestMonitorDelegate for OverrideManifestAssetManagerDelegate {
    /// `OverrideManifestAssetManagerDelegate::GetFreeDiskSpace`. The callback
    /// is posted with 100 GiB.
    fn get_free_disk_space(&self, callback: FreeDiskSpaceCallback) {
        self.task_queue.post(move || {
            callback(Some(gib(OVERRIDE_FREE_DISK_SPACE_GIB)));
        });
    }

    /// `OverrideManifestAssetManagerDelegate::GetStagingFreeDiskSpace`. The
    /// callback runs now, with 100 GiB.
    fn get_staging_free_disk_space(&self, callback: FreeDiskSpaceCallback) {
        callback(Some(gib(OVERRIDE_FREE_DISK_SPACE_GIB)));
    }

    fn disk_space_priority_reasons(&self) -> &DiskSpaceCheckPriorityReasons {
        &self.disk_space_priority_reasons
    }
}

impl ManifestAssetManagerDelegate for OverrideManifestAssetManagerDelegate {
    /// `OverrideManifestAssetManagerDelegate::SetAssetManager`.
    fn set_asset_manager(&self, manager: Weak<dyn AssetManager>) {
        *self.asset_manager.borrow_mut() = Some(manager);
    }

    /// `OverrideManifestAssetManagerDelegate::RegisterOnDemandComponent`. The
    /// manager gets the override directory, if there is one, and then the
    /// installer registration. Both are posted, and skipped if the manager is
    /// gone when they run.
    fn register_on_demand_component(
        &self,
        public_key_hex: &str,
        target_version: &str,
        _component_name: &str,
    ) {
        let key = format!("{public_key_hex}:{target_version}");
        let override_dir = self.component_overrides.get(&key).cloned();
        // The C++ WeakPtr is copied even when it is null. The post then does
        // nothing.
        let manager = self.asset_manager.borrow().clone();
        let public_key_hex = public_key_hex.to_string();
        let target_version = target_version.to_string();
        self.task_queue.post(move || {
            let Some(manager) = manager else {
                return;
            };
            if let Some(override_dir) = override_dir {
                if let Some(strong) = manager.upgrade() {
                    strong.on_asset_ready(
                        &public_key_hex,
                        &Version::parse(&target_version),
                        &override_dir,
                    );
                }
            }
            if let Some(strong) = manager.upgrade() {
                strong.installer_registered(&public_key_hex, &target_version);
            }
        });
    }

    /// `OverrideManifestAssetManagerDelegate::Uninstall`.
    fn uninstall(&self, public_key_hex: &str) {
        if let Some(manager) = self.live_manager() {
            let public_key_hex = public_key_hex.to_string();
            self.task_queue.post(move || {
                if let Some(strong) = manager.upgrade() {
                    strong.on_asset_uninstalled(&public_key_hex);
                }
            });
        }
    }

    /// `OverrideManifestAssetManagerDelegate::RequestUpdate`. The update
    /// always completes with `Error::None`.
    fn request_update(&self, public_key_hex: &str, _is_background: bool) {
        if let Some(manager) = self.live_manager() {
            let public_key_hex = public_key_hex.to_string();
            self.task_queue.post(move || {
                if let Some(strong) = manager.upgrade() {
                    strong.on_update_request_complete(&public_key_hex, Error::None);
                }
            });
        }
    }

    /// `OverrideManifestAssetManagerDelegate::GetInstalledAssets`: the callback
    /// runs now, with no assets.
    fn get_installed_assets(&self, callback: InstalledAssetsCallback) {
        callback(Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_bookmarks_s2::crx_update_item::ComponentState;
    use components_update_client_s1::update_client_errors::ErrorCategory;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// `MockAssetManager`: records the calls, in order.
    #[derive(Default)]
    struct MockAssetManager {
        calls: RefCell<Vec<String>>,
    }

    impl AssetManager for MockAssetManager {
        fn on_asset_ready(&self, public_key: &str, version: &Version, install_dir: &Path) {
            self.calls.borrow_mut().push(format!(
                "OnAssetReady({public_key}, {}, {})",
                version.get_string(),
                install_dir.display()
            ));
        }

        fn on_asset_uninstalled(&self, public_key: &str) {
            self.calls
                .borrow_mut()
                .push(format!("OnAssetUninstalled({public_key})"));
        }

        fn installer_registered(&self, public_key: &str, version: &str) {
            self.calls
                .borrow_mut()
                .push(format!("InstallerRegistered({public_key}, {version})"));
        }

        fn on_update_request_complete(&self, public_key: &str, error: Error) {
            self.calls
                .borrow_mut()
                .push(format!("OnUpdateRequestComplete({public_key}, {error:?})"));
        }

        fn on_metered_connection_changed(&self) {}

        fn on_asset_update_event(
            &self,
            _public_key: &str,
            _state: ComponentState,
            _error_category: ErrorCategory,
            _error_code: i32,
        ) {
        }
    }

    /// Writes `content` to a new file in a new temporary directory, and returns
    /// its path. Each test has its own directory.
    fn write_config(test_name: &str, content: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "override-manifest-{test_name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, content).unwrap();
        path
    }

    const CONFIG: &str = r#"{
    "manifest_path": "/test/manifest/dir",
    "components": {
      "key1": {
        "1.0.0.0": "/test/path/1"
      }
    }
  }"#;

    #[test]
    fn parses_config_and_notifies() {
        let path = write_config("parses-config", CONFIG);
        let queue = TaskQueue::default();
        let delegate = OverrideManifestAssetManagerDelegate::new(&path, queue.clone());

        let manifest = Rc::new(RefCell::new(None));
        let sink = manifest.clone();
        let _subscription = delegate.listen_for_manifest_ready(Box::new(move |dir| {
            *sink.borrow_mut() = Some(dir);
        }));
        assert_eq!(
            *manifest.borrow(),
            Some(Some(PathBuf::from("/test/manifest/dir")))
        );

        // The free disk space resolves asynchronously.
        let space = Rc::new(RefCell::new(None));
        let sink = space.clone();
        delegate.get_free_disk_space(Box::new(move |bytes| {
            *sink.borrow_mut() = Some(bytes);
        }));
        assert_eq!(*space.borrow(), None);
        queue.run_until_idle();
        assert_eq!(*space.borrow(), Some(Some(gib(100))));
    }

    #[test]
    fn register_on_demand_component_orders_ready_before_registered() {
        let path = write_config("register-order", CONFIG);
        let queue = TaskQueue::default();
        let delegate = OverrideManifestAssetManagerDelegate::new(&path, queue.clone());
        let manager = Rc::new(MockAssetManager::default());
        let weak: Weak<dyn AssetManager> = Rc::downgrade(&manager) as Weak<dyn AssetManager>;
        delegate.set_asset_manager(weak);

        // An override is present: `OnAssetReady` and `InstallerRegistered` run
        // in the same task, in that order.
        delegate.register_on_demand_component("key1", "1.0.0.0", "component1");
        queue.run_until_idle();
        assert_eq!(
            *manager.calls.borrow(),
            vec![
                "OnAssetReady(key1, 1.0.0.0, /test/path/1)".to_string(),
                "InstallerRegistered(key1, 1.0.0.0)".to_string(),
            ]
        );

        // An override is absent: only `InstallerRegistered` runs.
        manager.calls.borrow_mut().clear();
        delegate.register_on_demand_component("key2", "2.0.0.0", "component2");
        queue.run_until_idle();
        assert_eq!(
            *manager.calls.borrow(),
            vec!["InstallerRegistered(key2, 2.0.0.0)".to_string()]
        );
    }

    #[test]
    fn notifies_none_when_manifest_path_missing() {
        let path = write_config("no-manifest-path", "{}");
        let delegate = OverrideManifestAssetManagerDelegate::new(&path, TaskQueue::default());

        let manifest = Rc::new(RefCell::new(None));
        let sink = manifest.clone();
        let _subscription = delegate.listen_for_manifest_ready(Box::new(move |dir| {
            *sink.borrow_mut() = Some(dir);
        }));
        assert_eq!(*manifest.borrow(), Some(None));
    }
}

// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/on_device_controls/blocked_app_store.{h,cc}`.

use ash_constants_s2::ash_pref_names::ON_DEVICE_APP_CONTROLS_BLOCKED_APPS;
use chrome_browser_s31::blocked_app_types::{BlockedAppDetails, BlockedAppMap};
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, List, Value};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};

/// The keys of each blocked app dictionary.
const APP_ID_KEY: &str = "app_id";
const BLOCK_TIMESTAMP_KEY: &str = "block_timestamp";
const UNINSTALL_TIMESTAMP_KEY: &str = "uninstall_timestamp";

/// The list preference that `BlockedAppStore` reads and writes. The C++ uses
/// the `PrefService`, which implements this trait.
pub trait BlockedAppPrefs {
    /// `PrefService::GetList(path)`.
    fn get_list(&self, path: &str) -> List;
    /// Replaces the list at `path`, as `ScopedListPrefUpdate` does on write.
    fn set_list(&self, path: &str, list: List);
    /// `PrefService::CommitPendingWrite()`, with `task_queue` for the reply.
    fn commit_pending_write(&self, task_queue: &TaskQueue);
}

impl BlockedAppPrefs for PrefService {
    fn get_list(&self, path: &str) -> List {
        PrefService::get_list(self, path)
    }

    fn set_list(&self, path: &str, list: List) {
        PrefService::set_list(self, path, list);
    }

    fn commit_pending_write(&self, task_queue: &TaskQueue) {
        PrefService::commit_pending_write(self, None, None, task_queue);
    }
}

/// `BlockedAppStore::RegisterProfilePrefs`: registers the list of blocked apps.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_list_pref(ON_DEVICE_APP_CONTROLS_BLOCKED_APPS, NO_REGISTRATION_FLAGS);
}

/// `BlockedAppStore`: reads and writes the blocked apps in the pref.
pub struct BlockedAppStore<'a> {
    /// `pref_service_`: the pref service, which must outlive this object.
    pref_service: &'a dyn BlockedAppPrefs,
    /// The queue of the sequence that the writes are made on.
    task_queue: TaskQueue,
}

impl<'a> BlockedAppStore<'a> {
    /// `BlockedAppStore(pref_service)`. `task_queue` is the queue that the
    /// pref store posts its reply to.
    #[must_use]
    pub fn new(pref_service: &'a dyn BlockedAppPrefs, task_queue: TaskQueue) -> Self {
        Self {
            pref_service,
            task_queue,
        }
    }

    /// `GetFromPref`: the blocked apps stored in the pref. Entries that are not
    /// valid are skipped.
    #[must_use]
    pub fn get_from_pref(&self) -> BlockedAppMap {
        let list = self
            .pref_service
            .get_list(ON_DEVICE_APP_CONTROLS_BLOCKED_APPS);
        let mut apps_from_pref = BlockedAppMap::new();
        for item in &list {
            let Value::Dict(dict) = item else {
                continue;
            };
            let Some(app_id) = find_str(dict, APP_ID_KEY) else {
                continue;
            };
            let Some(block_timestamp) = dict.get(BLOCK_TIMESTAMP_KEY).and_then(value_to_time)
            else {
                continue;
            };
            let uninstall_timestamp = dict.get(UNINSTALL_TIMESTAMP_KEY).and_then(value_to_time);
            let details = match uninstall_timestamp {
                Some(uninstall) => {
                    BlockedAppDetails::with_uninstall_timestamp(block_timestamp, uninstall)
                }
                None => BlockedAppDetails::new(block_timestamp),
            };
            apps_from_pref.insert(app_id.to_string(), details);
        }
        apps_from_pref
    }

    /// `SaveToPref`: replaces the list in the pref with `apps`.
    pub fn save_to_pref(&self, apps: &BlockedAppMap) {
        let mut list: List = Vec::new();
        for (app_id, app_details) in apps {
            let mut dict = Dict::new();
            dict.insert(APP_ID_KEY.to_string(), Value::String(app_id.clone()));
            dict.insert(
                BLOCK_TIMESTAMP_KEY.to_string(),
                time_to_value(app_details.block_timestamp()),
            );
            if !app_details.is_installed() {
                // An app that is not installed has an uninstall timestamp.
                let uninstall = app_details.uninstall_timestamp().unwrap_or_default();
                dict.insert(
                    UNINSTALL_TIMESTAMP_KEY.to_string(),
                    time_to_value(uninstall),
                );
            }
            list.push(Value::Dict(dict));
        }
        self.pref_service
            .set_list(ON_DEVICE_APP_CONTROLS_BLOCKED_APPS, list);
        self.pref_service.commit_pending_write(&self.task_queue);
    }
}

/// `base::DictValue::FindStr`: the string at `key`, if it is a string.
fn find_str<'d>(dict: &'d Dict, key: &str) -> Option<&'d str> {
    match dict.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{Time, TimeDelta};
    use std::cell::RefCell;

    /// A list preference kept in memory.
    #[derive(Default)]
    struct FakePrefs {
        list: RefCell<List>,
        commits: RefCell<usize>,
    }

    impl BlockedAppPrefs for FakePrefs {
        fn get_list(&self, _path: &str) -> List {
            self.list.borrow().clone()
        }

        fn set_list(&self, _path: &str, list: List) {
            *self.list.borrow_mut() = list;
        }

        fn commit_pending_write(&self, _task_queue: &TaskQueue) {
            *self.commits.borrow_mut() += 1;
        }
    }

    fn now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_micros(1_700_000_000_000_000)
    }

    #[test]
    fn register_profile_prefs_registers_the_list() {
        let registry = PrefRegistrySimple::new();
        register_profile_prefs(&registry);
    }

    #[test]
    fn test_get_from_empty_pref() {
        let prefs = FakePrefs::default();
        let store = BlockedAppStore::new(&prefs, TaskQueue::default());
        assert_eq!(store.get_from_pref().len(), 0);
    }

    #[test]
    fn test_blocked_app() {
        let prefs = FakePrefs::default();
        let store = BlockedAppStore::new(&prefs, TaskQueue::default());
        let mut apps_in = BlockedAppMap::new();
        let app_id = "abc";
        let timestamp = now();
        apps_in.insert(app_id.to_string(), BlockedAppDetails::new(timestamp));
        store.save_to_pref(&apps_in);
        assert_eq!(*prefs.commits.borrow(), 1);

        let apps_out = store.get_from_pref();
        assert_eq!(apps_out.len(), 1);
        let details = apps_out.get(app_id).expect("the app is stored");
        assert_eq!(details.block_timestamp(), timestamp);
        assert_eq!(details.uninstall_timestamp(), None);
    }

    #[test]
    fn test_uninstalled_app() {
        let prefs = FakePrefs::default();
        let store = BlockedAppStore::new(&prefs, TaskQueue::default());
        let mut apps_in = BlockedAppMap::new();
        let app_id = "abc";
        let block_timestamp = now();
        let uninstall_timestamp = block_timestamp + TimeDelta::from_micros(5 * 60_000_000);
        apps_in.insert(
            app_id.to_string(),
            BlockedAppDetails::with_uninstall_timestamp(block_timestamp, uninstall_timestamp),
        );
        store.save_to_pref(&apps_in);

        let apps_out = store.get_from_pref();
        assert_eq!(apps_out.len(), 1);
        let details = apps_out.get(app_id).expect("the app is stored");
        assert_eq!(details.block_timestamp(), block_timestamp);
        assert_eq!(details.uninstall_timestamp(), Some(uninstall_timestamp));
    }

    #[test]
    fn test_multiple_apps() {
        let prefs = FakePrefs::default();
        let store = BlockedAppStore::new(&prefs, TaskQueue::default());
        let initial_time = now();
        let uninstall_delta = TimeDelta::from_micros(5 * 3600 * 1_000_000);
        let block_delta = TimeDelta::from_micros(13 * 60 * 1_000_000);
        let apps_count = 10;
        let mut apps_in = BlockedAppMap::new();
        let mut timestamp = initial_time;
        for i in 0..apps_count {
            let app_id = format!("abc{i}");
            apps_in.insert(
                app_id,
                BlockedAppDetails::with_uninstall_timestamp(timestamp, timestamp + uninstall_delta),
            );
            timestamp = timestamp + block_delta;
        }
        store.save_to_pref(&apps_in);

        let apps_out = store.get_from_pref();
        assert_eq!(apps_out.len(), apps_count);
        let mut timestamp = initial_time;
        for i in 0..apps_count {
            let details = apps_out.get(&format!("abc{i}")).expect("the app is stored");
            assert_eq!(details.block_timestamp(), timestamp);
            assert_eq!(
                details.uninstall_timestamp(),
                Some(timestamp + uninstall_delta)
            );
            timestamp = timestamp + block_delta;
        }
    }

    #[test]
    fn invalid_entries_are_skipped() {
        let prefs = FakePrefs::default();
        let mut valid = Dict::new();
        valid.insert(APP_ID_KEY.to_string(), Value::String("ok".to_string()));
        valid.insert(BLOCK_TIMESTAMP_KEY.to_string(), time_to_value(now()));
        let mut no_id = Dict::new();
        no_id.insert(BLOCK_TIMESTAMP_KEY.to_string(), time_to_value(now()));
        let mut no_block = Dict::new();
        no_block.insert(
            APP_ID_KEY.to_string(),
            Value::String("no_block".to_string()),
        );
        prefs.set_list(
            ON_DEVICE_APP_CONTROLS_BLOCKED_APPS,
            vec![
                Value::String("not a dict".to_string()),
                Value::Dict(no_id),
                Value::Dict(no_block),
                Value::Dict(valid),
            ],
        );
        let store = BlockedAppStore::new(&prefs, TaskQueue::default());
        let apps = store.get_from_pref();
        assert_eq!(apps.keys().collect::<Vec<_>>(), vec!["ok"]);
    }
}

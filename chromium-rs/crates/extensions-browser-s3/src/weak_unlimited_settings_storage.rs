// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/storage/weak_unlimited_settings_storage.{h,cc}`.

use chromium_base::value::{Dict, Value};
use components_reporting_s1::value_store::{
    write_options, ReadResult, ValueStore, WriteOptions, WriteResult,
};

/// A `ValueStore` decorator that makes calls through `set` ignore the quota.
/// "Weak" because the delegate is not owned: it is borrowed while this value
/// is attached to a storage area.
pub struct WeakUnlimitedSettingsStorage<'a> {
    // The delegate storage area, not owned.
    delegate: &'a mut dyn ValueStore,
}

impl<'a> WeakUnlimitedSettingsStorage<'a> {
    /// The delegate is not owned.
    pub fn new(delegate: &'a mut dyn ValueStore) -> Self {
        Self { delegate }
    }
}

impl ValueStore for WeakUnlimitedSettingsStorage<'_> {
    fn get_bytes_in_use_key(&mut self, key: &str) -> usize {
        self.delegate.get_bytes_in_use_key(key)
    }

    fn get_bytes_in_use_keys(&mut self, keys: &[String]) -> usize {
        self.delegate.get_bytes_in_use_keys(keys)
    }

    fn get_bytes_in_use_all(&mut self) -> usize {
        self.delegate.get_bytes_in_use_all()
    }

    fn get_keys(&mut self) -> ReadResult {
        self.delegate.get_keys()
    }

    fn get(&mut self, key: &str) -> ReadResult {
        self.delegate.get(key)
    }

    fn get_multiple(&mut self, keys: &[String]) -> ReadResult {
        self.delegate.get_multiple(keys)
    }

    fn get_all(&mut self) -> ReadResult {
        self.delegate.get_all()
    }

    // The options of the caller are replaced by IGNORE_QUOTA, as in the C++.
    fn set(&mut self, _options: WriteOptions, key: &str, value: &Value) -> WriteResult {
        self.delegate.set(write_options::IGNORE_QUOTA, key, value)
    }

    fn set_multiple(&mut self, _options: WriteOptions, values: &Dict) -> WriteResult {
        self.delegate
            .set_multiple(write_options::IGNORE_QUOTA, values)
    }

    fn remove(&mut self, key: &str) -> WriteResult {
        self.delegate.remove(key)
    }

    fn remove_multiple(&mut self, keys: &[String]) -> WriteResult {
        self.delegate.remove_multiple(keys)
    }

    fn clear(&mut self) -> WriteResult {
        self.delegate.clear()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_reporting_s1::value_store::{Status, StatusCode};

    // Records the options of the last `set` and `set_multiple` calls.
    #[derive(Default)]
    struct RecordingStore {
        set_options: Vec<WriteOptions>,
        removed: Vec<String>,
    }

    impl RecordingStore {
        fn ok_read() -> ReadResult {
            ReadResult::from_status(Status::new(StatusCode::Ok, ""))
        }
        fn ok_write() -> WriteResult {
            WriteResult::from_status(Status::new(StatusCode::Ok, ""))
        }
    }

    impl ValueStore for RecordingStore {
        fn get_bytes_in_use_key(&mut self, _key: &str) -> usize {
            1
        }
        fn get_bytes_in_use_keys(&mut self, keys: &[String]) -> usize {
            keys.len()
        }
        fn get_bytes_in_use_all(&mut self) -> usize {
            2
        }
        fn get_keys(&mut self) -> ReadResult {
            Self::ok_read()
        }
        fn get(&mut self, _key: &str) -> ReadResult {
            Self::ok_read()
        }
        fn get_multiple(&mut self, _keys: &[String]) -> ReadResult {
            Self::ok_read()
        }
        fn get_all(&mut self) -> ReadResult {
            Self::ok_read()
        }
        fn set(&mut self, options: WriteOptions, _key: &str, _value: &Value) -> WriteResult {
            self.set_options.push(options);
            Self::ok_write()
        }
        fn set_multiple(&mut self, options: WriteOptions, _values: &Dict) -> WriteResult {
            self.set_options.push(options);
            Self::ok_write()
        }
        fn remove(&mut self, key: &str) -> WriteResult {
            self.removed.push(key.to_string());
            Self::ok_write()
        }
        fn remove_multiple(&mut self, keys: &[String]) -> WriteResult {
            self.removed.extend(keys.iter().cloned());
            Self::ok_write()
        }
        fn clear(&mut self) -> WriteResult {
            Self::ok_write()
        }
    }

    #[test]
    fn set_ignores_quota_whatever_options_the_caller_passes() {
        let mut delegate = RecordingStore::default();
        {
            let mut weak = WeakUnlimitedSettingsStorage::new(&mut delegate);
            let _ = weak.set(0, "key", &Value::Int(1));
            let _ = weak.set(write_options::NO_GENERATE_CHANGES, "key", &Value::Int(2));
            let _ = weak.set_multiple(0, &Dict::new());
        }
        assert_eq!(
            vec![
                write_options::IGNORE_QUOTA,
                write_options::IGNORE_QUOTA,
                write_options::IGNORE_QUOTA,
            ],
            delegate.set_options
        );
    }

    #[test]
    fn reads_and_removals_go_to_the_delegate() {
        let mut delegate = RecordingStore::default();
        let mut weak = WeakUnlimitedSettingsStorage::new(&mut delegate);
        assert_eq!(1, weak.get_bytes_in_use_key("a"));
        assert_eq!(
            2,
            weak.get_bytes_in_use_keys(&["a".to_string(), "b".to_string()])
        );
        assert_eq!(2, weak.get_bytes_in_use_all());
        assert!(weak.remove("a").status().ok());
        assert!(weak.remove_multiple(&["b".to_string()]).status().ok());
        assert_eq!(vec!["a".to_string(), "b".to_string()], delegate.removed);
    }
}

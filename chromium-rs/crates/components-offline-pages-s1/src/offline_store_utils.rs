// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_store_utils.h` and `.cc`.
//!
//! The C++ draws the id from the process random generator. Here the caller
//! gives the generator, as a [`Random`] value.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::Random;

/// `store_utils::ToDatabaseTime`: microseconds since the Windows epoch.
pub fn to_database_time(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `store_utils::FromDatabaseTime`.
pub fn from_database_time(serialized_time: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(serialized_time))
}

/// `store_utils::ToDatabaseFilePath`. The bytes of the path are kept as they
/// are, also when they are not UTF-8.
pub fn to_database_file_path(file_path: &Path) -> Vec<u8> {
    file_path.as_os_str().as_bytes().to_vec()
}

/// `store_utils::FromDatabaseFilePath`.
pub fn from_database_file_path(file_path_bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(file_path_bytes))
}

/// `store_utils::GenerateOfflineId`: a positive id, at most `i64::MAX`.
pub fn generate_offline_id(random: &dyn Random) -> i64 {
    // base::RandGenerator(max): every value below `max` is equally likely.
    // Values past the last full range are drawn again.
    let max = u64::try_from(i64::MAX).unwrap_or(u64::MAX);
    let limit = u64::MAX - u64::MAX % max;
    let value = loop {
        let number = random.next_u64();
        if number < limit {
            break number % max;
        }
    };
    // `value` is below `i64::MAX`, so adding one cannot overflow.
    i64::try_from(value).unwrap_or(0) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives fixed numbers, in order, then repeats the last one.
    struct Fixed(std::cell::RefCell<Vec<u64>>);

    impl Random for Fixed {
        fn next_u64(&self) -> u64 {
            let mut values = self.0.borrow_mut();
            match values.len() {
                0 => u64::MAX,
                1 => values.first().copied().unwrap_or(0),
                _ => values.remove(0),
            }
        }
    }

    #[test]
    fn database_time_round_trips() {
        assert_eq!(to_database_time(from_database_time(42)), 42);
        assert_eq!(to_database_time(from_database_time(-7)), -7);
    }

    #[test]
    fn database_file_path_keeps_bytes() {
        let bytes = b"/tmp/\xff/a b.mhtml";
        let path = from_database_file_path(bytes);
        assert_eq!(to_database_file_path(&path), bytes.to_vec());
    }

    #[test]
    fn offline_id_is_positive_and_uses_the_generator() {
        assert_eq!(
            generate_offline_id(&Fixed(std::cell::RefCell::new(vec![0]))),
            1
        );
        assert_eq!(
            generate_offline_id(&Fixed(std::cell::RefCell::new(vec![41]))),
            42
        );
        // A value past the last full range is drawn again.
        let random = Fixed(std::cell::RefCell::new(vec![u64::MAX, 5]));
        assert_eq!(generate_offline_id(&random), 6);
    }
}

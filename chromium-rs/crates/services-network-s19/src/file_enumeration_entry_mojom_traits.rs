// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/file_enumeration_entry_mojom_traits.{h,cc}`:
//! the `StructTraits` of `disk_cache::BackendFileOperations::FileEnumerationEntry`.
//!
//! The C++ path is a `base::FilePath`. The mojom path is a string, and the Rust
//! entry keeps a `PathBuf`. The mojom path is always valid UTF-8, so [`read`]
//! cannot fail and returns the entry. [`to_mojom`] returns `None` for a path
//! that is not UTF-8, since the mojom string cannot hold it.

use std::path::{Path, PathBuf};

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::http_cache_backend_file_operations::FileEnumerationEntry as WireEntry;
use net_http_s4::disk_cache::FileEnumerationEntry;

/// `StructTraits<..., FileEnumerationEntry>::path`.
pub fn path(entry: &FileEnumerationEntry) -> &Path {
    &entry.path
}

/// `StructTraits<..., FileEnumerationEntry>::size`.
pub fn size(entry: &FileEnumerationEntry) -> i64 {
    entry.size
}

/// `StructTraits<..., FileEnumerationEntry>::last_accessed`.
pub fn last_accessed(entry: &FileEnumerationEntry) -> Time {
    entry.last_accessed
}

/// `StructTraits<..., FileEnumerationEntry>::last_modified`.
pub fn last_modified(entry: &FileEnumerationEntry) -> Time {
    entry.last_modified
}

/// `StructTraits<..., FileEnumerationEntry>::Read`.
pub fn read(view: &WireEntry) -> FileEnumerationEntry {
    FileEnumerationEntry::new(
        PathBuf::from(&view.path.path),
        view.size,
        view.last_accessed,
        view.last_modified,
    )
}

/// The mojom struct of an entry, built from the getters above. `None` if the
/// path is not valid UTF-8.
pub fn to_mojom(entry: &FileEnumerationEntry) -> Option<WireEntry> {
    let path = path(entry).to_str()?.to_string();
    Some(WireEntry {
        path: chromium_mojom::mojo::public::mojom::base::file_path::FilePath { path },
        size: size(entry),
        last_accessed: last_accessed(entry),
        last_modified: last_modified(entry),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_all_fields() {
        let epoch = Time::from_time_t(0);
        let entry = FileEnumerationEntry::new(
            PathBuf::from("test_data/root"),
            19,
            epoch + chromium_base::time::TimeDelta::from_secs(99),
            epoch + chromium_base::time::TimeDelta::from_secs(33),
        );

        let wire = to_mojom(&entry).expect("UTF-8 path");
        let back = read(&wire);

        assert_eq!(back.path, entry.path);
        assert_eq!(back.size, entry.size);
        assert_eq!(back.last_accessed, entry.last_accessed);
        assert_eq!(back.last_modified, entry.last_modified);
    }

    #[test]
    fn non_utf8_path_is_not_sent() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = PathBuf::from(OsStr::from_bytes(b"bad\xff"));
        let entry = FileEnumerationEntry::new(path, 0, Time::from_time_t(0), Time::from_time_t(0));
        assert!(to_mojom(&entry).is_none());
    }
}

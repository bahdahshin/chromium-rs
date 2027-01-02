// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/storage_monitor/mtab_watcher_linux.h` and `.cc`.
//!
//! The C++ reads the mount table with `setmntent` and `getmntent_r`, and
//! watches the file with `base::FilePathWatcher`. Those are system calls, so
//! they are the traits [`MountTableReader`] and [`FilePathWatcher`]. The rest
//! of the logic is here.
//!
//! The C++ class is used on one sequence, and its callbacks use a `WeakPtr`.
//! Here the watcher holds a `Weak` to the state, so a notification after the
//! watcher is dropped does nothing.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// `MtabWatcherLinux::MountPointDeviceMap`: mount point to mount device.
pub type MountPointDeviceMap = BTreeMap<PathBuf, PathBuf>;

/// `MtabWatcherLinux::UpdateMtabCallback`.
pub type UpdateMtabCallback = Rc<dyn Fn(&MountPointDeviceMap)>;

/// The file systems that are real, as `kKnownFileSystems`.
const KNOWN_FILE_SYSTEMS: [&[u8]; 11] = [
    b"btrfs", b"ext2", b"ext3", b"ext4", b"fat", b"hfsplus", b"iso9660", b"msdos", b"ntfs", b"udf",
    b"vfat",
];

/// One entry of the mount table, as `struct mntent` has it. The fields are
/// bytes, as the C strings are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountEntry {
    /// `mnt_fsname`: the device.
    pub mnt_fsname: Vec<u8>,
    /// `mnt_dir`: the mount point.
    pub mnt_dir: Vec<u8>,
    /// `mnt_type`: the file system type.
    pub mnt_type: Vec<u8>,
}

/// The callback that a [`FilePathWatcher`] calls with the path and the error flag.
pub type PathChangeCallback = Box<dyn Fn(&Path, bool)>;

/// Reads the mount table file, the `setmntent` and `getmntent_r` calls.
pub trait MountTableReader {
    /// Returns the entries of the file at `path`, in order. `None` when the
    /// file cannot be opened. The implementation stops at the first entry that
    /// it cannot read, as the C++ loop does.
    fn read_mount_table(&self, path: &Path) -> Option<Vec<MountEntry>>;
}

/// `base::FilePathWatcher`, with the `kNonRecursive` type.
pub trait FilePathWatcher {
    /// Watches `path`, and calls `callback` with the path and whether there
    /// was an error on each change. Returns false if the watch could not be
    /// added.
    fn watch(&mut self, path: &Path, callback: PathChangeCallback) -> bool;
}

/// The state that the callbacks of the watcher use.
struct Inner {
    mtab_path: PathBuf,
    callback: UpdateMtabCallback,
    reader: Rc<dyn MountTableReader>,
}

impl Inner {
    /// `ReadMtab()`: reads the real file systems and reports them.
    fn read_mtab(&self) {
        let Some(entries) = self.reader.read_mount_table(&self.mtab_path) else {
            return;
        };
        let mut device_map = MountPointDeviceMap::new();
        for entry in entries {
            // We only care about real file systems.
            if KNOWN_FILE_SYSTEMS.contains(&entry.mnt_type.as_slice()) {
                // A device mounted over an other is hidden: the later entry wins.
                device_map.insert(
                    PathBuf::from(OsStr::from_bytes(&entry.mnt_dir)),
                    PathBuf::from(OsStr::from_bytes(&entry.mnt_fsname)),
                );
            }
        }
        (self.callback)(&device_map);
    }

    /// `OnFilePathChanged(path, error)`.
    ///
    /// # Panics
    ///
    /// Panics if `path` is not the mount table file. The C++ `NOTREACHED()`s on
    /// this, which only a buggy watcher can cause.
    fn on_file_path_changed(&self, path: &Path, error: bool) {
        assert!(
            path == self.mtab_path,
            "the watcher reported {path:?}, not the mount table"
        );
        if error {
            return;
        }
        self.read_mtab();
    }
}

/// `MtabWatcherLinux`: reports the mounted real file systems whenever the
/// mount table changes.
pub struct MtabWatcherLinux {
    /// Kept alive here. The watcher holds only a `Weak` to it.
    _inner: Rc<Inner>,
    /// Kept alive, so that the watch lasts as long as this object.
    _file_watcher: Box<dyn FilePathWatcher>,
}

impl MtabWatcherLinux {
    /// Watches `mtab_path`. If the watch can be added, the table is read once
    /// now. `callback` is called with the map of each reading.
    pub fn new(
        mtab_path: &Path,
        callback: UpdateMtabCallback,
        reader: Rc<dyn MountTableReader>,
        mut file_watcher: Box<dyn FilePathWatcher>,
    ) -> Self {
        let inner = Rc::new(Inner {
            mtab_path: mtab_path.to_path_buf(),
            callback,
            reader,
        });
        let weak: Weak<Inner> = Rc::downgrade(&inner);
        let watched = file_watcher.watch(
            mtab_path,
            Box::new(move |path, error| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_file_path_changed(path, error);
                }
            }),
        );
        if watched {
            inner.read_mtab();
        }
        Self {
            _inner: inner,
            _file_watcher: file_watcher,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct FakeReader {
        entries: Option<Vec<MountEntry>>,
        reads: Rc<Cell<u32>>,
    }

    impl MountTableReader for FakeReader {
        fn read_mount_table(&self, _path: &Path) -> Option<Vec<MountEntry>> {
            self.reads.set(self.reads.get() + 1);
            self.entries.clone()
        }
    }

    type Slot = Rc<RefCell<Option<PathChangeCallback>>>;

    struct FakeWatcher {
        succeeds: bool,
        slot: Slot,
    }

    impl FilePathWatcher for FakeWatcher {
        fn watch(&mut self, _path: &Path, callback: PathChangeCallback) -> bool {
            *self.slot.borrow_mut() = Some(callback);
            self.succeeds
        }
    }

    fn entry(fsname: &str, dir: &str, fs_type: &str) -> MountEntry {
        MountEntry {
            mnt_fsname: fsname.as_bytes().to_vec(),
            mnt_dir: dir.as_bytes().to_vec(),
            mnt_type: fs_type.as_bytes().to_vec(),
        }
    }

    struct Setup {
        watcher: MtabWatcherLinux,
        reads: Rc<Cell<u32>>,
        slot: Slot,
        reports: Rc<RefCell<Vec<MountPointDeviceMap>>>,
    }

    fn setup(entries: Option<Vec<MountEntry>>, succeeds: bool) -> Setup {
        let reads = Rc::new(Cell::new(0));
        let slot: Slot = Rc::new(RefCell::new(None));
        let reports = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&reports);
        let callback: UpdateMtabCallback = Rc::new(move |map: &MountPointDeviceMap| {
            sink.borrow_mut().push(map.clone());
        });
        let watcher = MtabWatcherLinux::new(
            Path::new("/proc/mounts"),
            callback,
            Rc::new(FakeReader {
                entries,
                reads: Rc::clone(&reads),
            }),
            Box::new(FakeWatcher {
                succeeds,
                slot: Rc::clone(&slot),
            }),
        );
        Setup {
            watcher,
            reads,
            slot,
            reports,
        }
    }

    fn notify(slot: &Slot, path: &str, error: bool) {
        if let Some(callback) = slot.borrow().as_ref() {
            callback(Path::new(path), error);
        }
    }

    #[test]
    fn reads_real_file_systems_and_the_last_mount_wins() {
        let entries = vec![
            entry("/dev/sda1", "/", "ext4"),
            entry("proc", "/proc", "proc"),
            entry("/dev/sdb1", "/media/usb", "vfat"),
            entry("/dev/sdc1", "/media/usb", "ntfs"),
        ];
        let setup = setup(Some(entries), true);
        assert_eq!(setup.reads.get(), 1);
        assert_eq!(setup.watcher._inner.mtab_path, Path::new("/proc/mounts"));
        let reports = setup.reports.borrow();
        assert_eq!(reports.len(), 1);
        let map = &reports[0];
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(Path::new("/")), Some(&PathBuf::from("/dev/sda1")));
        assert_eq!(
            map.get(Path::new("/media/usb")),
            Some(&PathBuf::from("/dev/sdc1"))
        );
        drop(reports);
    }

    #[test]
    fn a_failed_watch_reads_nothing() {
        let setup = setup(Some(vec![entry("/dev/sda1", "/", "ext4")]), false);
        assert_eq!(setup.reads.get(), 0);
        assert!(setup.reports.borrow().is_empty());
    }

    #[test]
    fn an_unopenable_file_reports_nothing() {
        let setup = setup(None, true);
        assert_eq!(setup.reads.get(), 1);
        assert!(setup.reports.borrow().is_empty());
    }

    #[test]
    fn changes_are_read_again_unless_they_are_errors() {
        let setup = setup(Some(vec![entry("/dev/sda1", "/", "ext4")]), true);
        notify(&setup.slot, "/proc/mounts", true);
        assert_eq!(setup.reads.get(), 1);
        notify(&setup.slot, "/proc/mounts", false);
        assert_eq!(setup.reads.get(), 2);
        assert_eq!(setup.reports.borrow().len(), 2);
    }

    #[test]
    #[should_panic]
    fn a_change_of_another_path_is_a_bug() {
        let setup = setup(Some(Vec::new()), true);
        notify(&setup.slot, "/etc/passwd", false);
    }

    #[test]
    fn notifications_after_the_watcher_is_dropped_do_nothing() {
        let setup = setup(Some(vec![entry("/dev/sda1", "/", "ext4")]), true);
        let slot = Rc::clone(&setup.slot);
        let reads = Rc::clone(&setup.reads);
        drop(setup);
        notify(&slot, "/proc/mounts", false);
        assert_eq!(reads.get(), 1);
    }
}

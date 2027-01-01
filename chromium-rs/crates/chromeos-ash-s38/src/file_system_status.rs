// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/session/file_system_status.h` and `.cc`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const ADBD_JSON: &str = "/etc/arc/adbd.json";
const BUILTIN_PATH: &str = "/opt/google/vms/android";
const ROOT_FS: &str = "system.raw.img";
const VENDOR_IMAGE: &str = "vendor.raw.img";

/// Path to block apex payload. This is a composite disk containing Android
/// apexes which will be mounted as block devices. This is a relative path
/// starting from `BUILTIN_PATH`.
const BLOCK_APEX_PATH: &str = "apex/payload.img";

/// Offset of the ext superblock magic: the superblock starts at byte 0x400,
/// and the magic is at offset 0x38 in it. See
/// <https://ext4.wiki.kernel.org/index.php/Ext4_Disk_Layout>.
const EXT_SUPERBLOCK_MAGIC_OFFSET: u64 = 0x400 + 0x38;

/// `EXT4_SUPER_MAGIC`. It is stored in little-endian order.
const EXT4_SUPER_MAGIC: u16 = 0xEF53;

/// Holds the status of the host file system. This is for the internal use of
/// the ARCVM client adapter, and is visible for testing only.
#[derive(Debug)]
pub struct FileSystemStatus {
    is_host_rootfs_writable: bool,
    vendor_image_path: PathBuf,
    block_apex_path: PathBuf,
    is_system_image_ext_format: bool,
    has_adbd_json: bool,
}

/// `FileSystemStatus::GetFileSystemStatusBlocking`.
pub fn get_file_system_status_blocking() -> FileSystemStatus {
    FileSystemStatus::new()
}

impl FileSystemStatus {
    fn new() -> Self {
        let builtin = Path::new(BUILTIN_PATH);
        let apex_path = builtin.join(BLOCK_APEX_PATH);
        Self {
            is_host_rootfs_writable: is_host_rootfs_writable(),
            vendor_image_path: builtin.join(VENDOR_IMAGE),
            is_system_image_ext_format: is_system_image_ext_format(&builtin.join(ROOT_FS)),
            has_adbd_json: Path::new(ADBD_JSON).exists(),
            block_apex_path: if apex_path.exists() {
                apex_path
            } else {
                PathBuf::new()
            },
        }
    }

    pub fn is_host_rootfs_writable(&self) -> bool {
        self.is_host_rootfs_writable
    }

    pub fn is_system_image_ext_format(&self) -> bool {
        self.is_system_image_ext_format
    }

    pub fn has_adbd_json(&self) -> bool {
        self.has_adbd_json
    }

    pub fn vendor_image_path(&self) -> &Path {
        &self.vendor_image_path
    }

    pub fn block_apex_path(&self) -> &Path {
        &self.block_apex_path
    }

    // Setters for testing.

    pub fn set_host_rootfs_writable_for_testing(&mut self, is_host_rootfs_writable: bool) {
        self.is_host_rootfs_writable = is_host_rootfs_writable;
    }

    pub fn set_system_image_ext_format_for_testing(&mut self, is_system_image_ext_format: bool) {
        self.is_system_image_ext_format = is_system_image_ext_format;
    }

    pub fn set_vendor_image_path_for_testing(&mut self, vendor_image_path: &Path) {
        self.vendor_image_path = vendor_image_path.to_path_buf();
    }

    pub fn set_block_apex_path_for_testing(&mut self, block_apex_path: &Path) {
        self.block_apex_path = block_apex_path.to_path_buf();
    }

    pub fn is_system_image_ext_format_for_testing(path: &Path) -> bool {
        is_system_image_ext_format(path)
    }
}

/// Whether the root file system of the host is mounted read-write.
///
/// The C++ asks `statvfs("/")` for `ST_RDONLY`. Without a system call binding,
/// this reads the mount options of `/` from the process mount table, where the
/// option `ro` is the same flag. If the table cannot be read, or has no entry
/// for `/`, the result is `false`, as if the check had failed.
fn is_host_rootfs_writable() -> bool {
    let Ok(mounts) = std::fs::read("/proc/self/mounts") else {
        return false;
    };
    for line in mounts.split(|&byte| byte == b'\n') {
        // Fields: device, mount point, file system type, options, ...
        let mut fields = line.split(|&byte| byte == b' ');
        let (Some(_device), Some(mount_point), Some(_fs_type), Some(options)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if mount_point != b"/" {
            continue;
        }
        let read_only = options
            .split(|&byte| byte == b',')
            .any(|option| option == b"ro");
        return !read_only;
    }
    false
}

/// Whether the file at `path` is an ext file system image, judged by its
/// superblock magic. A file that cannot be opened or that is too short is not.
fn is_system_image_ext_format(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    if file
        .seek(SeekFrom::Start(EXT_SUPERBLOCK_MAGIC_OFFSET))
        .is_err()
    {
        return false;
    }
    let mut buf = [0u8; 2];
    if file.read_exact(&mut buf).is_err() {
        return false;
    }
    u16::from_le_bytes(buf) == EXT4_SUPER_MAGIC
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

    /// A file in the temporary directory, removed when dropped.
    struct TempFile(PathBuf);

    impl TempFile {
        fn with_contents(contents: &[u8]) -> Self {
            let number = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "file_system_status_test_{}_{number}",
                std::process::id()
            ));
            let mut file = File::create(&path).expect("create temp file");
            file.write_all(contents).expect("write temp file");
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn is_system_image_ext_format_file_missing() {
        assert!(!FileSystemStatus::is_system_image_ext_format_for_testing(
            Path::new("/nonexistent")
        ));
    }

    #[test]
    fn is_system_image_ext_format_file_size_too_small() {
        let file = TempFile::with_contents(&[0u8; 100]);
        assert!(!FileSystemStatus::is_system_image_ext_format_for_testing(
            &file.0
        ));
    }

    #[test]
    fn is_system_image_ext_format_magic_number_does_not_match() {
        let file = TempFile::with_contents(&[0u8; 2048]);
        assert!(!FileSystemStatus::is_system_image_ext_format_for_testing(
            &file.0
        ));
    }

    #[test]
    fn is_system_image_ext_format_magic_number_matches() {
        let mut data = [0u8; 2048];
        // Magic signature (0xEF53) is in little-endian order.
        data[0x400 + 0x38] = 0x53;
        data[0x400 + 0x39] = 0xEF;
        let file = TempFile::with_contents(&data);
        assert!(FileSystemStatus::is_system_image_ext_format_for_testing(
            &file.0
        ));
    }
}

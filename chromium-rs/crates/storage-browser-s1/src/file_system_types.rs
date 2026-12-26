// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/common/file_system/file_system_types.h`, and of the public
//! file system types of `blink/public/platform/web_file_system_type.h`.
//!
//! The C++ `blink::WebFileSystemType` is in
//! `third_party/blink/public/platform/web_file_system_type.h`, which is in the
//! source tree. Its four values are the same here as there, and the C++ enum has
//! no other values. They are also the same as in `FileSystemType`, which is what
//! the C++ relies on.
//!
//! The numeric values of the types are not stable across Chrome versions, and
//! must not be saved.

/// `blink::WebFileSystemType`: the public types, which WebKit and the renderer
/// know. Only the four used by this crate are here.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebFileSystemType {
    Temporary = 0,
    Persistent = 1,
    Isolated = 2,
    External = 3,
}

/// `storage::FileSystemType`. The variants are in the order of the C++ enum,
/// and the comparisons of the derived `Ord` are those of the C++ integers.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileSystemType {
    /// Indicates uninitialized or invalid filesystem type.
    Unknown = -1,
    // Public types, that are embedded in filesystem: URL and exposed to
    // WebKit/renderer.
    Temporary = WebFileSystemType::Temporary as i32,
    Persistent = WebFileSystemType::Persistent as i32,
    /// Indicates non-sandboxed isolated filesystem.
    Isolated = WebFileSystemType::Isolated as i32,
    /// Indicates filesystems that are mounted externally via ExternalMountPoints
    /// with a well-known mount name.
    External = WebFileSystemType::External as i32,
    // Private types, that should not appear in filesystem: URL.
    /// Should be used only for testing.
    Test = 100,
    /// Indicates a local filesystem where we can access files using local path.
    Local = 101,
    /// Indicates a transient, isolated file system for dragged files.
    Dragged = 103,
    /// Indicates media filesystem which we can access with same manner to
    /// regular filesystem.
    LocalMedia = 104,
    /// Indicates media filesystem to which we need special protocol to access,
    /// such as MTP or PTP.
    DeviceMedia = 105,
    /// Indicates a Syncable sandboxed filesystem which can be backed by a cloud
    /// storage service.
    Syncable = 106,
    /// Indicates a special filesystem type for internal file sync operation for
    /// Syncable sandboxed filesystems.
    SyncableForInternalSync = 107,
    /// Indicates an external filesystem accessible by file paths from platform
    /// Apps.
    LocalForPlatformApp = 108,
    /// A filesystem that is mounted via the FileSystemProvider API.
    Provided = 110,
    /// A media filesystem such as MTP or PTP, mounted as a file storage not
    /// limited to media files.
    DeviceMediaAsFileStorage = 111,
    /// A filesystem to provide access to contents managed by ARC.
    ArcContent = 112,
    /// A filesystem to provide access to documents providers in ARC.
    ArcDocumentsProvider = 113,
    /// Indicates a DriveFS filesystem which provides access to Google Drive.
    DriveFs = 114,
    /// Indicates an SmbFs filesystem which provides access to SMB file shares.
    SmbFs = 115,
    /// Indicates a FUSE filesystem which provides access to virtual files.
    FuseBox = 116,
    /// A filesystem whose file contents live only in browser process memory.
    InMemory = 117,
}

/// `kFileSystemInternalTypeEnumStart`: the first value of the internal types.
/// This is not a file system type.
pub const INTERNAL_TYPE_ENUM_START: i32 = 99;

/// `kFileSystemTypeLast`: the last internal type.
pub const FILE_SYSTEM_TYPE_LAST: FileSystemType = FileSystemType::InMemory;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_types_match_web_types() {
        assert_eq!(
            FileSystemType::Temporary as i32,
            WebFileSystemType::Temporary as i32
        );
        assert_eq!(FileSystemType::External as i32, 3);
        assert!(FileSystemType::Unknown < FileSystemType::Temporary);
        assert!(FileSystemType::External < FileSystemType::Test);
        assert_eq!(FILE_SYSTEM_TYPE_LAST as i32, 117);
        assert!((FILE_SYSTEM_TYPE_LAST as i32) >= INTERNAL_TYPE_ENUM_START);
    }
}

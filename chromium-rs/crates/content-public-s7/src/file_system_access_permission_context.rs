// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/file_system_access_permission_context.h`.
//!
//! The context is used on the UI thread only. The C++ `blink::mojom` types
//! that are not in `chromium-mojom` (the file picker options) are an associated
//! type of the trait, and `WellKnownDirectory` is defined in `stand_ins`.

use std::fmt;
use std::rc::Rc;

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use net_base_s6::file_path::FilePath;
use storage_browser_s1::file_system_url::FileSystemURL;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::file_system_access_permission_grant::FileSystemAccessPermissionGrant;
use crate::file_system_access_write_item::FileSystemAccessWriteItem;
use crate::stand_ins::{RenderFrameHost, WellKnownDirectory};

/// `content::PathType`. The values are used in JSON serialization, so they are
/// not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathType {
    /// A path on the local file system, which `base::File` can operate on.
    Local = 0,
    /// A path on an "external" file system, accessed only through the
    /// file system abstraction. Used for `virtual_path` of a selected file.
    External = 1,
}

/// `content::PathInfo`: a path and the name to display for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathInfo {
    /// The type of the path.
    pub path_type: PathType,
    /// The full path of the file or directory.
    pub path: FilePath,
    /// The display name, which is never empty. Usually the basename of the
    /// path, but not for Android content URIs. Bytes, as the C++ `std::string`.
    pub display_name: Vec<u8>,
}

impl PartialOrd for PathInfo {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// `PathInfo::operator<=>`: compares the type, then the path bytes, then the
/// display name.
impl Ord for PathInfo {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.path_type
            .cmp(&other.path_type)
            .then_with(|| self.path.value().cmp(other.path.value()))
            .then_with(|| self.display_name.cmp(&other.display_name))
    }
}

impl Default for PathInfo {
    /// `PathInfo::PathInfo()`: a local path with no path and no name.
    fn default() -> Self {
        PathInfo {
            path_type: PathType::Local,
            path: FilePath::new(Vec::new()),
            display_name: Vec::new(),
        }
    }
}

/// `base::FilePath::BaseName` for the POSIX form of the path: the part after the
/// last separator, with trailing separators removed first. A single separator is
/// kept.
fn base_name(path: &[u8]) -> Vec<u8> {
    let mut end = path.len();
    while end > 1 && path.get(end - 1) == Some(&b'/') {
        end -= 1;
    }
    let mut trimmed = path.get(..end).unwrap_or(&[]);
    if let Some(last_separator) = trimmed.iter().rposition(|&byte| byte == b'/') {
        if last_separator + 1 < trimmed.len() {
            trimmed = trimmed.get(last_separator + 1..).unwrap_or(&[]);
        }
    }
    trimmed.to_vec()
}

impl PathInfo {
    /// `PathInfo::PathInfo(base::FilePath path)`: a local path whose display
    /// name is its basename.
    ///
    /// # Panics
    ///
    /// Panics if the path or the display name is empty, as the C++ CHECKs.
    pub fn from_path(path: FilePath) -> Self {
        let display_name = base_name(path.value());
        Self::with_type_and_display_name(PathType::Local, path, display_name)
    }

    /// `PathInfo::PathInfo(base::FilePath::StringViewType path)`: as
    /// `from_path`, for the bytes of a path.
    ///
    /// # Panics
    ///
    /// Panics as `from_path` does.
    pub fn from_path_bytes(path: &[u8]) -> Self {
        Self::from_path(FilePath::new(path.to_vec()))
    }

    /// `PathInfo::PathInfo(PathType type, base::FilePath path)`.
    ///
    /// # Panics
    ///
    /// Panics as `from_path` does.
    pub fn with_type(path_type: PathType, path: FilePath) -> Self {
        let display_name = base_name(path.value());
        Self::with_type_and_display_name(path_type, path, display_name)
    }

    /// `PathInfo::PathInfo(base::FilePath path, std::string display_name)`.
    ///
    /// # Panics
    ///
    /// Panics if the path or the display name is empty.
    pub fn with_display_name(path: FilePath, display_name: Vec<u8>) -> Self {
        Self::with_type_and_display_name(PathType::Local, path, display_name)
    }

    /// `PathInfo::PathInfo(PathType type, base::FilePath path, std::string
    /// display_name)`.
    ///
    /// # Panics
    ///
    /// Panics if the path or the display name is empty, as the C++ CHECKs.
    pub fn with_type_and_display_name(
        path_type: PathType,
        path: FilePath,
        display_name: Vec<u8>,
    ) -> Self {
        assert!(!path.is_empty(), "PathInfo: the path must not be empty");
        assert!(
            !display_name.is_empty(),
            "PathInfo: the display name must not be empty"
        );
        PathInfo {
            path_type,
            path,
            display_name,
        }
    }
}

/// `operator<<(std::ostream&, const PathInfo&)`, for the tests: the type, the
/// path and the display name, separated by colons.
impl fmt::Display for PathInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}",
            self.path_type as i32,
            String::from_utf8_lossy(self.path.value()),
            String::from_utf8_lossy(&self.display_name)
        )
    }
}

/// `FileSystemAccessPermissionContext::AccessTrigger`: the context that led to
/// a permission grant or a sensitive entry check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessTrigger {
    /// The path was the result of an "open" dialog. Only read access to files
    /// is granted automatically.
    Open,
    /// The path was the result of a "save" dialog, and may be granted write
    /// access immediately.
    Save,
    /// The path was loaded from storage. The grant does not start out granted,
    /// even for read access.
    LoadFromStorage,
    /// The path was the result of a drag and drop. Read access starts granted,
    /// write access requires a prompt.
    DragAndDrop,
    /// Not the result of a user action (child handles, programmatic reads). No
    /// prompt is shown.
    ProgrammaticRead,
    /// Not the result of a user action, for a write. Write-blocklisted paths
    /// are blocked, and no prompt is shown.
    ProgrammaticWrite,
}

/// `FileSystemAccessPermissionContext::HandleType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HandleType {
    /// A file handle.
    File,
    /// A directory handle.
    Directory,
}

/// `FileSystemAccessPermissionContext::SensitiveEntryResult`. The values are
/// persisted to logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SensitiveEntryResult {
    /// Access to the entry is allowed.
    Allowed = 0,
    /// The user should pick a different entry.
    TryAgain = 1,
    /// Abandon entirely, as if the picking was cancelled.
    Abort = 2,
}

impl SensitiveEntryResult {
    /// `FileSystemAccessPermissionContext::SensitiveEntryResult::kMaxValue`,
    /// which is `kAbort`.
    pub const MAX_VALUE: SensitiveEntryResult = SensitiveEntryResult::Abort;
}

/// `FileSystemAccessPermissionContext::AfterWriteCheckResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AfterWriteCheckResult {
    /// The write is allowed.
    Allow,
    /// The write is blocked.
    Block,
}

/// `FileSystemAccessPermissionContext::EntriesAllowedByEnterprisePolicyCallback`.
pub type EntriesAllowedByEnterprisePolicyCallback = Box<dyn FnOnce(Vec<PathInfo>)>;

/// `content::FileSystemAccessPermissionContext`: the embedder's permission
/// context for the File System Access API. All its methods are called on the
/// UI thread.
pub trait FileSystemAccessPermissionContext {
    /// `blink::mojom::FilePickerOptionsPtr`: the options of a file picker,
    /// whose generated type is not in `chromium-mojom`.
    type FilePickerOptions;

    /// `FileSystemAccessPermissionContext::GetReadPermissionGrant`.
    fn get_read_permission_grant(
        &self,
        origin: &Origin,
        path_info: &PathInfo,
        handle_type: HandleType,
        access_trigger: AccessTrigger,
    ) -> Rc<dyn FileSystemAccessPermissionGrant>;

    /// `FileSystemAccessPermissionContext::GetWritePermissionGrant`. May return
    /// a grant for a directory that contains `path_info`.
    fn get_write_permission_grant(
        &self,
        origin: &Origin,
        path_info: &PathInfo,
        handle_type: HandleType,
        access_trigger: AccessTrigger,
    ) -> Rc<dyn FileSystemAccessPermissionGrant>;

    /// `FileSystemAccessPermissionContext::ConfirmSensitiveEntryAccess`: checks
    /// whether access to the path is allowed, such as for the Windows system
    /// directory, the root of the home directory, or dangerous download
    /// extensions. Calls `callback` with the result, after any UI.
    #[allow(clippy::too_many_arguments)]
    fn confirm_sensitive_entry_access(
        &self,
        origin: &Origin,
        path_info: &PathInfo,
        handle_type: HandleType,
        access_trigger: AccessTrigger,
        frame_id: GlobalRenderFrameHostId,
        callback: Box<dyn FnOnce(SensitiveEntryResult)>,
    );

    /// `FileSystemAccessPermissionContext::PerformAfterWriteChecks`: runs a
    /// finished write through checks such as malware checks.
    fn perform_after_write_checks(
        &self,
        item: Box<FileSystemAccessWriteItem>,
        frame_id: GlobalRenderFrameHostId,
        callback: Box<dyn FnOnce(AfterWriteCheckResult)>,
    );

    /// `FileSystemAccessPermissionContext::IsFileTypeDangerous`: whether the
    /// file type blocks file operations that create or access it.
    fn is_file_type_dangerous(&self, path: &FilePath) -> bool;

    /// `FileSystemAccessPermissionContext::CanShowFilePicker`: `Err` with the
    /// reason if the frame may not use the file picker.
    fn can_show_file_picker(&self, rfh: &dyn RenderFrameHost) -> Result<(), String>;

    /// `FileSystemAccessPermissionContext::CanObtainReadPermission`: whether
    /// the origin has read permission, or can request it. Blocks file dialogs
    /// that would be pointless.
    fn can_obtain_read_permission(&self, origin: &Origin) -> bool;

    /// `FileSystemAccessPermissionContext::CanObtainWritePermission`: as for
    /// read permission, for save dialogs.
    fn can_obtain_write_permission(&self, origin: &Origin) -> bool;

    /// `FileSystemAccessPermissionContext::SetLastPickedDirectory`: stores the
    /// directory a file picker chose, under `origin` and `id`.
    fn set_last_picked_directory(&self, origin: &Origin, id: &str, path_info: &PathInfo);

    /// `FileSystemAccessPermissionContext::GetLastPickedDirectory`.
    fn get_last_picked_directory(&self, origin: &Origin, id: &str) -> PathInfo;

    /// `FileSystemAccessPermissionContext::GetWellKnownDirectoryPath`: the path
    /// of a well-known directory. For downloads, `origin` decides whether the
    /// browser's download directory is used.
    fn get_well_known_directory_path(
        &self,
        directory: WellKnownDirectory,
        origin: &Origin,
    ) -> FilePath;

    /// `FileSystemAccessPermissionContext::GetPickerTitle`: the title of the
    /// file picker, as UTF-16 code units.
    fn get_picker_title(&self, options: &Self::FilePickerOptions) -> Vec<u16>;

    /// `FileSystemAccessPermissionContext::NotifyEntryMoved`: the file or
    /// directory moved, and the grants are updated.
    fn notify_entry_moved(&self, origin: &Origin, old_path: &PathInfo, new_path: &PathInfo);

    /// `FileSystemAccessPermissionContext::NotifyEntryModified`: restores read
    /// access that a `remove()` call might have revoked.
    fn notify_entry_modified(&self, origin: &Origin, path: &PathInfo);

    /// `FileSystemAccessPermissionContext::NotifyEntryRemovalAttempted`: a
    /// removal of `path` was attempted, and the grants are updated.
    fn notify_entry_removal_attempted(&self, origin: &Origin, path: &PathInfo);

    /// `FileSystemAccessPermissionContext::OnFileCreatedFromShowSaveFilePicker`:
    /// a file was created by `window.showSaveFilePicker()`.
    fn on_file_created_from_show_save_file_picker(
        &self,
        file_picker_binding_context: &GURL,
        url: &FileSystemURL,
    );

    /// `FileSystemAccessPermissionContext::CheckPathsAgainstEnterprisePolicy`:
    /// checks `entries` against the enterprise policies, and calls `callback`
    /// with the entries that are allowed.
    fn check_paths_against_enterprise_policy(
        &self,
        entries: Vec<PathInfo>,
        frame_id: GlobalRenderFrameHostId,
        callback: EntriesAllowedByEnterprisePolicyCallback,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> FilePath {
        FilePath::new(text.as_bytes().to_vec())
    }

    #[test]
    fn display_name_is_the_basename() {
        assert_eq!(
            PathInfo::from_path(path("/a/b.txt")).display_name,
            b"b.txt".to_vec()
        );
        assert_eq!(
            PathInfo::from_path(path("/a/b/")).display_name,
            b"b".to_vec()
        );
        assert_eq!(
            PathInfo::from_path(path("file")).display_name,
            b"file".to_vec()
        );
        assert_eq!(PathInfo::from_path(path("/")).display_name, b"/".to_vec());
    }

    #[test]
    fn from_path_bytes_is_the_same_as_from_path() {
        assert_eq!(
            PathInfo::from_path_bytes(b"/x/y"),
            PathInfo::from_path(path("/x/y"))
        );
    }

    #[test]
    fn with_type_keeps_the_type() {
        let info = PathInfo::with_type(PathType::External, path("/x/y"));
        assert_eq!(info.path_type, PathType::External);
        assert_eq!(info.display_name, b"y".to_vec());
    }

    #[test]
    fn explicit_display_name_is_kept() {
        let info = PathInfo::with_display_name(path("content://1"), b"photo.png".to_vec());
        assert_eq!(info.path_type, PathType::Local);
        assert_eq!(info.display_name, b"photo.png".to_vec());
    }

    #[test]
    #[should_panic(expected = "path must not be empty")]
    fn empty_path_is_refused() {
        PathInfo::from_path(FilePath::new(Vec::new()));
    }

    #[test]
    #[should_panic(expected = "display name must not be empty")]
    fn empty_display_name_is_refused() {
        PathInfo::with_display_name(path("/x"), Vec::new());
    }

    #[test]
    fn prints_type_path_and_name() {
        let info = PathInfo::from_path(path("/a/b.txt"));
        assert_eq!(info.to_string(), "0:/a/b.txt:b.txt");
    }

    #[test]
    fn orders_by_type_then_path_then_name() {
        let local = PathInfo::from_path(path("/b"));
        let external = PathInfo::with_type(PathType::External, path("/a"));
        assert!(local < external);
        assert!(PathInfo::from_path(path("/a")) < PathInfo::from_path(path("/b")));
    }

    #[test]
    fn default_is_an_empty_local_path() {
        let info = PathInfo::default();
        assert_eq!(info.path_type, PathType::Local);
        assert!(info.path.is_empty());
        assert!(info.display_name.is_empty());
    }
}

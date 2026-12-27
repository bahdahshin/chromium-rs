// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/directory_helpers.h` and `.cc`.

use std::cell::RefCell;
use std::path::PathBuf;

use chromium_proto::remoting::proto::file_transfer::FileTransfer_Error_Type;
use remoting_base_s1::from_here;
use remoting_base_s2::protocol::file_transfer_helpers::{
    make_file_transfer_error, FileTransferResult,
};

/// The keys of `base::PathService` that the upload folder can come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKey {
    /// `base::DIR_USER_DESKTOP`, the upload folder of a Linux desktop.
    UserDesktop,
    /// `chrome::DIR_DEFAULT_DOWNLOADS_SAFE`, the upload folder of ChromeOS.
    /// The key itself is defined in `chrome/common/chrome_paths.h`, which is
    /// not ported, so the caller supplies the path service that knows it.
    DefaultDownloadsSafe,
}

/// `base::PathService::Get`: the directory for `key`, or `None` if the path
/// service does not know it.
pub trait PathService {
    fn get(&self, key: PathKey) -> Option<PathBuf>;
}

thread_local! {
    // `g_upload_directory_for_testing` in C++. It is kept per thread, since the
    // tests run on several threads.
    static UPLOAD_DIRECTORY_FOR_TESTING: RefCell<Option<PathBuf>> =
        const { RefCell::new(None) };
}

fn get_directory(paths: &dyn PathService, key: PathKey) -> FileTransferResult<PathBuf> {
    match paths.get(key) {
        Some(directory) => FileTransferResult::from_success(directory),
        None => FileTransferResult::from_error(make_file_transfer_error(
            from_here!(),
            FileTransfer_Error_Type::UNEXPECTED_ERROR,
            None,
        )),
    }
}

/// Returns the exact path of the user's upload folder. The folder is the one
/// for `upload_key`, unless a test has set another with
/// [`set_file_upload_directory_for_testing`]. This should be run in the context
/// of the user.
pub fn get_file_upload_directory(
    paths: &dyn PathService,
    upload_key: PathKey,
) -> FileTransferResult<PathBuf> {
    let for_testing = UPLOAD_DIRECTORY_FOR_TESTING.with(|dir| dir.borrow().clone());
    if let Some(dir) = for_testing {
        return FileTransferResult::from_success(dir);
    }
    get_directory(paths, upload_key)
}

/// Sets the upload folder that [`get_file_upload_directory`] returns for the
/// current thread.
pub fn set_file_upload_directory_for_testing(dir: PathBuf) {
    UPLOAD_DIRECTORY_FOR_TESTING.with(|slot| *slot.borrow_mut() = Some(dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePathService {
        desktop: Option<PathBuf>,
        downloads: Option<PathBuf>,
    }

    impl PathService for FakePathService {
        fn get(&self, key: PathKey) -> Option<PathBuf> {
            match key {
                PathKey::UserDesktop => self.desktop.clone(),
                PathKey::DefaultDownloadsSafe => self.downloads.clone(),
            }
        }
    }

    #[test]
    fn upload_directory_comes_from_the_key() {
        let paths = FakePathService {
            desktop: Some(PathBuf::from("/home/alice/Desktop")),
            downloads: Some(PathBuf::from("/home/alice/Downloads")),
        };
        let desktop = get_file_upload_directory(&paths, PathKey::UserDesktop);
        assert!(desktop.is_success());
        assert_eq!(desktop.success(), &PathBuf::from("/home/alice/Desktop"));
        let downloads = get_file_upload_directory(&paths, PathKey::DefaultDownloadsSafe);
        assert!(downloads.is_success());
        assert_eq!(downloads.success(), &PathBuf::from("/home/alice/Downloads"));
    }

    #[test]
    fn missing_path_is_an_unexpected_error() {
        let paths = FakePathService {
            desktop: None,
            downloads: None,
        };
        let result = get_file_upload_directory(&paths, PathKey::UserDesktop);
        assert!(result.is_error());
        assert_eq!(
            result.error().r#type,
            Some(FileTransfer_Error_Type::UNEXPECTED_ERROR)
        );
    }

    #[test]
    fn testing_override_wins_over_path_service() {
        set_file_upload_directory_for_testing(PathBuf::from("/tmp/upload"));
        let paths = FakePathService {
            desktop: None,
            downloads: None,
        };
        let result = get_file_upload_directory(&paths, PathKey::UserDesktop);
        assert!(result.is_success());
        assert_eq!(result.success(), &PathBuf::from("/tmp/upload"));
    }
}

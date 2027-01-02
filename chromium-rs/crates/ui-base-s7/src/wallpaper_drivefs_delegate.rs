// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::WallpaperDriveFsDelegate`: the custom wallpaper that is synced through
//! DriveFS.
//!
//! The C++ interface takes `base::OnceCallback`s. They are boxed closures here,
//! and each one runs at most once. The methods take `&self`, so that an
//! implementation keeps its state behind `RefCell` or similar.

use std::path::{Path, PathBuf};

use ash_public_s3::image_downloader::DownloadCallback;
use chromium_base::time::Time;
use components_user_manager_s1::account_id::AccountId;

/// `ash::WallpaperDriveFsDelegate`.
pub trait WallpaperDriveFsDelegate {
    /// `GetWallpaperPath(account_id)`: the path where the synced custom
    /// wallpaper is saved in DriveFS. The path is empty when DriveFS cannot be
    /// reached. When DriveFS is mounted and the integration service of the
    /// account is available, the path is always valid.
    fn get_wallpaper_path(&self, account_id: &AccountId) -> PathBuf;

    /// `SaveWallpaper(account_id, source, callback)`: copies `source` to
    /// DriveFS, then runs `callback` with whether that succeeded. `source` is
    /// not checked to be a valid JPEG file: the caller must do that.
    fn save_wallpaper(
        &self,
        account_id: &AccountId,
        source: &Path,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `GetWallpaperModificationTime(account_id, callback)`: runs `callback`
    /// with the modification time of the wallpaper file in DriveFS. When the
    /// file does not exist or DriveFS is not mounted, the time is the default
    /// `base::Time()`.
    fn get_wallpaper_modification_time(
        &self,
        account_id: &AccountId,
        callback: Box<dyn FnOnce(Time)>,
    );

    /// `WaitForWallpaperChange(account_id, callback)`: waits for the DriveFS
    /// wallpaper file to change, then runs `callback` with `true`. Changes of
    /// any kind count: the file may have been added, deleted or modified. The
    /// callback gets `false` when the changes cannot be observed, for example
    /// because DriveFS is or becomes unavailable for the account.
    fn wait_for_wallpaper_change(&self, account_id: &AccountId, callback: Box<dyn FnOnce(bool)>);

    /// `DownloadAndDecodeWallpaper(account_id, callback)`: downloads and
    /// decodes the DriveFS wallpaper file, then runs `callback` with the image.
    /// On failure, such as a missing file or a DriveFS error, the image is the
    /// default empty image.
    fn download_and_decode_wallpaper(&self, account_id: &AccountId, callback: DownloadCallback);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A delegate that has no DriveFS: every request gets the failure reply.
    struct NoDriveFs {
        replies: RefCell<Vec<&'static str>>,
    }

    impl WallpaperDriveFsDelegate for NoDriveFs {
        fn get_wallpaper_path(&self, _account_id: &AccountId) -> PathBuf {
            PathBuf::new()
        }

        fn save_wallpaper(
            &self,
            _account_id: &AccountId,
            _source: &Path,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            callback(false);
            self.replies.borrow_mut().push("save");
        }

        fn get_wallpaper_modification_time(
            &self,
            _account_id: &AccountId,
            callback: Box<dyn FnOnce(Time)>,
        ) {
            callback(Time::default());
            self.replies.borrow_mut().push("modification_time");
        }

        fn wait_for_wallpaper_change(
            &self,
            _account_id: &AccountId,
            callback: Box<dyn FnOnce(bool)>,
        ) {
            callback(false);
            self.replies.borrow_mut().push("wait");
        }

        fn download_and_decode_wallpaper(
            &self,
            _account_id: &AccountId,
            callback: DownloadCallback,
        ) {
            callback(&ui_gfx_s1::image_skia::ImageSkia::default());
            self.replies.borrow_mut().push("download");
        }
    }

    #[test]
    fn failure_replies_reach_the_callbacks() {
        let delegate = NoDriveFs {
            replies: RefCell::new(Vec::new()),
        };
        let account = AccountId::default();
        let saved = Rc::new(RefCell::new(None));
        let saved_in_callback = Rc::clone(&saved);
        delegate.save_wallpaper(
            &account,
            Path::new("/tmp/wallpaper.jpg"),
            Box::new(move |success| *saved_in_callback.borrow_mut() = Some(success)),
        );
        assert_eq!(*saved.borrow(), Some(false));
        assert_eq!(delegate.get_wallpaper_path(&account), PathBuf::new());
        assert_eq!(*delegate.replies.borrow(), vec!["save"]);
    }
}

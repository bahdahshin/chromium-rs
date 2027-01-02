// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/scanning/scanning_app_delegate.h`.
//!
//! The C++ class is an interface with only pure virtual methods, so it is a
//! trait. `ui::SelectFilePolicy`, `content::WebUI` and `scanning::mojom::ScanService`
//! are in other slices, so they are marker traits here.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;

/// `ui::SelectFilePolicy`, which is in another slice.
pub trait SelectFilePolicy {}

/// `content::WebUI`, which is in another slice.
pub trait WebUI {}

/// `scanning::mojom::ScanService`, whose mojom module is not in `chromium-mojom`.
pub trait ScanService {}

/// `ScanningAppDelegate::BindScanServiceCallback`: a repeating callback, so it
/// is shared.
pub type BindScanServiceCallback = Rc<dyn Fn(PendingReceiver<dyn ScanService>)>;

/// `ash::ScanningAppDelegate`.
pub trait ScanningAppDelegate {
    /// Returns a ChromeSelectFilePolicy used to open a select dialog.
    fn create_chrome_select_file_policy(&self) -> Box<dyn SelectFilePolicy>;

    /// Gets the display name from `path` to show in the Scan To dropdown. The
    /// Google Drive root and the MyFiles directory are shown as "Google Drive"
    /// and "My Files". The name keeps the bytes of the file name, as the C++
    /// `std::string` does.
    fn get_base_name_from_path(&self, path: &Path) -> Vec<u8>;

    /// Gets the MyFiles path for the current user.
    fn get_my_files_path(&self) -> PathBuf;

    /// Gets scan settings from the Pref service.
    fn get_scan_settings_from_prefs(&self) -> String;

    /// Determines if `path_to_file` is a supported file path for the Files app.
    fn is_file_path_supported(&self, path_to_file: &Path) -> bool;

    /// Opens the Media app with the files specified in `file_paths`.
    fn open_files_in_media_app(&self, file_paths: &[PathBuf]);

    /// Saves scan settings to the Pref service.
    fn save_scan_settings_to_prefs(&self, scan_settings: &str);

    /// Opens the Files app with `path_to_file` highlighted. `callback` gets
    /// false if `path_to_file` is not found in the filesystem.
    fn show_file_in_files_app(&self, path_to_file: &Path, callback: Box<dyn FnOnce(bool)>);

    /// Returns the callback that binds a ScanService receiver for `web_ui`.
    fn get_bind_scan_service_callback(&self, web_ui: &dyn WebUI) -> BindScanServiceCallback;
}

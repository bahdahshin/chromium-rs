// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/files_internals/files_internals_ui_delegate.h`: the services of
//! the browser that the Files internals page uses.
//!
//! The setters take `&self`, as the C++ setters change the state behind the
//! interface. An implementation keeps its state in cells.

use chromium_base::value::Value;

/// `FilesInternalsUIDelegate`.
pub trait FilesInternalsUIDelegate {
    /// Gives the debug JSON of the file system.
    fn get_debug_json(&self, callback: Box<dyn FnOnce(&Value)>);

    /// Gives the file system URLs of the Downloads folder.
    fn get_downloads_fs_urls(&self, callback: Box<dyn FnOnce(&str)>);

    /// Gives the tasks of the file at `file_system_url`.
    fn get_file_tasks(&self, file_system_url: &str, callback: Box<dyn FnOnce(&str)>);

    fn get_smbfs_enable_verbose_logging(&self) -> bool;
    fn set_smbfs_enable_verbose_logging(&self, enabled: bool);

    fn get_office_file_handlers(&self) -> String;
    fn clear_office_file_handlers(&self);

    fn get_move_confirmation_shown_for_drive(&self) -> bool;
    fn get_move_confirmation_shown_for_one_drive(&self) -> bool;
    fn get_move_confirmation_shown_for_local_to_drive(&self) -> bool;
    fn get_move_confirmation_shown_for_local_to_one_drive(&self) -> bool;
    fn get_move_confirmation_shown_for_cloud_to_drive(&self) -> bool;
    fn get_move_confirmation_shown_for_cloud_to_one_drive(&self) -> bool;

    fn get_always_move_office_files_to_drive(&self) -> bool;
    fn set_always_move_office_files_to_drive(&self, always_move: bool);

    fn get_always_move_office_files_to_one_drive(&self) -> bool;
    fn set_always_move_office_files_to_one_drive(&self, always_move: bool);
}

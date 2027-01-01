// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/app_install/app_install_dialog_args.{h,cc}`.
//!
//! `mojom::AppInfoDataPtr` is a nullable pointer, so `data` is an `Option`.
//! The mojom type is not in the tree, so the caller chooses `D`.

use components_services_s3::package_id::PackageId;

/// `AppInfoArgs`.
pub struct AppInfoArgs<D> {
    pub package_id: PackageId,
    /// `mojom::AppInfoDataPtr`. Null in C++ is `None` here.
    pub data: Option<D>,
    /// `dialog_accepted_callback`: called with whether the user accepted.
    pub dialog_accepted_callback: Option<Box<dyn FnOnce(bool)>>,
}

/// `NoAppErrorArgs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoAppErrorArgs;

/// `ConnectionErrorArgs`.
#[derive(Default)]
pub struct ConnectionErrorArgs {
    /// `try_again_callback`: run when the user asks to try again.
    pub try_again_callback: Option<Box<dyn FnOnce()>>,
}

/// `AppInstallDialogArgs`: the `std::variant` of the three kinds.
pub enum AppInstallDialogArgs<D> {
    AppInfo(AppInfoArgs<D>),
    NoAppError(NoAppErrorArgs),
    ConnectionError(ConnectionErrorArgs),
}

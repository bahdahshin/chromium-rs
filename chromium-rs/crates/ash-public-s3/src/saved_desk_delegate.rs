// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/saved_desk_delegate.h`.

use std::rc::Rc;

use ui_gfx_s1::image_skia::ImageSkia;

/// `SavedDeskDelegate::GetAppLaunchDataCallback`: runs with the app launch
/// data, or with `None` when there is none.
pub type GetAppLaunchDataCallback<T> = Box<dyn FnOnce(Option<Box<T>>)>;

/// The delegate that the shell owns, and that ash uses to talk to
/// `DesksClient` in Chrome. The types of Chrome and the window system are
/// associated types, which Chrome chooses.
pub trait SavedDeskDelegate {
    /// `aura::Window`.
    type Window: ?Sized;
    /// `app_restore::AppLaunchInfo`.
    type AppLaunchInfo;
    /// `desks_storage::DeskModel`.
    type DeskModel: ?Sized;
    /// `desks_storage::AdminTemplateService`.
    type AdminTemplateService: ?Sized;
    /// `ui::ColorProvider`.
    type ColorProvider: ?Sized;
    /// `ash::DeskTemplate`.
    type DeskTemplate;

    /// Gathers the app launch data of `window`, to build a saved desk. The
    /// data goes to `callback`, which may run now or later, depending on the
    /// app. The callback gets no data when none can be built: the window has
    /// no app id, or the user session is not the primary active one.
    fn get_app_launch_data_for_saved_desk(
        &self,
        window: &Self::Window,
        callback: GetAppLaunchDataCallback<Self::AppLaunchInfo>,
    );

    /// The desk storage backend: the local one, or the Chrome sync one when
    /// the feature `DeskTemplateSync` is on.
    fn get_desk_model(&self) -> Option<Rc<Self::DeskModel>>;

    /// The admin template service of the active profile.
    fn get_admin_template_service(&self) -> Option<Rc<Self::AdminTemplateService>>;

    /// Whether `window` is persistable. A persistable window is tracked and
    /// saved as part of the desk.
    fn is_window_persistable(&self, window: &Self::Window) -> bool;

    /// The icon for a special identifier, such as the NTP or an incognito
    /// window. Returns `None` when `icon_identifier` is not a special one.
    /// `color_provider` is the color provider of an incognito window, or
    /// `None`.
    fn maybe_retrieve_icon_for_special_identifier(
        &self,
        icon_identifier: &str,
        color_provider: Option<&Self::ColorProvider>,
    ) -> Option<ImageSkia>;

    /// Fetches the icon of the app `app_id` at `desired_icon_size`, and gives
    /// it to `callback`, which may run now.
    fn get_icon_for_app_id(
        &self,
        app_id: &str,
        desired_icon_size: i32,
        callback: Box<dyn FnOnce(&ImageSkia)>,
    );

    /// Launches the apps of a saved desk into the active desk. It runs right
    /// after a desk is created for a saved desk.
    fn launch_apps_from_saved_desk(&self, saved_desk: Box<Self::DeskTemplate>);

    /// Whether `window` is supported by the desk templates feature or by the
    /// save and recall feature.
    fn is_window_supported_for_saved_desk(&self, window: &Self::Window) -> bool;

    /// The readable name of the app, such as "Chrome" for its id.
    fn get_app_short_name(&self, app_id: &str) -> String;

    /// Whether the app `app_id` can be launched from a saved desk.
    fn is_app_available(&self, app_id: &str) -> bool;
}

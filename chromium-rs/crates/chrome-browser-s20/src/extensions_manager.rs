// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/web_applications/extensions_manager.h`: the interface of the
//! extensions system as the web apps code uses it.
//!
//! The header also declares the static functions `CreateForProfile` and
//! `GetExtensionSystemSharedFactory`. They return the implementation, which is
//! not in this crate, so they are not ported here.

use std::collections::HashSet;
use std::hash::Hash;

use chrome_browser_s9::user_display_mode::UserDisplayMode;

/// `web_app::ExtensionInstallGate`. Dropping it ends the gate, which is how the
/// extension install is no longer delayed.
pub trait ExtensionInstallGate {}

/// `web_app::ExtensionsManager`.
///
/// The C++ types of the file paths and of the shortcut info are declared only,
/// in other code. They are associated types here.
pub trait ExtensionsManager {
    /// `base::FilePath`.
    type FilePath: Eq + Hash;
    /// `web_app::ShortcutInfo`.
    type ShortcutInfo;

    /// `on_ready` will be called when the extensions system is ready.
    fn on_extension_system_ready(&mut self, on_ready: Box<dyn FnOnce()>);

    /// Returns the isolated storage paths from the extensions system.
    fn get_isolated_storage_paths(&mut self) -> HashSet<Self::FilePath>;

    /// Creates an `ExtensionInstallGate` which registers itself on the
    /// ExtensionService to delay extension installs.
    fn register_garbage_collection_install_gate(&mut self) -> Box<dyn ExtensionInstallGate>;

    fn is_extension_blocked_by_policy(&mut self, extension_id: &str) -> bool;

    fn is_extension_installed(&mut self, extension_id: &str) -> bool;

    /// `reason`, if given, receives the localized reason in UTF-16.
    fn is_extension_force_installed(
        &mut self,
        extension_id: &str,
        reason: Option<&mut Vec<u16>>,
    ) -> bool;

    fn is_extension_default_installed(&mut self, extension_id: &str) -> bool;

    fn is_external_extension_uninstalled(&mut self, extension_id: &str) -> bool;

    fn did_preinstalled_apps_perform_new_installation(&mut self) -> bool;

    fn is_preinstalled_extension_app_id(&mut self, app_id: &str) -> bool;

    fn copy_app_sorting_layout(&mut self, from_extension_id: &str, to_web_app_id: &str);

    fn get_extension_user_display_mode(&mut self, extension_id: &str) -> UserDisplayMode;

    /// `nullptr` in C++ is `None`.
    fn get_extension_shortcut_info(
        &mut self,
        extension_id: &str,
    ) -> Option<Box<Self::ShortcutInfo>>;

    fn wait_for_extension_shortcuts_deleted(
        &mut self,
        extension_id: &str,
        callback: Box<dyn FnOnce()>,
    );
}

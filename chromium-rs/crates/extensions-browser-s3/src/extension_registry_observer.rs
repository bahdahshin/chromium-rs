// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/extension_registry_observer.h`.
//!
//! The observer has default methods that do nothing, as the C++ virtual
//! methods do. The types of the other classes are associated types, since
//! they come from other parts of the browser.
//!
//! The C++ observer is a pure header. `UnloadedExtensionReason` is defined in
//! `extensions/browser/unloaded_extension_reason.h`, which no crate ports, so
//! its nine values are here.

use extensions_browser_s2::uninstall_reason::UninstallReason;

/// `UnloadedExtensionReason`, from `extensions/browser/unloaded_extension_reason.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnloadedExtensionReason {
    /// Undefined state used to initialize variables.
    Undefined,
    /// The extension is being disabled.
    Disable,
    /// The extension is being updated to a newer version.
    Update,
    /// The extension is being uninstalled.
    Uninstall,
    /// The extension has terminated.
    Terminate,
    /// The extension has been blocklisted.
    Blocklist,
    /// The profile is being shut down.
    ProfileShutdown,
    /// All extensions for the profile are blocked.
    LockAll,
    /// The extension is being migrated to a component action.
    MigratedToComponent,
}

/// Observer for the extension registry. It exists in its own header to reduce
/// the include burden for typical clients of the registry.
///
/// Loading (`on_extension_loaded`, `on_extension_ready`, `on_extension_unloaded`)
/// and installing (`on_extension_will_be_installed`, `on_extension_installed`,
/// `on_extension_uninstalled`) are separate event categories. Most observers
/// watch `on_extension_loaded`, because it says which extensions are enabled.
pub trait ExtensionRegistryObserver {
    /// The `content::BrowserContext` of the events.
    type BrowserContext: ?Sized;
    /// The `extensions::Extension`.
    type Extension: ?Sized;
    /// The `extensions::ExtensionRegistry`.
    type ExtensionRegistry: ?Sized;

    /// Called after an extension is loaded. It exists only in the enabled set
    /// of the registry.
    fn on_extension_loaded(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
    ) {
    }

    /// Called after an extension is loaded and its browser state is ready to
    /// start its child process.
    fn on_extension_ready(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
    ) {
    }

    /// Called after an extension is unloaded. It is no longer in the enabled
    /// set, but it can still be in another set.
    fn on_extension_unloaded(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
        _reason: UnloadedExtensionReason,
    ) {
    }

    /// Called after an extension goes from disabled to enabled, and after a
    /// blocklisted or blocked extension is loaded again as enabled.
    fn on_extension_enabled(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
    ) {
    }

    /// Called after an extension is reloaded and activated.
    fn on_extension_reloaded(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
    ) {
    }

    /// Called when `extension` is about to be installed. `is_update` is true
    /// when the installation updates it, and then `old_name` is the name of the
    /// previous version. The registry does not track the extension yet.
    fn on_extension_will_be_installed(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
        _is_update: bool,
        _old_name: &str,
    ) {
    }

    /// Called when the installation of `extension` is complete. It is in one of
    /// the registry sets, but it is not necessarily enabled.
    fn on_extension_installed(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
        _is_update: bool,
    ) {
    }

    /// Called after an extension is uninstalled. It is in none of the registry
    /// sets any more.
    fn on_extension_uninstalled(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
        _reason: UninstallReason,
    ) {
    }

    /// Called after the uninstallation of an extension is denied.
    fn on_extension_uninstallation_denied(
        &mut self,
        _browser_context: &Self::BrowserContext,
        _extension: &Self::Extension,
    ) {
    }

    /// Notifies the observer that the observed registry is going away.
    fn on_shutdown(&mut self, _registry: &Self::ExtensionRegistry) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    // An observer that counts the events it gets and uses the defaults for
    // the rest.
    #[derive(Default)]
    struct CountingObserver {
        loaded: usize,
        unloaded_reasons: Vec<UnloadedExtensionReason>,
        installed_updates: Vec<bool>,
    }

    impl ExtensionRegistryObserver for CountingObserver {
        type BrowserContext = str;
        type Extension = str;
        type ExtensionRegistry = str;

        fn on_extension_loaded(&mut self, _context: &str, _extension: &str) {
            self.loaded += 1;
        }

        fn on_extension_unloaded(
            &mut self,
            _context: &str,
            _extension: &str,
            reason: UnloadedExtensionReason,
        ) {
            self.unloaded_reasons.push(reason);
        }

        fn on_extension_installed(&mut self, _context: &str, _extension: &str, is_update: bool) {
            self.installed_updates.push(is_update);
        }
    }

    #[test]
    fn overridden_events_are_called_and_others_are_not() {
        let mut observer = CountingObserver::default();
        observer.on_extension_loaded("profile", "ext");
        observer.on_extension_ready("profile", "ext");
        observer.on_extension_unloaded("profile", "ext", UnloadedExtensionReason::Disable);
        observer.on_extension_installed("profile", "ext", true);
        observer.on_extension_installed("profile", "ext", false);
        observer.on_shutdown("registry");
        assert_eq!(1, observer.loaded);
        assert_eq!(
            vec![UnloadedExtensionReason::Disable],
            observer.unloaded_reasons
        );
        assert_eq!(vec![true, false], observer.installed_updates);
    }

    #[test]
    fn unloaded_reasons_keep_their_order() {
        assert_eq!(UnloadedExtensionReason::Undefined as usize, 0);
        assert_ne!(
            UnloadedExtensionReason::Update,
            UnloadedExtensionReason::Uninstall
        );
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/installer.{h,cc}`.
//!
//! `OnDeviceTranslationInstaller` is an interface. The singleton is kept per
//! thread: [`register_instance`] and [`unregister_instance`] stand in for the
//! constructor and destructor of the C++ classes, and [`get_instance`] for
//! `GetInstance()`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use crate::on_device_translation_language_pack::{LanguagePackKey, LanguagePackKeySet};

/// `InstallError`: why the TranslateKit library or a language pack could not be
/// installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InstallError {
    /// The download or the install failed.
    Failed,
    /// There is not enough free disk space for the download.
    NotEnoughDiskSpace,
    /// The device is offline, so the download did not start.
    Offline,
    /// Data Saver is enabled, so the download did not start.
    DataSaverEnabled,
    /// The connection is metered and metered downloads are blocked.
    MeteredConnectionBlocked,
}

/// `OnDeviceTranslationInstaller::Observer`.
pub trait InstallerObserver {
    /// Called when a language pack has been installed.
    fn on_language_pack_installed(&self, lang_pack: LanguagePackKey);
    /// Called when the installation of a language pack has changed.
    fn on_language_pack_installation_changed(&self, lang_pack: LanguagePackKey);
    /// Called when the installation has changed.
    fn on_installation_changed(&self);
    /// Called when the installation progress of a language pack changes.
    /// `progress` is an integer percentage from 0 to 100.
    fn on_language_pack_progress(&self, _lang_pack: LanguagePackKey, _progress: i32) {}
    /// Called when an install of the TranslateKit library that `init()`
    /// started failed. A later `init()` call retries the install.
    fn on_library_install_failed(&self, _error: InstallError) {}
    /// Called when a download of a language pack that `install_language_pack()`
    /// started failed. A never-installed pack whose download fails is
    /// unregistered, and pre-download rejections (such as `Offline`) leave an
    /// unregistered pack unregistered. A later `install_language_pack()` call
    /// retries the download.
    fn on_language_pack_install_failed(
        &self,
        _language_pack: LanguagePackKey,
        _error: InstallError,
    ) {
    }
}

/// `OnDeviceTranslationInstaller`: the interface of the installer of the
/// TranslateKit library and the language packs.
///
/// The installer supports registered language packs as well as installed
/// ones. A pack can be registered for installation, which can take longer,
/// so a registered pack is not necessarily installed yet.
pub trait OnDeviceTranslationInstaller {
    /// Whether the TranslateKit library can be installed and run on this device.
    /// If not, translation is unavailable.
    fn is_supported(&self) -> bool;

    /// Whether the on-device translation has completed initialization.
    fn is_init(&self) -> bool;

    /// Runs `callback` once `is_supported()` and `is_init()` reflect the
    /// resolved library state. Some platforms find this out asynchronously the
    /// first time. The default runs the callback at once.
    fn load_library_state(&self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    /// The set of registered language packs.
    fn registered_language_packs(&self) -> LanguagePackKeySet;

    /// The set of installed language packs.
    fn installed_language_packs(&self) -> LanguagePackKeySet;

    /// The library installation path.
    fn get_library_path(&self) -> PathBuf;

    /// The installation directory of a language pack.
    fn get_language_pack_path(&self, language_pack: LanguagePackKey) -> PathBuf;

    /// Starts the initialization. When it is finished, `on_ready_callback` is
    /// called once. It may be absent.
    fn init(&self, on_ready_callback: Option<Rc<dyn Fn()>>);

    /// Starts the installation of a language pack.
    fn install_language_pack(&self, language_pack: LanguagePackKey);

    /// Starts the uninstallation of a language pack.
    fn uninstall_language_pack(&self, language_pack: LanguagePackKey);

    /// Checks whether starting the requested downloads is currently blocked by
    /// Data Saver, the metered-connection policy, or low disk space. Runs
    /// `callback` with `Some(DataSaverEnabled)`, `Some(MeteredConnectionBlocked)`,
    /// `Some(NotEnoughDiskSpace)`, or `None` when the downloads are eligible.
    /// It never gives `Failed` or `Offline`.
    fn check_download_eligibility(
        &self,
        needs_library: bool,
        needs_language_packs: bool,
        callback: Box<dyn FnOnce(Option<InstallError>)>,
    );

    /// Subscribes a new observer to be notified of events.
    fn add_observer(&self, observer: &Rc<dyn InstallerObserver>);

    /// Unsubscribes an observer.
    fn remove_observer(&self, observer: &Rc<dyn InstallerObserver>);
}

thread_local! {
    /// `g_instance`: the singleton of this thread. It is held weakly, so that a
    /// dropped installer is not kept alive.
    static G_INSTANCE: RefCell<Option<Weak<dyn OnDeviceTranslationInstaller>>> =
        const { RefCell::new(None) };
}

/// The constructor of `OnDeviceTranslationInstaller`: makes `instance` the
/// singleton of this thread.
///
/// # Panics
///
/// Panics if another instance is alive and `is_test` is false: the C++ code
/// allows the singleton to be replaced only in tests (`CHECK_IS_TEST()`).
pub fn register_instance(instance: &Rc<dyn OnDeviceTranslationInstaller>, is_test: bool) {
    G_INSTANCE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot
            .as_ref()
            .is_some_and(|previous| previous.strong_count() > 0)
        {
            assert!(
                is_test,
                "the OnDeviceTranslationInstaller singleton can only be replaced in tests"
            );
        }
        *slot = Some(Rc::downgrade(instance));
    });
}

/// The destructor of `OnDeviceTranslationInstaller`: if `instance` is the
/// singleton of this thread, there is no singleton after this call.
pub fn unregister_instance(instance: &Rc<dyn OnDeviceTranslationInstaller>) {
    G_INSTANCE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let is_current = slot
            .as_ref()
            .is_some_and(|current| std::ptr::addr_eq(current.as_ptr(), Rc::as_ptr(instance)));
        if is_current {
            *slot = None;
        }
    });
}

/// `OnDeviceTranslationInstaller::GetInstance()`: the singleton of this thread,
/// if there is one.
pub fn get_instance() -> Option<Rc<dyn OnDeviceTranslationInstaller>> {
    G_INSTANCE.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade))
}

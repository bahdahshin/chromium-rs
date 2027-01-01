// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/system_web_apps/types/system_web_app_delegate.h`
//! and `.cc`: the configuration of a System Web App, and the default values of
//! its options.
//!
//! The C++ class has a pure virtual method, `GetWebAppInfo()`, so it is a
//! trait here: [`SystemWebAppDelegate`]. The fields that the C++ keeps in the
//! base class are [`SystemWebAppDelegateData`], which the trait gives back.
//! The methods that the C++ base class defines in this file have default
//! bodies in the trait.
//!
//! The tab context menu command and the background task info are the types of
//! their own crates. Types that are not ported in any crate are associated
//! types of the trait, so that this file does not invent them: the web app
//! install info, the launch parameters, the browser delegate, the web app
//! provider and the profile. A class that implements the trait names them.

// `Origin` keeps a cache of its nonce in a `Cell`, which its `Ord` and `Eq` do
// not read. A map keyed by it is the C++ `std::map<url::Origin, ...>`.
#![allow(clippy::mutable_key_type)]

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s30::system_web_app_type::SystemWebAppType;
use chromeos_ash_s38::system_web_app_background_task_info::SystemWebAppBackgroundTaskInfo;
use components_reporting_s1::tab_context_menu_command::TabContextMenuCommand;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `OriginTrialsMap`: the enabled origin trial names of each origin.
pub type OriginTrialsMap = BTreeMap<Origin, Vec<String>>;

/// `GetOrigin(url)`: the origin of a `chrome://` or `chrome-untrusted://` URL.
///
/// The C++ DCHECKs that the URL is valid and that the origin is not opaque.
/// Here those checks are `debug_assert!`s.
pub fn get_origin(url: &str) -> Origin {
    let gurl = url_parse_s1::gurl(url);
    debug_assert!(gurl.is_valid());
    let origin = Origin::create(&Url::default(), &gurl);
    debug_assert!(!origin.opaque());
    origin
}

/// The fields of `SystemWebAppDelegate` that the base class keeps.
///
/// The profile is not owned, as in C++: it is a `Weak` here, and
/// [`Self::profile`] is `None` once the profile is gone.
#[derive(Debug)]
pub struct SystemWebAppDelegateData<P: ?Sized> {
    /// `type_`.
    type_: SystemWebAppType,
    /// `internal_name_`.
    internal_name: String,
    /// `install_url_`.
    install_url: GURL,
    /// `profile_`.
    profile: Option<Weak<P>>,
    /// `origin_trials_map_`.
    origin_trials_map: OriginTrialsMap,
}

impl<P: ?Sized> SystemWebAppDelegateData<P> {
    /// The constructor. The C++ default for `origin_trials_map` is an empty
    /// map, which the caller passes as `OriginTrialsMap::new()`.
    pub fn new(
        type_: SystemWebAppType,
        internal_name: &str,
        install_url: GURL,
        profile: Option<Weak<P>>,
        origin_trials_map: OriginTrialsMap,
    ) -> Self {
        Self {
            type_,
            internal_name: internal_name.to_string(),
            install_url,
            profile,
            origin_trials_map,
        }
    }

    /// `profile()`: the profile, while it exists.
    pub fn profile(&self) -> Option<Rc<P>> {
        self.profile.as_ref()?.upgrade()
    }
}

/// `SystemWebAppDelegate`: the configuration of a System Web App.
pub trait SystemWebAppDelegate {
    /// The profile that the app belongs to.
    type Profile: ?Sized;
    /// `web_app::WebAppInstallInfo`: returned by [`Self::get_web_app_info`].
    type WebAppInstallInfo;
    /// `apps::AppLaunchParams`.
    type AppLaunchParams;
    /// `BrowserDelegate`.
    type BrowserDelegate: ?Sized;
    /// `web_app::WebAppProvider`.
    type WebAppProvider: ?Sized;

    /// The fields of the base class.
    fn data(&self) -> &SystemWebAppDelegateData<Self::Profile>;

    /// `GetType()`.
    fn get_type(&self) -> SystemWebAppType {
        self.data().type_
    }

    /// `GetInternalName()`: a PascalCase name for metrics and tests.
    fn get_internal_name(&self) -> &str {
        &self.data().internal_name
    }

    /// `GetInstallUrl()`: the URL that the System App is installed from.
    fn get_install_url(&self) -> &GURL {
        &self.data().install_url
    }

    /// `GetEnabledOriginTrials()`.
    fn get_enabled_origin_trials(&self) -> &OriginTrialsMap {
        &self.data().origin_trials_map
    }

    /// `profile()`.
    fn profile(&self) -> Option<Rc<Self::Profile>> {
        self.data().profile()
    }

    /// `GetWebAppInfo()`: the install info, to complete the installation.
    fn get_web_app_info(&self) -> Box<Self::WebAppInstallInfo>;

    /// `ShouldForceReinstall()`.
    fn should_force_reinstall(&self) -> bool {
        false
    }

    /// `GetAppIdsToUninstallAndReplace()`.
    fn get_app_ids_to_uninstall_and_replace(&self) -> Vec<String> {
        Vec::new()
    }

    /// `GetMinimumWindowSize()`: empty when the app has no minimum.
    fn get_minimum_window_size(&self) -> Size {
        Size::default()
    }

    /// `GetWindowForLaunch(profile, url)`: the existing app window that a launch
    /// of `url` reuses, or `None` for a new window. The C++ definition is in
    /// `chrome/browser/ui/ash/system_web_apps/system_web_app_delegate_ui_impl.cc`,
    /// outside this slice, so this method has no default body. The browser
    /// keeps the window alive; the `Rc` is a handle to it.
    fn get_window_for_launch(
        &self,
        profile: Option<&Self::Profile>,
        url: &GURL,
    ) -> Option<Rc<Self::BrowserDelegate>>;

    /// `ShouldShowNewWindowMenuOption()`.
    fn should_show_new_window_menu_option(&self) -> bool {
        false
    }

    /// `GetLaunchDirectory(params)`: empty when there is none.
    fn get_launch_directory(&self, _params: &Self::AppLaunchParams) -> PathBuf {
        PathBuf::new()
    }

    /// `GetAdditionalSearchTerms()`: resource ids.
    fn get_additional_search_terms(&self) -> Vec<i32> {
        Vec::new()
    }

    /// `ShouldShowInLauncher()`.
    fn should_show_in_launcher(&self) -> bool {
        true
    }

    /// `ShouldShowInSearchAndShelf()`.
    fn should_show_in_search_and_shelf(&self) -> bool {
        true
    }

    /// `ShouldCaptureNavigations()`.
    fn should_capture_navigations(&self) -> bool {
        false
    }

    /// `ShouldAllowResize()`.
    fn should_allow_resize(&self) -> bool {
        true
    }

    /// `ShouldAllowMaximize()`.
    fn should_allow_maximize(&self) -> bool {
        true
    }

    /// `ShouldAllowFullscreen()`.
    fn should_allow_fullscreen(&self) -> bool {
        true
    }

    /// `ShouldHaveTabStrip()`.
    fn should_have_tab_strip(&self) -> bool {
        false
    }

    /// `ShouldHideNewTabButton()`.
    fn should_hide_new_tab_button(&self) -> bool {
        false
    }

    /// `ShouldHaveExtensionsContainerInToolbar()`.
    fn should_have_extensions_container_in_toolbar(&self) -> bool {
        false
    }

    /// `ShouldHaveReloadButtonInMinimalUi()`.
    fn should_have_reload_button_in_minimal_ui(&self) -> bool {
        true
    }

    /// `ShouldAllowScriptsToCloseWindows()`.
    fn should_allow_scripts_to_close_windows(&self) -> bool {
        false
    }

    /// `ShouldHandleFileOpenIntents()`: the same as
    /// [`Self::should_show_in_launcher`].
    fn should_handle_file_open_intents(&self) -> bool {
        self.should_show_in_launcher()
    }

    /// `GetTimerInfo()`: the background task, if there is one.
    fn get_timer_info(&self) -> Option<SystemWebAppBackgroundTaskInfo> {
        None
    }

    /// `IsAppEnabled()`.
    fn is_app_enabled(&self) -> bool {
        true
    }

    /// `GetDefaultBounds(browser)`: empty bounds.
    fn get_default_bounds(&self, _browser: Option<&Self::BrowserDelegate>) -> Rect {
        Rect::default()
    }

    /// `GetAllowedTabMenuCommands()`: `None` when the standard web app tab menu
    /// is built.
    fn get_allowed_tab_menu_commands(&self) -> Option<HashSet<TabContextMenuCommand>> {
        None
    }

    /// `ShouldShowTabContextMenuShortcut(profile, command)`.
    fn should_show_tab_context_menu_shortcut(
        &self,
        _profile: Option<&Self::Profile>,
        _command: TabContextMenuCommand,
    ) -> bool {
        true
    }

    /// `ShouldRestoreOverrideUrl()`.
    fn should_restore_override_url(&self) -> bool {
        false
    }

    /// `LaunchAndNavigateSystemWebApp(profile, provider, url, params)`: launches
    /// the app and returns its window, or `None` when the launch was aborted.
    /// The C++ definition is in
    /// `chrome/browser/ui/ash/system_web_apps/system_web_app_delegate_ui_impl.cc`,
    /// outside this slice, so this method has no default body.
    fn launch_and_navigate_system_web_app(
        &self,
        profile: Option<&Self::Profile>,
        provider: Option<&Self::WebAppProvider>,
        url: &GURL,
        params: &Self::AppLaunchParams,
    ) -> Option<Rc<Self::BrowserDelegate>>;

    /// `IsUrlInSystemAppScope(url)`.
    fn is_url_in_system_app_scope(&self, _url: &GURL) -> bool {
        false
    }

    /// `UseSystemThemeColor()`.
    fn use_system_theme_color(&self) -> bool {
        true
    }

    /// `ShouldPinTab(url)`.
    fn should_pin_tab(&self, _url: GURL) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A profile for the tests.
    struct FakeProfile;

    /// A minimal install info, for the tests.
    #[derive(Debug, Default)]
    struct FakeInstallInfo;

    /// A delegate that keeps only the base class fields and the defaults.
    struct DefaultDelegate {
        data: SystemWebAppDelegateData<FakeProfile>,
    }

    impl SystemWebAppDelegate for DefaultDelegate {
        type Profile = FakeProfile;
        type WebAppInstallInfo = FakeInstallInfo;
        type AppLaunchParams = ();
        type BrowserDelegate = RefCell<()>;
        type WebAppProvider = ();

        fn data(&self) -> &SystemWebAppDelegateData<FakeProfile> {
            &self.data
        }

        fn get_web_app_info(&self) -> Box<FakeInstallInfo> {
            Box::new(FakeInstallInfo)
        }

        fn get_window_for_launch(
            &self,
            _profile: Option<&FakeProfile>,
            _url: &GURL,
        ) -> Option<Rc<RefCell<()>>> {
            None
        }

        fn launch_and_navigate_system_web_app(
            &self,
            _profile: Option<&FakeProfile>,
            _provider: Option<&()>,
            _url: &GURL,
            _params: &(),
        ) -> Option<Rc<RefCell<()>>> {
            None
        }
    }

    /// The delegate holds the profile weakly, as the C++ holds a raw pointer.
    fn make_delegate(profile: &Rc<FakeProfile>) -> DefaultDelegate {
        let install_url = url_parse_s1::gurl("chrome://sample/");
        DefaultDelegate {
            data: SystemWebAppDelegateData::new(
                SystemWebAppType::Sample,
                "Sample",
                install_url,
                Some(Rc::downgrade(profile)),
                OriginTrialsMap::new(),
            ),
        }
    }

    #[test]
    fn base_fields_are_given_back() {
        let profile = Rc::new(FakeProfile);
        let delegate = make_delegate(&profile);
        assert!(delegate.profile().is_some());
        assert_eq!(SystemWebAppType::Sample, delegate.get_type());
        assert_eq!("Sample", delegate.get_internal_name());
        assert_eq!(
            url_parse_s1::gurl("chrome://sample/").spec(),
            delegate.get_install_url().spec()
        );
        assert!(delegate.get_enabled_origin_trials().is_empty());
    }

    #[test]
    fn profile_is_not_kept_alive() {
        let profile = Rc::new(FakeProfile);
        let delegate = make_delegate(&profile);
        assert!(delegate.profile().is_some());
        drop(profile);
        assert!(delegate.profile().is_none());
    }

    #[test]
    fn default_options_match_the_cpp_defaults() {
        let profile = Rc::new(FakeProfile);
        let delegate = make_delegate(&profile);
        assert!(!delegate.should_force_reinstall());
        assert!(delegate.get_app_ids_to_uninstall_and_replace().is_empty());
        assert_eq!(Size::default(), delegate.get_minimum_window_size());
        assert!(!delegate.should_show_new_window_menu_option());
        assert!(delegate.get_additional_search_terms().is_empty());
        assert!(delegate.should_show_in_launcher());
        assert!(delegate.should_show_in_search_and_shelf());
        assert!(!delegate.should_capture_navigations());
        assert!(delegate.should_allow_resize());
        assert!(delegate.should_allow_maximize());
        assert!(delegate.should_allow_fullscreen());
        assert!(!delegate.should_have_tab_strip());
        assert!(!delegate.should_hide_new_tab_button());
        assert!(!delegate.should_have_extensions_container_in_toolbar());
        assert!(delegate.should_have_reload_button_in_minimal_ui());
        assert!(!delegate.should_allow_scripts_to_close_windows());
        assert!(delegate.should_handle_file_open_intents());
        assert!(delegate.get_timer_info().is_none());
        assert!(delegate.is_app_enabled());
        assert_eq!(Rect::default(), delegate.get_default_bounds(None));
        assert!(delegate.get_allowed_tab_menu_commands().is_none());
        assert!(delegate
            .should_show_tab_context_menu_shortcut(None, TabContextMenuCommand::CommandReload));
        assert!(!delegate.should_restore_override_url());
        assert!(!delegate.is_url_in_system_app_scope(&url_parse_s1::gurl("chrome://x/")));
        assert!(delegate.use_system_theme_color());
        assert!(!delegate.should_pin_tab(url_parse_s1::gurl("chrome://x/")));
    }

    #[test]
    fn should_handle_file_open_intents_follows_the_launcher() {
        struct Hidden(DefaultDelegate);
        impl SystemWebAppDelegate for Hidden {
            type Profile = FakeProfile;
            type WebAppInstallInfo = FakeInstallInfo;
            type AppLaunchParams = ();
            type BrowserDelegate = RefCell<()>;
            type WebAppProvider = ();

            fn data(&self) -> &SystemWebAppDelegateData<FakeProfile> {
                &self.0.data
            }

            fn get_web_app_info(&self) -> Box<FakeInstallInfo> {
                Box::new(FakeInstallInfo)
            }

            fn get_window_for_launch(
                &self,
                _profile: Option<&FakeProfile>,
                _url: &GURL,
            ) -> Option<Rc<RefCell<()>>> {
                None
            }

            fn launch_and_navigate_system_web_app(
                &self,
                _profile: Option<&FakeProfile>,
                _provider: Option<&()>,
                _url: &GURL,
                _params: &(),
            ) -> Option<Rc<RefCell<()>>> {
                None
            }

            fn should_show_in_launcher(&self) -> bool {
                false
            }
        }
        let profile = Rc::new(FakeProfile);
        let hidden = Hidden(make_delegate(&profile));
        assert!(!hidden.should_handle_file_open_intents());
    }

    #[test]
    fn launch_methods_are_the_implementation_of_the_delegate() {
        let profile = Rc::new(FakeProfile);
        let delegate = make_delegate(&profile);
        // The test delegate has no window to reuse and launches nothing.
        assert!(delegate
            .get_window_for_launch(None, &url_parse_s1::gurl("chrome://x/"))
            .is_none());
        assert!(delegate
            .launch_and_navigate_system_web_app(None, None, &url_parse_s1::gurl("chrome://x/"), &())
            .is_none());
    }

    /// `chrome://` is a standard scheme only once the browser registers it, so
    /// the test uses `https://`, which is standard in every build.
    #[test]
    fn get_origin_of_a_standard_url() {
        let origin = get_origin("https://sample-web-app.example/");
        assert!(!origin.opaque());
        assert_eq!(
            origin,
            get_origin("https://sample-web-app.example/index.html")
        );
    }
}

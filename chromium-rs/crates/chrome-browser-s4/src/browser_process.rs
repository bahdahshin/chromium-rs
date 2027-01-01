// Copyright 2009 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/browser_process.{h,cc}`: the [`BrowserProcess`]
//! interface and the global that holds the running browser process.
//!
//! The C++ class is an interface with pure virtual accessors. Each accessor
//! returns an object of another class that is not in any slice, so it returns
//! `&dyn Any` (or `Option<&dyn Any>` where the C++ may return null). A caller
//! that knows the concrete type downcasts it with `downcast_ref`.
//!
//! The accessors of the C++ class come in two sets that exclude each other:
//! the ones for `BUILDFLAG(IS_CHROMEOS)` and the ones for `BUILDFLAG(IS_LINUX)`.
//! Both sets are in this trait. An implementation on one system returns `None`
//! for the accessors of the other. The `BUILDFLAG(ENABLE_BACKGROUND_MODE)` and
//! `BUILDFLAG(SAFE_BROWSING_AVAILABLE)` accessors are in the trait, which is
//! the desktop build.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// `BrowserProcess`: the services of the browser process. Any accessor that
/// the C++ says may return null returns `None` here.
///
/// The C++ `GetApplicationLocale` returns a reference. Here it returns a copy,
/// because the locale can be set through `&self`.
pub trait BrowserProcess {
    /// `GetUnownedUserDataHost`. The C++ has a const and a non-const overload,
    /// which are one method here.
    fn get_unowned_user_data_host(&self) -> &dyn Any;

    /// `EndSession`: called when the user is logging out or shutting down,
    /// before the normal shutdown. Saves the state that must be saved.
    fn end_session(&self);

    /// `GetMetricsServicesManager`. May return `None` during shutdown.
    fn get_metrics_services_manager(&self) -> Option<&dyn Any>;

    /// `GetOriginTrialsSettingsStorage`, which is constructed if needed.
    fn get_origin_trials_settings_storage(&self) -> Option<&dyn Any>;

    /// `metrics_service`. May return `None`.
    fn metrics_service(&self) -> Option<&dyn Any>;

    /// `profile_manager`. May return `None`.
    fn profile_manager(&self) -> Option<&dyn Any>;

    /// `local_state`. May return `None`.
    fn local_state(&self) -> Option<&dyn Any>;

    /// `shared_url_loader_factory`. May return `None`.
    fn shared_url_loader_factory(&self) -> Option<Rc<dyn Any>>;

    /// `active_primary_accounts_metrics_recorder`. May return `None`.
    fn active_primary_accounts_metrics_recorder(&self) -> Option<&dyn Any>;

    /// `variations_service`. May return `None`.
    fn variations_service(&self) -> Option<&dyn Any>;

    /// `platform_part`. May return `None`.
    fn platform_part(&self) -> Option<&dyn Any>;

    /// `notification_ui_manager`: the manager for desktop notifications, which
    /// is being replaced by `notification_platform_bridge` and the notification
    /// display service. May return `None`.
    fn notification_ui_manager(&self) -> Option<&dyn Any>;

    /// `notification_platform_bridge`. May return `None`.
    fn notification_platform_bridge(&self) -> Option<&dyn Any>;

    /// `system_network_context_manager`: owns the `NetworkContext` of the
    /// system. May return `None`.
    fn system_network_context_manager(&self) -> Option<&dyn Any>;

    /// `network_quality_tracker`, for subscribing to network quality changes.
    /// May return `None`.
    fn network_quality_tracker(&self) -> Option<&dyn Any>;

    /// `browser_policy_connector`: starts and manages the policy system. May
    /// return `None`.
    fn browser_policy_connector(&self) -> Option<&dyn Any>;

    /// `policy_service`: the interface for policy information. May return
    /// `None`.
    fn policy_service(&self) -> Option<&dyn Any>;

    /// `icon_manager`. May return `None`.
    fn icon_manager(&self) -> Option<&dyn Any>;

    /// `gpu_mode_manager`. May return `None`.
    fn gpu_mode_manager(&self) -> Option<&dyn Any>;

    /// `CreateDevToolsProtocolHandler`.
    fn create_dev_tools_protocol_handler(&self);

    /// `CreateDevToolsAutoOpener`.
    fn create_dev_tools_auto_opener(&self);

    /// `IsShuttingDown`.
    fn is_shutting_down(&self) -> bool;

    /// `print_job_manager`. May return `None`.
    fn print_job_manager(&self) -> Option<&dyn Any>;

    /// `print_preview_dialog_controller`. May return `None`.
    fn print_preview_dialog_controller(&self) -> Option<&dyn Any>;

    /// `background_printing_manager`. May return `None`.
    fn background_printing_manager(&self) -> Option<&dyn Any>;

    /// `device_parental_controls`: independent of the profile. A platform that
    /// does not support device parental controls returns a no-op stub.
    fn device_parental_controls(&self) -> &dyn Any;

    /// `intranet_redirect_detector`. May return `None`.
    fn intranet_redirect_detector(&self) -> Option<&dyn Any>;

    /// `GetApplicationLocale`: the IETF language tag (BCP 47) of the locale.
    /// DEPRECATED: use `GetFeatures()->application_locale_storage()->GetTag()`.
    fn get_application_locale(&self) -> String;

    /// `SetApplicationLocale`. Only updates the places where the locale is
    /// stored. It does not reload resources or refresh the UI.
    /// DEPRECATED: use `GetFeatures()->application_locale_storage()->SetTag()`.
    fn set_application_locale(&self, actual_locale: &str);

    /// `download_status_updater`. May return `None`.
    fn download_status_updater(&self) -> Option<&dyn Any>;

    /// `download_request_limiter`. May return `None`.
    fn download_request_limiter(&self) -> Option<&dyn Any>;

    /// `background_mode_manager`: the object that manages background
    /// applications. May return `None`.
    fn background_mode_manager(&self) -> Option<&dyn Any>;

    /// `set_background_mode_manager_for_test`.
    fn set_background_mode_manager_for_test(&self, manager: Box<dyn Any>);

    /// `status_tray`: the API for status icons in the system tray. Returns
    /// `None` where status icons are not supported.
    fn status_tray(&self) -> Option<&dyn Any>;

    /// `safe_browsing_service`. May return `None`.
    fn safe_browsing_service(&self) -> Option<&dyn Any>;

    /// `subresource_filter_ruleset_service`: versioned storage for the rules
    /// of the Safe Browsing subresource filter. May return `None`.
    fn subresource_filter_ruleset_service(&self) -> Option<&dyn Any>;

    /// `startup_data`: the objects created before the full browser starts.
    /// May return `None`.
    fn startup_data(&self) -> Option<&dyn Any>;

    /// `StartAutoupdateTimer`: on `BUILDFLAG(IS_WIN) || BUILDFLAG(IS_LINUX)`.
    /// Starts a timer that restarts a persistent browser when an update is
    /// available. Not on ChromeOS, where an implementation does nothing.
    fn start_autoupdate_timer(&self);

    /// `activity_reporter`: on every system except ChromeOS. Returns `None` on
    /// ChromeOS.
    fn activity_reporter(&self) -> Option<&dyn Any>;

    /// `component_updater`. May return `None`.
    fn component_updater(&self) -> Option<&dyn Any>;

    /// `media_file_system_registry`: on `BUILDFLAG(IS_CHROMEOS)` only. Returns
    /// `None` on Linux.
    fn media_file_system_registry(&self) -> Option<&dyn Any>;

    /// `webrtc_log_uploader`. May return `None`.
    fn webrtc_log_uploader(&self) -> Option<&dyn Any>;

    /// `network_time_tracker`. May return `None`.
    fn network_time_tracker(&self) -> Option<&dyn Any>;

    /// `gcm_driver`: on every system except Android. Avoid it; prefer
    /// `GCMProfileServiceFactory`. May return `None`.
    fn gcm_driver(&self) -> Option<&dyn Any>;

    /// `GetTabManager`: the tab manager. Returns `None` where it is not
    /// supported.
    fn get_tab_manager(&self) -> Option<&dyn Any>;

    /// `resource_coordinator_parts`. May return `None`.
    fn resource_coordinator_parts(&self) -> Option<&dyn Any>;

    /// `serial_policy_allowed_ports`: the serial port permissions configured
    /// through policy. May return `None`.
    fn serial_policy_allowed_ports(&self) -> Option<&dyn Any>;

    /// `hid_system_tray_icon`: on every system except Android. May return
    /// `None`.
    fn hid_system_tray_icon(&self) -> Option<&dyn Any>;

    /// `set_hid_system_tray_icon_for_test`.
    fn set_hid_system_tray_icon_for_test(&self, icon: Box<dyn Any>);

    /// `usb_system_tray_icon`: on every system except Android. May return
    /// `None`.
    fn usb_system_tray_icon(&self) -> Option<&dyn Any>;

    /// `set_usb_system_tray_icon_for_test`.
    fn set_usb_system_tray_icon_for_test(&self, icon: Box<dyn Any>);

    /// `speech_recognition_small_expert_model_installer`: on every system
    /// except Android. May return `None`.
    fn speech_recognition_small_expert_model_installer(&self) -> Option<&dyn Any>;

    /// `os_crypt_async`: the browser's OSCryptAsync, for data encryption. May
    /// return `None`.
    fn os_crypt_async(&self) -> Option<&dyn Any>;

    /// `set_additional_os_crypt_async_provider_for_test`. Only called once,
    /// during startup.
    fn set_additional_os_crypt_async_provider_for_test(
        &self,
        precedence: usize,
        provider: Box<dyn Any>,
    );

    /// `GetBuildState`. May return `None`.
    fn get_build_state(&self) -> Option<&dyn Any>;

    /// `GetFeatures`: the feature controllers of this browser process. May
    /// return `None`.
    fn get_features(&self) -> Option<&dyn Any>;
}

thread_local! {
    /// `g_browser_process`: the browser process of this thread, or `None`
    /// (`nullptr` in C++). The C++ global is a plain pointer; this one is per
    /// thread, which is where the browser process runs.
    static G_BROWSER_PROCESS: RefCell<Option<Rc<dyn BrowserProcess>>> = const { RefCell::new(None) };
}

/// Returns `g_browser_process` of this thread.
pub fn g_browser_process() -> Option<Rc<dyn BrowserProcess>> {
    G_BROWSER_PROCESS.with(|process| process.borrow().clone())
}

/// Sets `g_browser_process` of this thread, and returns the previous value.
pub fn set_g_browser_process(
    process: Option<Rc<dyn BrowserProcess>>,
) -> Option<Rc<dyn BrowserProcess>> {
    G_BROWSER_PROCESS.with(|global| global.replace(process))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NullProcess;

    impl BrowserProcess for NullProcess {
        fn get_unowned_user_data_host(&self) -> &dyn Any {
            &()
        }
        fn end_session(&self) {}
        fn get_metrics_services_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn get_origin_trials_settings_storage(&self) -> Option<&dyn Any> {
            None
        }
        fn metrics_service(&self) -> Option<&dyn Any> {
            None
        }
        fn profile_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn local_state(&self) -> Option<&dyn Any> {
            None
        }
        fn shared_url_loader_factory(&self) -> Option<Rc<dyn Any>> {
            None
        }
        fn active_primary_accounts_metrics_recorder(&self) -> Option<&dyn Any> {
            None
        }
        fn variations_service(&self) -> Option<&dyn Any> {
            None
        }
        fn platform_part(&self) -> Option<&dyn Any> {
            None
        }
        fn notification_ui_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn notification_platform_bridge(&self) -> Option<&dyn Any> {
            None
        }
        fn system_network_context_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn network_quality_tracker(&self) -> Option<&dyn Any> {
            None
        }
        fn browser_policy_connector(&self) -> Option<&dyn Any> {
            None
        }
        fn policy_service(&self) -> Option<&dyn Any> {
            None
        }
        fn icon_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn gpu_mode_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn create_dev_tools_protocol_handler(&self) {}
        fn create_dev_tools_auto_opener(&self) {}
        fn is_shutting_down(&self) -> bool {
            false
        }
        fn print_job_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn print_preview_dialog_controller(&self) -> Option<&dyn Any> {
            None
        }
        fn background_printing_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn device_parental_controls(&self) -> &dyn Any {
            &()
        }
        fn intranet_redirect_detector(&self) -> Option<&dyn Any> {
            None
        }
        fn get_application_locale(&self) -> String {
            String::new()
        }
        fn set_application_locale(&self, _actual_locale: &str) {}
        fn download_status_updater(&self) -> Option<&dyn Any> {
            None
        }
        fn download_request_limiter(&self) -> Option<&dyn Any> {
            None
        }
        fn background_mode_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn set_background_mode_manager_for_test(&self, _manager: Box<dyn Any>) {}
        fn status_tray(&self) -> Option<&dyn Any> {
            None
        }
        fn safe_browsing_service(&self) -> Option<&dyn Any> {
            None
        }
        fn subresource_filter_ruleset_service(&self) -> Option<&dyn Any> {
            None
        }
        fn startup_data(&self) -> Option<&dyn Any> {
            None
        }
        fn start_autoupdate_timer(&self) {}
        fn activity_reporter(&self) -> Option<&dyn Any> {
            None
        }
        fn component_updater(&self) -> Option<&dyn Any> {
            None
        }
        fn media_file_system_registry(&self) -> Option<&dyn Any> {
            None
        }
        fn webrtc_log_uploader(&self) -> Option<&dyn Any> {
            None
        }
        fn network_time_tracker(&self) -> Option<&dyn Any> {
            None
        }
        fn gcm_driver(&self) -> Option<&dyn Any> {
            None
        }
        fn get_tab_manager(&self) -> Option<&dyn Any> {
            None
        }
        fn resource_coordinator_parts(&self) -> Option<&dyn Any> {
            None
        }
        fn serial_policy_allowed_ports(&self) -> Option<&dyn Any> {
            None
        }
        fn hid_system_tray_icon(&self) -> Option<&dyn Any> {
            None
        }
        fn set_hid_system_tray_icon_for_test(&self, _icon: Box<dyn Any>) {}
        fn usb_system_tray_icon(&self) -> Option<&dyn Any> {
            None
        }
        fn set_usb_system_tray_icon_for_test(&self, _icon: Box<dyn Any>) {}
        fn speech_recognition_small_expert_model_installer(&self) -> Option<&dyn Any> {
            None
        }
        fn os_crypt_async(&self) -> Option<&dyn Any> {
            None
        }
        fn set_additional_os_crypt_async_provider_for_test(
            &self,
            _precedence: usize,
            _provider: Box<dyn Any>,
        ) {
        }
        fn get_build_state(&self) -> Option<&dyn Any> {
            None
        }
        fn get_features(&self) -> Option<&dyn Any> {
            None
        }
    }

    #[test]
    fn global_is_null_until_set() {
        assert!(g_browser_process().is_none());
        let previous = set_g_browser_process(Some(Rc::new(NullProcess)));
        assert!(previous.is_none());
        assert!(g_browser_process().is_some());
        let previous = set_g_browser_process(None);
        assert!(previous.is_some());
        assert!(g_browser_process().is_none());
    }

    #[test]
    fn accessors_can_report_null() {
        let process = NullProcess;
        assert!(process.metrics_service().is_none());
        assert!(process.profile_manager().is_none());
        assert!(process.shared_url_loader_factory().is_none());
        assert!(!process.is_shutting_down());
        assert_eq!(process.get_application_locale(), "");
    }
}

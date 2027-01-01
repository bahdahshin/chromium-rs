// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/login_wizard.h`.
//!
//! The header declares two functions, and their bodies are not in this
//! slice. The Rust form is a trait, [`LoginWizard`], with the two functions as
//! methods. The objects that the C++ takes as pointers are associated types of
//! [`LoginWizardTypes`], and they are passed as references in
//! [`WizardObjects`]. The C++ `scoped_refptr` arguments are `Rc` values, passed
//! as their associated types.
//!
//! The objects keep their state in the C++ way, so every one is passed by a
//! shared reference, whether the C++ pointer is const or not.

use chrome_browser_s3::oobe_screen::OobeScreenId;

/// The types of the objects that the two functions take.
pub trait LoginWizardTypes {
    /// `PrefService*`.
    type LocalState: ?Sized;
    /// `::metrics::MetricsService*`.
    type MetricsService: ?Sized;
    /// `ApplicationLocaleStorage*`.
    type ApplicationLocaleStorage: ?Sized;
    /// `scoped_refptr<network::SharedURLLoaderFactory>`.
    type SharedUrlLoaderFactory: Clone;
    /// `policy::BrowserPolicyConnectorAsh*`.
    type BrowserPolicyConnectorAsh: ?Sized;
    /// `scoped_refptr<component_updater::ComponentManagerAsh>`.
    type ComponentManagerAsh: Clone;
    /// `policy::DeviceRestrictionScheduleController*`.
    type DeviceRestrictionScheduleController: ?Sized;
    /// `const user_manager::MultiUserSignInPolicyController*`.
    type MultiUserSignInPolicyController: ?Sized;
    /// `system::SystemClock*`.
    type SystemClock: ?Sized;
    /// `system::TimeZoneResolverManager*`.
    type TimeZoneResolverManager: ?Sized;
}

/// The objects that `ShowLoginWizard` and `SwitchWebUItoMojo` take, in the
/// order of their C++ parameters.
pub struct WizardObjects<'a, T: LoginWizardTypes + ?Sized> {
    /// `local_state`. Must be non-null and outlive the `LoginDisplayHost`.
    pub local_state: &'a T::LocalState,
    /// `metrics_service`. Must be non-null and outlive the host.
    pub metrics_service: &'a T::MetricsService,
    /// `application_locale_storage`. Must be non-null and outlive the host.
    pub application_locale_storage: &'a T::ApplicationLocaleStorage,
    /// `shared_url_loader_factory`. Must be non-null.
    pub shared_url_loader_factory: T::SharedUrlLoaderFactory,
    /// `browser_policy_connector_ash`. Must be non-null and outlive the host.
    pub browser_policy_connector_ash: &'a T::BrowserPolicyConnectorAsh,
    /// `component_manager_ash`. Must be non-null.
    pub component_manager_ash: T::ComponentManagerAsh,
    /// `device_restriction_schedule_controller`. Must be non-null and outlive
    /// the host.
    pub device_restriction_schedule_controller: &'a T::DeviceRestrictionScheduleController,
    /// `multi_user_sign_in_policy_controller`. Must be non-null and outlive the
    /// host.
    pub multi_user_sign_in_policy_controller: &'a T::MultiUserSignInPolicyController,
    /// `system_clock`. Must be non-null and outlive the host.
    pub system_clock: &'a T::SystemClock,
    /// `timezone_resolver_manager`. Must be non-null and outlive the host.
    pub timezone_resolver_manager: &'a T::TimeZoneResolverManager,
}

/// The two functions of `login_wizard.h`, as methods of the implementation.
pub trait LoginWizard: LoginWizardTypes {
    /// `ash::ShowLoginWizard`. Shows the Chrome OS out-of-box and login UI. The
    /// `LoginDisplayHost` may be created asynchronously, after a locale switch.
    fn show_login_wizard(&self, objects: WizardObjects<'_, Self>, first_screen: OobeScreenId);

    /// `ash::SwitchWebUItoMojo`. Shuts down the `LoginDisplayHostWebUI` and
    /// creates a `LoginDisplayHostMojo` instead. This may happen
    /// asynchronously, after a locale switch.
    fn switch_web_ui_to_mojo(&self, objects: WizardObjects<'_, Self>);
}

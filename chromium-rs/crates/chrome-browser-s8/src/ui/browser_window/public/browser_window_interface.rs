// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_window/public/browser_window_interface.h`.
//!
//! The header has no `.cc` in this slice. Its calls go to classes of other
//! slices (`Profile`, `BaseWindow`, `TabStripModel`, `TabInterface`,
//! `BrowserWindowFeatures`, `DesktopBrowserWindowCapabilities`,
//! `WebContentsModalDialogHost`), which are associated types of the trait.
//! The Linux side is ported, and the Android branches are left out.

use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
use components_feature_engagement_s1::session_id::SessionID;
use content_public_s2::page_navigator::PageNavigator;
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;
use url_parse_s1::GURL;

/// `BrowserWindowInterface::ClosingStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClosingStatus {
    Permitted,
    DeniedByUser,
    DeniedByPolicy,
    DeniedUnloadHandlersNeedTime,
}

/// `BrowserWindowInterface::Type`. `TYPE_CUSTOM_TAB` exists only on Android and
/// is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrowserWindowType {
    Normal,
    Popup,
    App,
    Devtools,
    AppPopup,
    Floating,
}

/// `BrowserWindowInterface::CreationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CreationStatus {
    Ok,
    ErrorShuttingDown,
    ErrorProfileUnsuitable,
    /// Only in the ChromeOS build of the C++ enum. The Linux build does not
    /// have it, and this enum keeps it in every build.
    ErrorLoadingKiosk,
}

/// `BrowserWindowInterface::BrowserDidCloseCallback`, as a shared callback.
pub type BrowserDidCloseCallback<B> = Rc<dyn Fn(&B)>;
/// `BrowserWindowInterface::BrowserCloseCancelledCallback`.
pub type BrowserCloseCancelledCallback<B> = Rc<dyn Fn(&B, ClosingStatus)>;
/// `BrowserWindowInterface::ActiveTabChangeCallback`.
pub type ActiveTabChangeCallback<B> = Rc<dyn Fn(&B)>;
/// `BrowserWindowInterface::DidBecomeActiveCallback`.
pub type DidBecomeActiveCallback<B> = Rc<dyn Fn(&B)>;
/// `BrowserWindowInterface::DidBecomeInactiveCallback`.
pub type DidBecomeInactiveCallback<B> = Rc<dyn Fn(&B)>;

/// `BrowserWindowInterface`: the interface of one browser window.
pub trait BrowserWindowInterface: PageNavigator {
    /// `ui::BaseWindow`.
    type Window: ?Sized;
    /// `Profile`.
    type Profile: ?Sized;
    /// `TabStripModel`.
    type TabStripModel: ?Sized;
    /// `tabs::TabInterface`.
    type TabInterface: ?Sized;
    /// `BrowserWindowFeatures`.
    type BrowserWindowFeatures: ?Sized;
    /// `DesktopBrowserWindowCapabilities`.
    type DesktopBrowserWindowCapabilities: ?Sized;
    /// `web_modal::WebContentsModalDialogHost`.
    type WebContentsModalDialogHost: ?Sized;

    /// `GetUnownedUserDataHost()`.
    fn get_unowned_user_data_host(&self) -> &UnownedUserDataHost;
    /// `GetUnownedUserDataHost()`, the non-const overload.
    fn get_unowned_user_data_host_mut(&mut self) -> &mut UnownedUserDataHost;

    /// `GetWindow()`. `None` is the null pointer.
    fn get_window(&self) -> Option<&Self::Window>;
    /// `GetWindow()`, the non-const overload.
    fn get_window_mut(&mut self) -> Option<&mut Self::Window>;

    /// `GetProfile()`.
    fn get_profile(&self) -> &Self::Profile;
    /// `GetProfile()`, the non-const overload.
    fn get_profile_mut(&mut self) -> &mut Self::Profile;

    /// `GetSessionID()`.
    fn get_session_id(&self) -> &SessionID;

    /// `IsDeleteScheduled()`.
    fn is_delete_scheduled(&self) -> bool;

    /// `RegisterBrowserDidClose(callback)`. The callback is removed when the
    /// returned subscription is dropped.
    fn register_browser_did_close(&self, callback: BrowserDidCloseCallback<Self>) -> Subscription
    where
        Self: Sized;

    /// `GetType()`.
    fn get_type(&self) -> BrowserWindowType;

    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<Self>
    where
        Self: Sized;

    /// `OpenGURL(gurl, disposition)`.
    fn open_gurl(&mut self, gurl: &GURL, disposition: WindowOpenDisposition);

    /// `GetTabStripModel()`.
    fn get_tab_strip_model(&self) -> &Self::TabStripModel;
    /// `GetTabStripModel()`, the non-const overload.
    fn get_tab_strip_model_mut(&mut self) -> &mut Self::TabStripModel;

    /// `tab_strip_model()`, the inline accessor of the const overload.
    fn tab_strip_model(&self) -> &Self::TabStripModel {
        self.get_tab_strip_model()
    }

    /// `tab_strip_model()`, the inline accessor of the non-const overload.
    fn tab_strip_model_mut(&mut self) -> &mut Self::TabStripModel {
        self.get_tab_strip_model_mut()
    }

    /// `IsTabStripVisible()`.
    fn is_tab_strip_visible(&mut self) -> bool;

    /// `RegisterBrowserCloseCancelled(callback)`.
    fn register_browser_close_cancelled(
        &self,
        callback: BrowserCloseCancelledCallback<Self>,
    ) -> Subscription
    where
        Self: Sized;

    /// `RegisterActiveTabDidChange(callback)`.
    fn register_active_tab_did_change(
        &self,
        callback: ActiveTabChangeCallback<Self>,
    ) -> Subscription
    where
        Self: Sized;

    /// `GetActiveTabInterface()`. `None` is the null pointer.
    fn get_active_tab_interface(&self) -> Option<&Self::TabInterface>;

    /// `GetFeatures()`.
    fn get_features(&self) -> &Self::BrowserWindowFeatures;
    /// `GetFeatures()`, the non-const overload.
    fn get_features_mut(&mut self) -> &mut Self::BrowserWindowFeatures;

    /// `GetWebContentsModalDialogHostForWindow()`. `None` is the null pointer.
    fn get_web_contents_modal_dialog_host_for_window(
        &self,
    ) -> Option<&Self::WebContentsModalDialogHost>;

    /// `GetWebContentsModalDialogHostForTab(tab_interface)`.
    fn get_web_contents_modal_dialog_host_for_tab(
        &self,
        tab_interface: &Self::TabInterface,
    ) -> Option<&Self::WebContentsModalDialogHost>;

    /// `IsActive()`.
    fn is_active(&self) -> bool;

    /// `RegisterDidBecomeActive(callback)`.
    fn register_did_become_active(&self, callback: DidBecomeActiveCallback<Self>) -> Subscription
    where
        Self: Sized;

    /// `RegisterDidBecomeInactive(callback)`.
    fn register_did_become_inactive(
        &self,
        callback: DidBecomeInactiveCallback<Self>,
    ) -> Subscription
    where
        Self: Sized;

    /// `GetAllTabInterfaces()`.
    fn get_all_tab_interfaces(&self) -> Vec<&Self::TabInterface>;

    /// `IsTabModalPopup()`.
    fn is_tab_modal_popup(&self) -> bool;

    /// `SetIsTabModalPopup(is_tab_modal_popup, PassKey)`. The PassKey argument
    /// is not modelled.
    fn set_is_tab_modal_popup(&mut self, is_tab_modal_popup: bool);

    /// `CreatedBySessionRestore()`.
    fn created_by_session_restore(&self) -> bool;

    /// `capabilities()`. `None` is the null pointer.
    fn capabilities(&self) -> Option<&Self::DesktopBrowserWindowCapabilities>;
    /// `capabilities()`, the non-const overload.
    fn capabilities_mut(&mut self) -> Option<&mut Self::DesktopBrowserWindowCapabilities>;
}

/// `BrowserWindowInterface::FromSessionID(session_id)`. The C++ walks the
/// browser windows in order of activation and returns the first one whose
/// session ID matches. The registry of the windows is not in this crate, so
/// the caller passes the windows, in that order. `None` when none matches, as
/// the C++ returns `nullptr`.
pub fn from_session_id<'a, B>(
    windows: impl IntoIterator<Item = &'a B>,
    session_id: &SessionID,
) -> Option<&'a B>
where
    B: BrowserWindowInterface + 'a,
{
    windows
        .into_iter()
        .find(|window| window.get_session_id() == session_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::CallbackList;
    use content_public_s2::page_navigator::{NavigationHandleCallback, OpenURLParams};

    /// A subscription that does nothing when dropped.
    fn subscription() -> Subscription {
        CallbackList::<()>::default().add(|_| {})
    }

    /// A window that only has a session ID. The other methods are not called
    /// by `from_session_id`, and they return empty values.
    struct Window {
        session_id: SessionID,
        host: UnownedUserDataHost,
        unit: (),
    }

    impl Window {
        fn new(id: i32) -> Self {
            Self {
                session_id: SessionID::from_serialized_value(id),
                host: UnownedUserDataHost::new(),
                unit: (),
            }
        }
    }

    impl PageNavigator for Window {
        type WebContents = ();

        fn open_url(
            &self,
            _params: &OpenURLParams,
            _navigation_handle_callback: NavigationHandleCallback,
        ) -> Option<Self::WebContents> {
            None
        }
    }

    impl BrowserWindowInterface for Window {
        type Window = ();
        type Profile = ();
        type TabStripModel = ();
        type TabInterface = ();
        type BrowserWindowFeatures = ();
        type DesktopBrowserWindowCapabilities = ();
        type WebContentsModalDialogHost = ();

        fn get_unowned_user_data_host(&self) -> &UnownedUserDataHost {
            &self.host
        }
        fn get_unowned_user_data_host_mut(&mut self) -> &mut UnownedUserDataHost {
            &mut self.host
        }
        fn get_window(&self) -> Option<&()> {
            None
        }
        fn get_window_mut(&mut self) -> Option<&mut ()> {
            None
        }
        fn get_profile(&self) -> &() {
            &self.unit
        }
        fn get_profile_mut(&mut self) -> &mut () {
            &mut self.unit
        }
        fn get_session_id(&self) -> &SessionID {
            &self.session_id
        }
        fn is_delete_scheduled(&self) -> bool {
            false
        }
        fn register_browser_did_close(
            &self,
            _callback: BrowserDidCloseCallback<Self>,
        ) -> Subscription {
            subscription()
        }
        fn get_type(&self) -> BrowserWindowType {
            BrowserWindowType::Normal
        }
        fn get_weak_ptr(&self) -> Weak<Self> {
            Weak::new()
        }
        fn open_gurl(&mut self, _gurl: &GURL, _disposition: WindowOpenDisposition) {}
        fn get_tab_strip_model(&self) -> &() {
            &self.unit
        }
        fn get_tab_strip_model_mut(&mut self) -> &mut () {
            &mut self.unit
        }
        fn is_tab_strip_visible(&mut self) -> bool {
            false
        }
        fn register_browser_close_cancelled(
            &self,
            _callback: BrowserCloseCancelledCallback<Self>,
        ) -> Subscription {
            subscription()
        }
        fn register_active_tab_did_change(
            &self,
            _callback: ActiveTabChangeCallback<Self>,
        ) -> Subscription {
            subscription()
        }
        fn get_active_tab_interface(&self) -> Option<&()> {
            None
        }
        fn get_features(&self) -> &() {
            &self.unit
        }
        fn get_features_mut(&mut self) -> &mut () {
            &mut self.unit
        }
        fn get_web_contents_modal_dialog_host_for_window(&self) -> Option<&()> {
            None
        }
        fn get_web_contents_modal_dialog_host_for_tab(&self, _tab_interface: &()) -> Option<&()> {
            None
        }
        fn is_active(&self) -> bool {
            false
        }
        fn register_did_become_active(
            &self,
            _callback: DidBecomeActiveCallback<Self>,
        ) -> Subscription {
            subscription()
        }
        fn register_did_become_inactive(
            &self,
            _callback: DidBecomeInactiveCallback<Self>,
        ) -> Subscription {
            subscription()
        }
        fn get_all_tab_interfaces(&self) -> Vec<&()> {
            Vec::new()
        }
        fn is_tab_modal_popup(&self) -> bool {
            false
        }
        fn set_is_tab_modal_popup(&mut self, _is_tab_modal_popup: bool) {}
        fn created_by_session_restore(&self) -> bool {
            false
        }
        fn capabilities(&self) -> Option<&()> {
            None
        }
        fn capabilities_mut(&mut self) -> Option<&mut ()> {
            None
        }
    }

    #[test]
    fn from_session_id_returns_the_first_window_in_order_that_matches() {
        let first = Window::new(7);
        let second = Window::new(8);
        let third = Window::new(8);
        let windows = [&first, &second, &third];
        let found = from_session_id(windows, &SessionID::from_serialized_value(8));
        assert!(found.is_some_and(|window| std::ptr::eq(window, &second)));
    }

    #[test]
    fn from_session_id_is_none_when_no_window_matches() {
        let only = Window::new(3);
        let found = from_session_id([&only], &SessionID::from_serialized_value(4));
        assert!(found.is_none());
        let none: [&Window; 0] = [];
        assert!(from_session_id(none, &SessionID::from_serialized_value(3)).is_none());
    }
}

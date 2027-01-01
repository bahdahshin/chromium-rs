// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_window/public/desktop_browser_window_capabilities.h`
//! and of `IsDocumentPictureInPicture` from
//! `chrome/browser/ui/browser_window/internal/desktop_browser_window_capabilities.cc`.
//!
//! The header declares the class. Its other methods are defined in a `.cc` that
//! is not in this slice, so the methods are a trait here, which the
//! implementation provides. The constructor and the `From` functions depend on
//! the browser window and its user data, which are not ported, so they have no
//! port here.

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::{
    BrowserWindowInterface, BrowserWindowType,
};
use content_public_s3::web_contents::WebContents;
use ui_gfx_s1::geometry::Size;

/// `DesktopBrowserWindowCapabilities`: a collection of capabilities related to
/// desktop browser windows. Most functionality should go on this class, rather
/// than being exposed on `BrowserWindowInterface`.
pub trait DesktopBrowserWindowCapabilities {
    /// Returns true if the browser window is visible on the screen.
    fn is_visible_on_screen(&self) -> bool;

    /// See `Browser::IsAttemptingToCloseBrowser()` for more details.
    fn is_attempting_to_close_browser(&self) -> bool;

    /// Returns the size of `WebContents` in the browser. This may be called
    /// before the `TabStripModel` has an active tab. Returns the size of the
    /// active `WebContents` if in a split view.
    fn get_contents_size(&self) -> Size;

    /// Changes the blocked state of `web_contents`. WebContentses are considered
    /// blocked while displaying a web contents modal dialog. During that time
    /// renderer host will ignore any UI interaction within WebContents outside of
    /// the currently displaying dialog.
    ///
    /// Note that this is a duplicate of the same method in
    /// `WebContentsModalDialogManagerDelegate`. This is because there are two ways
    /// to open tab-modal dialogs, either via TabDialogManager or via
    /// //components/web_modal. See crbug.com/377820808.
    fn set_web_contents_blocked<W: WebContents + ?Sized>(
        &mut self,
        web_contents: &W,
        blocked: bool,
    );

    /// Returns true if keyboard lock should be allowed for the given inner
    /// WebContents hosted in this window. Currently only returns true for tab
    /// WebContents in WebUI browser windows.
    fn allow_keyboard_lock_for_inner_contents<W: WebContents + ?Sized>(
        &self,
        web_contents: &W,
    ) -> bool;
}

/// `BrowserInitState`, which no crate ports yet. Its `create_params()` says
/// how the window was created.
pub trait BrowserInitState {
    /// `create_params().is_pip()`: the window was created as a Document
    /// Picture-in-Picture window.
    fn is_pip(&self) -> bool;
}

/// Gives the init state of a browser window: `BrowserInitState::From(window)`.
pub trait HasBrowserInitState {
    /// `BrowserInitState::From(browser_window_interface)`. None if the window
    /// has no init state.
    fn browser_init_state(&self) -> Option<&dyn BrowserInitState>;
}

/// `DesktopBrowserWindowCapabilities::IsDocumentPictureInPicture`: true if the
/// window is a `TYPE_FLOATING` window whose init state says it is a Document
/// Picture-in-Picture window. False for no window, for a window of another type,
/// and for a window without an init state.
pub fn is_document_picture_in_picture<W>(browser_window_interface: Option<&W>) -> bool
where
    W: BrowserWindowInterface + HasBrowserInitState + ?Sized,
{
    let Some(window) = browser_window_interface else {
        return false;
    };
    if window.get_type() != BrowserWindowType::Floating {
        return false;
    }
    window
        .browser_init_state()
        .is_some_and(|init_state| init_state.is_pip())
}

#[cfg(test)]
mod tests {
    use chrome_browser_s8::ui::browser_window::public::browser_window_interface::{
        ActiveTabChangeCallback, BrowserCloseCancelledCallback, BrowserDidCloseCallback,
        BrowserWindowInterface, BrowserWindowType, DidBecomeActiveCallback,
        DidBecomeInactiveCallback,
    };
    use chromium_base::observers::{CallbackList, Subscription};
    use chromium_mojom::ui::base::mojom::window_open_disposition::WindowOpenDisposition;
    use components_feature_engagement_s1::session_id::SessionID;
    use content_public_s2::page_navigator::{
        NavigationHandleCallback, OpenURLParams, PageNavigator,
    };
    use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;
    use url_parse_s1::GURL;

    use super::{is_document_picture_in_picture, BrowserInitState, HasBrowserInitState};

    /// A fake init state that only says whether the window is a PiP window.
    struct InitState {
        is_pip: bool,
    }

    impl BrowserInitState for InitState {
        fn is_pip(&self) -> bool {
            self.is_pip
        }
    }

    /// A window whose type and init state are set by the test. The other
    /// methods are not called by `is_document_picture_in_picture`.
    struct Window {
        window_type: BrowserWindowType,
        init_state: Option<InitState>,
        session_id: SessionID,
        host: UnownedUserDataHost,
        unit: (),
    }

    impl Window {
        fn new(window_type: BrowserWindowType, init_state: Option<InitState>) -> Self {
            Self {
                window_type,
                init_state,
                session_id: SessionID::from_serialized_value(1),
                host: UnownedUserDataHost::new(),
                unit: (),
            }
        }
    }

    impl HasBrowserInitState for Window {
        fn browser_init_state(&self) -> Option<&dyn BrowserInitState> {
            self.init_state
                .as_ref()
                .map(|state| state as &dyn BrowserInitState)
        }
    }

    /// A subscription that does nothing when dropped.
    fn subscription() -> Subscription {
        CallbackList::<()>::default().add(|_| {})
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
            self.window_type
        }
        fn get_weak_ptr(&self) -> std::rc::Weak<Self> {
            std::rc::Weak::new()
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
    fn no_window_is_not_document_picture_in_picture() {
        assert!(!is_document_picture_in_picture::<Window>(None));
    }

    #[test]
    fn floating_window_created_as_pip_is_document_picture_in_picture() {
        let window = Window::new(
            BrowserWindowType::Floating,
            Some(InitState { is_pip: true }),
        );
        assert!(is_document_picture_in_picture(Some(&window)));
    }

    #[test]
    fn floating_window_not_created_as_pip_is_not_document_picture_in_picture() {
        let window = Window::new(
            BrowserWindowType::Floating,
            Some(InitState { is_pip: false }),
        );
        assert!(!is_document_picture_in_picture(Some(&window)));
    }

    #[test]
    fn normal_window_created_as_pip_is_not_document_picture_in_picture() {
        let window = Window::new(BrowserWindowType::Normal, Some(InitState { is_pip: true }));
        assert!(!is_document_picture_in_picture(Some(&window)));
    }

    #[test]
    fn floating_window_without_init_state_is_not_document_picture_in_picture() {
        let window = Window::new(BrowserWindowType::Floating, None);
        assert!(!is_document_picture_in_picture(Some(&window)));
    }
}

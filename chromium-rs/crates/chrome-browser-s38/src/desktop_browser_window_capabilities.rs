// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/browser_window/public/desktop_browser_window_capabilities.h`
//! and of `IsDocumentPictureInPicture` from
//! `chrome/browser/ui/browser_window/internal/desktop_browser_window_capabilities.cc`.
//!
//! The header declares the class, and its methods are the trait
//! `DesktopBrowserWindowCapabilities`. The class itself is
//! `DesktopBrowserWindowCapabilitiesImpl`, which the `.cc` defines. Its
//! dependencies are small traits that the caller supplies: `BrowserWindow`,
//! `UnloadController`, `BrowserWindowModalDialogDelegate`, `WebUiBrowserWindow`
//! and `TabInterface`. The object is shared through `Rc`, because it is
//! registered as user data in the host of its window.

use std::marker::PhantomData;
use std::rc::Rc;

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::{
    BrowserWindowInterface, BrowserWindowType,
};
use content_public_s3::web_contents::WebContents;
use ui_base_s3::scoped_unowned_user_data::{ScopedUnownedUserData, UserData};
use ui_base_s3::typed_identifier::TypedIdentifier;
use ui_base_s3::unique_identifier::UniqueIdentifierProvider;
use ui_base_s3::unowned_user_data_host::{Key, UnownedUserDataHost, UntypedKey};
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

/// `BrowserWindow`: the desktop browser window that the capabilities look at.
pub trait BrowserWindow {
    /// `gfx::NativeWindow`.
    type NativeWindow: ?Sized;

    /// `BrowserWindow::IsVisibleOnScreen()`.
    fn is_visible_on_screen(&self) -> bool;

    /// `BrowserWindow::GetContentsSize()`.
    fn get_contents_size(&self) -> Size;

    /// `BrowserWindow::GetNativeWindow()`.
    fn get_native_window(&self) -> &Self::NativeWindow;
}

/// `UnloadController`: tells whether the browser is being closed.
pub trait UnloadController {
    /// `UnloadController::is_attempting_to_close_browser()`.
    fn is_attempting_to_close_browser(&self) -> bool;
}

/// `BrowserWindowModalDialogDelegate`.
///
/// `set_web_contents_blocked` takes `&self`, because the capabilities share the
/// delegate. The contents are any `?Sized` value here, so that the delegate can
/// be called without a `WebContents` implementation.
pub trait BrowserWindowModalDialogDelegate {
    /// `SetWebContentsBlocked(web_contents, blocked)`.
    fn set_web_contents_blocked<C: ?Sized>(&self, web_contents: &C, blocked: bool);
}

/// `WebUIBrowserWindow`: only the lookup of a window from its native window.
pub trait WebUiBrowserWindow {
    /// `gfx::NativeWindow` of the window.
    type NativeWindow: ?Sized;

    /// True if `WebUIBrowserWindow::FromNativeWindow(native_window)` is not null.
    fn from_native_window(native_window: &Self::NativeWindow) -> bool;
}

/// `tabs::TabInterface`: only the lookup of a tab from its contents.
pub trait TabInterface {
    /// True if `TabInterface::MaybeGetFromContents(web_contents)` is not null.
    fn maybe_get_from_contents<C: ?Sized>(web_contents: &C) -> bool;
}

/// `DesktopBrowserWindowCapabilities`: the object that the `.cc` defines.
///
/// The type parameters are the dependencies that the constructor takes. The
/// `ScopedUnownedUserData` is the first field, so that the registration is
/// removed before the dependencies are released.
pub struct DesktopBrowserWindowCapabilitiesImpl<
    Window: 'static,
    Dialog: 'static,
    Unload: 'static,
    WebUi: 'static,
    Tabs: 'static,
> {
    _scoped_data_holder: ScopedUnownedUserData<Self>,
    modal_dialog_delegate: Rc<Dialog>,
    unload_controller: Rc<Unload>,
    browser_window: Rc<Window>,
    _platform: PhantomData<fn() -> (WebUi, Tabs)>,
}

impl<Window, Dialog, Unload, WebUi, Tabs> UserData
    for DesktopBrowserWindowCapabilitiesImpl<Window, Dialog, Unload, WebUi, Tabs>
where
    Window: 'static,
    Dialog: 'static,
    Unload: 'static,
    WebUi: 'static,
    Tabs: 'static,
{
    /// `DEFINE_USER_DATA(DesktopBrowserWindowCapabilities)`.
    const DATA_KEY: Key<Self> = {
        static PROVIDER: UniqueIdentifierProvider = UniqueIdentifierProvider {
            name: "DesktopBrowserWindowCapabilities::kDataKeyImpl",
        };
        TypedIdentifier::new(UntypedKey::new(&PROVIDER))
    };
}

impl<Window, Dialog, Unload, WebUi, Tabs>
    DesktopBrowserWindowCapabilitiesImpl<Window, Dialog, Unload, WebUi, Tabs>
where
    Window: BrowserWindow + 'static,
    Dialog: BrowserWindowModalDialogDelegate + 'static,
    Unload: UnloadController + 'static,
    WebUi: WebUiBrowserWindow<NativeWindow = Window::NativeWindow> + 'static,
    Tabs: TabInterface + 'static,
{
    /// `DesktopBrowserWindowCapabilities(modal_dialog_delegate, unload_controller,
    /// browser_window, host)`: registers the object in `host`.
    ///
    /// # Panics
    ///
    /// Panics if another `DesktopBrowserWindowCapabilities` is already registered
    /// in `host`.
    pub fn new(
        modal_dialog_delegate: Rc<Dialog>,
        unload_controller: Rc<Unload>,
        browser_window: Rc<Window>,
        host: Rc<UnownedUserDataHost>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            _scoped_data_holder: ScopedUnownedUserData::new(host, weak.clone()),
            modal_dialog_delegate,
            unload_controller,
            browser_window,
            _platform: PhantomData,
        })
    }

    /// `DesktopBrowserWindowCapabilities::From(browser_window_interface)`: the
    /// object registered in `host`, or `None`. The C++ has a `const` overload
    /// too, which is this function, since the object is shared.
    pub fn from_host(host: &UnownedUserDataHost) -> Option<Rc<Self>> {
        ScopedUnownedUserData::<Self>::get(host)
    }

    /// `SetWebContentsBlocked(web_contents, blocked)` for callers that hold the
    /// shared object. The trait method does the same.
    pub fn block_web_contents<C: ?Sized>(&self, web_contents: &C, blocked: bool) {
        self.modal_dialog_delegate
            .set_web_contents_blocked(web_contents, blocked);
    }

    /// The body of `AllowKeyboardLockForInnerContents`. `has_tab` gives
    /// `TabInterface::MaybeGetFromContents(web_contents) != nullptr`. It is
    /// called only for a WebUI window, as in the C++.
    pub fn allow_keyboard_lock_with(&self, has_tab: impl FnOnce() -> bool) -> bool {
        if WebUi::from_native_window(self.browser_window.get_native_window()) {
            has_tab()
        } else {
            false
        }
    }
}

impl<Window, Dialog, Unload, WebUi, Tabs> DesktopBrowserWindowCapabilities
    for DesktopBrowserWindowCapabilitiesImpl<Window, Dialog, Unload, WebUi, Tabs>
where
    Window: BrowserWindow + 'static,
    Dialog: BrowserWindowModalDialogDelegate + 'static,
    Unload: UnloadController + 'static,
    WebUi: WebUiBrowserWindow<NativeWindow = Window::NativeWindow> + 'static,
    Tabs: TabInterface + 'static,
{
    fn is_visible_on_screen(&self) -> bool {
        self.browser_window.is_visible_on_screen()
    }

    fn is_attempting_to_close_browser(&self) -> bool {
        self.unload_controller.is_attempting_to_close_browser()
    }

    fn get_contents_size(&self) -> Size {
        self.browser_window.get_contents_size()
    }

    fn set_web_contents_blocked<W: WebContents + ?Sized>(
        &mut self,
        web_contents: &W,
        blocked: bool,
    ) {
        self.block_web_contents(web_contents, blocked);
    }

    fn allow_keyboard_lock_for_inner_contents<W: WebContents + ?Sized>(
        &self,
        web_contents: &W,
    ) -> bool {
        self.allow_keyboard_lock_with(|| Tabs::maybe_get_from_contents(web_contents))
    }
}

#[cfg(test)]
mod capabilities_impl_tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;
    use ui_gfx_s1::geometry::Size;

    use super::{
        BrowserWindow, BrowserWindowModalDialogDelegate, DesktopBrowserWindowCapabilities,
        DesktopBrowserWindowCapabilitiesImpl, TabInterface, UnloadController, WebUiBrowserWindow,
    };

    /// The native window of the fake browser window. It says whether it hosts
    /// a WebUI browser window.
    struct FakeNative {
        is_webui: bool,
    }

    struct FakeWindow {
        visible: bool,
        width: i32,
        height: i32,
        native: FakeNative,
    }

    impl BrowserWindow for FakeWindow {
        type NativeWindow = FakeNative;

        fn is_visible_on_screen(&self) -> bool {
            self.visible
        }

        fn get_contents_size(&self) -> Size {
            Size::new(self.width, self.height)
        }

        fn get_native_window(&self) -> &FakeNative {
            &self.native
        }
    }

    struct FakeUnload {
        attempting: bool,
    }

    impl UnloadController for FakeUnload {
        fn is_attempting_to_close_browser(&self) -> bool {
            self.attempting
        }
    }

    /// Records the address of the contents and the blocked flag of each call.
    #[derive(Default)]
    struct FakeDialog {
        calls: RefCell<Vec<(usize, bool)>>,
    }

    impl BrowserWindowModalDialogDelegate for FakeDialog {
        fn set_web_contents_blocked<C: ?Sized>(&self, web_contents: &C, blocked: bool) {
            let address = web_contents as *const C as *const () as usize;
            self.calls.borrow_mut().push((address, blocked));
        }
    }

    struct FakeWebUi;

    impl WebUiBrowserWindow for FakeWebUi {
        type NativeWindow = FakeNative;

        fn from_native_window(native_window: &FakeNative) -> bool {
            native_window.is_webui
        }
    }

    /// The tab lookup has no contents to look at, so it reports no tab. The
    /// tests of the keyboard lock give the answer to `allow_keyboard_lock_with`.
    struct FakeTabs;

    impl TabInterface for FakeTabs {
        fn maybe_get_from_contents<C: ?Sized>(_web_contents: &C) -> bool {
            false
        }
    }

    type Caps = DesktopBrowserWindowCapabilitiesImpl<
        FakeWindow,
        FakeDialog,
        FakeUnload,
        FakeWebUi,
        FakeTabs,
    >;

    fn new_caps(
        native: FakeNative,
        visible: bool,
        attempting: bool,
        host: &Rc<UnownedUserDataHost>,
    ) -> (Rc<Caps>, Rc<FakeDialog>) {
        let dialog = Rc::new(FakeDialog::default());
        let window = FakeWindow {
            visible,
            width: 800,
            height: 600,
            native,
        };
        let caps = Caps::new(
            Rc::clone(&dialog),
            Rc::new(FakeUnload { attempting }),
            Rc::new(window),
            Rc::clone(host),
        );
        (caps, dialog)
    }

    #[test]
    fn is_visible_on_screen_is_the_window_visibility() {
        let visible_host = Rc::new(UnownedUserDataHost::new());
        let (visible, _) = new_caps(FakeNative { is_webui: false }, true, false, &visible_host);
        assert!(visible.is_visible_on_screen());
        let hidden_host = Rc::new(UnownedUserDataHost::new());
        let (hidden, _) = new_caps(FakeNative { is_webui: false }, false, false, &hidden_host);
        assert!(!hidden.is_visible_on_screen());
    }

    #[test]
    fn is_attempting_to_close_browser_is_the_unload_controller_flag() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, _) = new_caps(FakeNative { is_webui: false }, true, true, &host);
        assert!(caps.is_attempting_to_close_browser());
    }

    #[test]
    fn is_not_attempting_to_close_browser_when_unload_controller_is_idle() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, _) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        assert!(!caps.is_attempting_to_close_browser());
    }

    #[test]
    fn get_contents_size_is_the_window_contents_size() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, _) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        assert_eq!(caps.get_contents_size(), Size::new(800, 600));
    }

    #[test]
    fn block_web_contents_passes_the_contents_and_flag_to_the_dialog() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, dialog) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        let contents = 7_u64;
        let address = &contents as *const u64 as usize;
        caps.block_web_contents(&contents, true);
        caps.block_web_contents(&contents, false);
        assert_eq!(
            *dialog.calls.borrow(),
            vec![(address, true), (address, false)]
        );
    }

    #[test]
    fn allow_keyboard_lock_is_false_and_skips_the_tab_lookup_outside_webui() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, _) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        let looked_up = Cell::new(false);
        let allowed = caps.allow_keyboard_lock_with(|| {
            looked_up.set(true);
            true
        });
        assert!(!allowed);
        assert!(!looked_up.get());
    }

    #[test]
    fn allow_keyboard_lock_follows_the_tab_lookup_in_a_webui_window() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, _) = new_caps(FakeNative { is_webui: true }, true, false, &host);
        assert!(caps.allow_keyboard_lock_with(|| true));
        assert!(!caps.allow_keyboard_lock_with(|| false));
    }

    #[test]
    fn from_host_returns_the_registered_object() {
        let host = Rc::new(UnownedUserDataHost::new());
        assert!(Caps::from_host(&host).is_none());
        let (caps, _) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        let found = Caps::from_host(&host).expect("the object is registered");
        assert!(Rc::ptr_eq(&caps, &found));
    }

    #[test]
    fn dropping_the_object_removes_its_registration() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (caps, _) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        drop(caps);
        assert!(Caps::from_host(&host).is_none());
    }

    #[test]
    #[should_panic]
    fn a_second_object_in_the_same_host_panics() {
        let host = Rc::new(UnownedUserDataHost::new());
        let (_first, _) = new_caps(FakeNative { is_webui: false }, true, false, &host);
        let _second = new_caps(FakeNative { is_webui: false }, true, false, &host);
    }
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

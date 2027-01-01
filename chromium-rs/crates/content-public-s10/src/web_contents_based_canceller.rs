// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_contents_based_canceller.h`, and of the
//! functions of its `.cc` file in `content/browser` for Linux and ChromeOS.
//!
//! The class is a `WebContentsObserver`. Its observer callbacks are methods
//! here, and the embedder calls each one when the matching event happens. The
//! state of the web contents, the primary main frame and the observed document
//! is read through the [`CancelState`] trait, and the window size through the
//! [`WebContentsWindow`] and [`OutermostWebContents`] traits. The embedder
//! implements them, since the `WebContents` and `RenderFrameHost` objects are not
//! in a crate yet.
//!
//! `base::WrapUnique` and the weak pointer of the `WebContentsObserver` are
//! replaced by the owned value that [`WebContentsBasedCanceller::create`]
//! returns, and by the `state` that each call receives.

use ui_gfx_s1::geometry::Size;
use url_s2::gurl::GURL;

/// `content::Visibility`.
pub use content_public_s2::visibility::Visibility;

/// The calls that the window size check makes on the outermost web contents
/// (`WebContents::GetOutermostWebContents()`).
pub trait OutermostWebContents {
    /// `IsPrivileged()`.
    fn is_privileged(&self) -> bool;
    /// `GetDelegate()->GetWindowBoundsInScreen()`, as the size of the bounds. It
    /// is `None` if there is no delegate, or if the delegate has no bounds.
    fn window_size_in_screen(&self) -> Option<Size>;
    /// `GetSize()`.
    fn size(&self) -> Size;
    /// `GetPrimaryMainFrame()->GetView()->GetViewBounds()`, as its size. It is
    /// `None` if there is no primary main frame, or no view.
    fn primary_main_frame_view_size(&self) -> Option<Size>;
    /// `GetPrimaryMainFrame()->GetLastCommittedURL()`. It is `None` if there is
    /// no primary main frame.
    fn primary_main_frame_last_committed_url(&self) -> Option<GURL>;
    /// `GetContentClient()->browser()->IsExemptFromWindowSizeCheck(url)`.
    fn is_exempt_from_window_size_check(&self, url: &GURL) -> bool;
}

/// A `WebContents` for the window size check.
pub trait WebContentsWindow {
    /// `GetOutermostWebContents()`. It is `None` if there is none.
    fn outermost_web_contents(&self) -> Option<&dyn OutermostWebContents>;
}

/// The web contents state that the canceller reads.
pub trait CancelState: WebContentsWindow {
    /// Whether the observed web contents still exists: `web_contents()` of the C++
    /// class is not null.
    fn has_web_contents(&self) -> bool;
    /// Whether the observed document is still alive, that is
    /// `document_.AsRenderFrameHostIfValid()` is not null.
    fn document_is_valid(&self) -> bool;
    /// The visibility of the web contents, `GetVisibility()`.
    fn visibility(&self) -> Visibility;
    /// Whether the observed document is alive and active, that is
    /// `AsRenderFrameHostIfValid()` and `IsActive()`.
    fn render_frame_host_is_active(&self) -> bool;
    /// Whether the delegate allows the tab to show: `!delegate` or
    /// `IsContentsActive(web_contents)`.
    fn tab_state_allows_show(&self) -> bool;
}

/// `IsExemptFromSizeCheck(outermost)`, for Linux and ChromeOS. A missing outermost
/// web contents, a privileged one, and one without a primary main frame are
/// exempt.
fn is_exempt_from_size_check(outermost: Option<&dyn OutermostWebContents>) -> bool {
    let Some(outermost) = outermost else {
        return true;
    };
    if outermost.is_privileged() {
        return true;
    }
    let Some(url) = outermost.primary_main_frame_last_committed_url() else {
        return true;
    };
    outermost.is_exempt_from_window_size_check(&url)
}

/// `GetTopLevelWindowSize` of an outermost web contents. The size of the window
/// bounds of the delegate comes first, then the size of the web contents, then
/// the size of the view of the primary main frame.
fn top_level_window_size_of(outermost: Option<&dyn OutermostWebContents>) -> Size {
    let Some(outermost) = outermost else {
        return Size::default();
    };
    if let Some(size) = outermost.window_size_in_screen() {
        return size;
    }
    let contents_size = outermost.size();
    if !contents_size.is_empty() {
        return contents_size;
    }
    outermost.primary_main_frame_view_size().unwrap_or_default()
}

/// `WebContentsBasedCanceller::GetTopLevelWindowSize(web_contents)`. A null web
/// contents, or one without an outermost web contents, gives an empty size.
pub fn get_top_level_window_size(web_contents: Option<&dyn WebContentsWindow>) -> Size {
    let outermost = web_contents.and_then(|web_contents| web_contents.outermost_web_contents());
    top_level_window_size_of(outermost)
}

/// The check of `IsWindowTooSmall` after its checks on the web contents and the
/// minimum size. A window of no size is too small.
fn window_too_small(outermost: Option<&dyn OutermostWebContents>, min_window_size: Size) -> bool {
    if is_exempt_from_size_check(outermost) {
        return false;
    }
    let size = top_level_window_size_of(outermost);
    if size.is_empty() {
        return true;
    }
    size.width() < min_window_size.width() || size.height() < min_window_size.height()
}

/// `WebContentsBasedCanceller::IsWindowTooSmall(web_contents, min_window_size)`.
/// An empty minimum size, or a null web contents, is never too small.
pub fn is_window_too_small(
    web_contents: Option<&dyn WebContentsWindow>,
    min_window_size: Size,
) -> bool {
    match web_contents {
        Some(web_contents) if !min_window_size.is_empty() => {
            window_too_small(web_contents.outermost_web_contents(), min_window_size)
        }
        _ => false,
    }
}

/// `IsWindowTooSmall(web_contents(), min_window_size)` on the web contents that
/// the canceller observes.
pub fn is_window_too_small_for(state: &dyn CancelState, min_window_size: Size) -> bool {
    state.has_web_contents()
        && !min_window_size.is_empty()
        && window_too_small(state.outermost_web_contents(), min_window_size)
}

/// `content::WebContentsBasedCanceller`. The cancel callback is a
/// `base::OnceCallback<void()>`.
pub struct WebContentsBasedCanceller {
    condition: CancelCondition,
    min_window_size: Size,
    cancel_callback: Option<Box<dyn FnOnce()>>,
}

/// `WebContentsBasedCanceller::CancelCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelCondition {
    /// `kActiveState`: only the RFH must be active.
    ActiveState,
    /// `kVisibility`: the WebContents must be visible, in an active tab, and the
    /// top-level window not smaller than the minimum size. The RFH must be active.
    Visibility,
    /// `kWindowSize`: only the top-level window must not be smaller than the
    /// minimum size.
    WindowSize,
}

impl WebContentsBasedCanceller {
    /// The private constructor of the C++ class.
    pub fn new(condition: CancelCondition, min_window_size: Size) -> Self {
        Self {
            condition,
            min_window_size,
            cancel_callback: None,
        }
    }

    /// `WebContentsBasedCanceller::Create(rfh, condition, min_window_size)`.
    /// `state` is `None` when the RFH is null. Returns the canceller only if its
    /// conditions hold now.
    pub fn create(
        state: Option<&dyn CancelState>,
        condition: CancelCondition,
        min_window_size: Size,
    ) -> Option<Self> {
        let state = state?;
        let canceller = Self::new(condition, min_window_size);
        if canceller.can_show(state) {
            Some(canceller)
        } else {
            None
        }
    }

    /// `SetCancelCallback(cancel_callback)`. Checks all conditions now. If one
    /// fails, the callback runs at once and is not stored.
    ///
    /// # Panics
    ///
    /// Panics if a cancel callback is already set (`CHECK(cancel_callback_.is_null())`).
    pub fn set_cancel_callback_for(
        &mut self,
        state: &dyn CancelState,
        cancel_callback: Box<dyn FnOnce()>,
    ) {
        assert!(
            self.cancel_callback.is_none(),
            "SetCancelCallback called twice"
        );
        if !self.can_show(state) {
            cancel_callback();
            return;
        }
        self.cancel_callback = Some(cancel_callback);
    }

    /// Stores the cancel callback without checking the conditions. Use
    /// [`WebContentsBasedCanceller::set_cancel_callback_for`], which is
    /// `SetCancelCallback` of the C++ class.
    pub fn set_cancel_callback(&mut self, cancel_callback: Box<dyn FnOnce()>) {
        self.cancel_callback = Some(cancel_callback);
    }

    /// `CanShow()`: whether the conditions hold, so the show may go on.
    pub fn can_show(&self, state: &dyn CancelState) -> bool {
        if !state.has_web_contents() {
            return false;
        }
        if self.condition == CancelCondition::WindowSize {
            return self.can_show_for_size(state);
        }
        if !state.document_is_valid() {
            return false;
        }
        self.can_show_for_visibility(state.visibility())
            && self.can_show_for_rfh_active_state(state)
            && self.can_show_for_tab_state(state)
            && self.can_show_for_size(state)
    }

    /// `CanShowForVisibility(visibility)`.
    fn can_show_for_visibility(&self, visibility: Visibility) -> bool {
        self.condition != CancelCondition::Visibility || visibility == Visibility::VISIBLE
    }

    /// `CanShowForRFHActiveState()`.
    fn can_show_for_rfh_active_state(&self, state: &dyn CancelState) -> bool {
        if self.condition == CancelCondition::WindowSize {
            return true;
        }
        state.render_frame_host_is_active()
    }

    /// `CanShowForTabState()`. Split View can show a visible tab that is not
    /// active, which is a cancel condition only for `kVisibility`.
    fn can_show_for_tab_state(&self, state: &dyn CancelState) -> bool {
        self.condition != CancelCondition::Visibility || state.tab_state_allows_show()
    }

    /// `CanShowForSize()`.
    fn can_show_for_size(&self, state: &dyn CancelState) -> bool {
        if self.condition != CancelCondition::Visibility
            && self.condition != CancelCondition::WindowSize
        {
            return true;
        }
        !is_window_too_small_for(state, self.min_window_size)
    }

    /// The minimum window size, as set by `Create`.
    pub fn min_window_size(&self) -> Size {
        self.min_window_size
    }

    /// The condition, as set by `Create`.
    pub fn condition(&self) -> CancelCondition {
        self.condition
    }

    /// Runs the cancel callback once, as the C++ class does when it cancels.
    pub fn run_cancel_callback(&mut self) {
        if let Some(callback) = self.cancel_callback.take() {
            callback();
        }
    }

    /// `OnVisibilityChanged(visibility)`. Cancels if `visibility` does not allow
    /// the show. The callback of Android is not in this port.
    pub fn on_visibility_changed(&mut self, visibility: Visibility) {
        if self.cancel_callback.is_none() {
            return;
        }
        if !self.can_show_for_visibility(visibility) {
            self.run_cancel_callback();
        }
    }

    /// `RenderFrameDeleted(render_frame_host)`. `deleted_is_observed` says whether
    /// the deleted frame is the observed document. Cancels if it is, or if the
    /// observed document is already gone. Does nothing for `kWindowSize`.
    pub fn on_render_frame_deleted(&mut self, state: &dyn CancelState, deleted_is_observed: bool) {
        if self.cancel_callback.is_none() || self.condition == CancelCondition::WindowSize {
            return;
        }
        if !state.document_is_valid() || deleted_is_observed {
            self.run_cancel_callback();
        }
    }

    /// `RenderFrameHostStateChanged`. Cancels if the observed document is no
    /// longer active. Does nothing for `kWindowSize`.
    pub fn on_render_frame_host_state_changed(&mut self, state: &dyn CancelState) {
        if self.cancel_callback.is_none() || self.condition == CancelCondition::WindowSize {
            return;
        }
        if !self.can_show_for_rfh_active_state(state) {
            self.run_cancel_callback();
        }
    }

    /// `DidFinishNavigation`. Cancels if the observed document is gone. Does
    /// nothing for `kWindowSize`.
    pub fn on_did_finish_navigation(&mut self, state: &dyn CancelState) {
        if self.cancel_callback.is_none() || self.condition == CancelCondition::WindowSize {
            return;
        }
        if !state.document_is_valid() {
            self.run_cancel_callback();
        }
    }

    /// `PrimaryMainFrameWasResized`. Cancels if the conditions no longer hold.
    pub fn on_primary_main_frame_was_resized(&mut self, state: &dyn CancelState) {
        if self.cancel_callback.is_none() {
            return;
        }
        if !self.can_show(state) {
            self.run_cancel_callback();
        }
    }

    /// `FrameSizeChanged(render_frame_host, new_size)`. `is_observed` says whether
    /// the frame is the observed document. Cancels if the conditions no longer
    /// hold, for a change of the observed frame or of the window.
    pub fn on_frame_size_changed(&mut self, state: &dyn CancelState, is_observed: bool) {
        if self.cancel_callback.is_none() {
            return;
        }
        if (self.condition == CancelCondition::WindowSize || is_observed) && !self.can_show(state) {
            self.run_cancel_callback();
        }
    }

    /// `WebContentsDestroyed()`. Cancels, unless the condition is `kWindowSize`.
    pub fn on_web_contents_destroyed(&mut self) {
        if self.cancel_callback.is_none() || self.condition == CancelCondition::WindowSize {
            return;
        }
        self.run_cancel_callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use url_parse_s1::gurl;

    /// `kTestMinWindowSize`.
    fn test_min_window_size() -> Size {
        Size::new(400, 300)
    }

    /// The three conditions of the `INSTANTIATE_TEST_SUITE_P` of the C++ test. Each
    /// C++ `TEST_P` is one Rust test that runs all three.
    const CONDITIONS: [CancelCondition; 3] = [
        CancelCondition::ActiveState,
        CancelCondition::Visibility,
        CancelCondition::WindowSize,
    ];

    /// One web contents with its primary main frame and observed document, as the
    /// `RenderViewHostImplTestHarness` of the C++ test sets them up. The web
    /// contents is its own outermost web contents. The view is 800 by 600, the
    /// size of the web contents is the size of the view, and the committed URL is
    /// `about:blank`. Its delegate has no window bounds, and `IsContentsActive`
    /// is true.
    struct FakeWebContents {
        alive: Cell<bool>,
        privileged: Cell<bool>,
        has_delegate: Cell<bool>,
        window_size: Cell<Option<Size>>,
        tab_active: Cell<bool>,
        contents_size: Cell<Size>,
        view_size: Cell<Size>,
        committed_url: RefCell<GURL>,
        visibility: Cell<Visibility>,
        document_valid: Cell<bool>,
        frame_active: Cell<bool>,
    }

    impl FakeWebContents {
        fn new() -> Self {
            Self {
                alive: Cell::new(true),
                privileged: Cell::new(false),
                has_delegate: Cell::new(false),
                window_size: Cell::new(None),
                tab_active: Cell::new(true),
                contents_size: Cell::new(Size::new(800, 600)),
                view_size: Cell::new(Size::new(800, 600)),
                committed_url: RefCell::new(gurl("about:blank")),
                visibility: Cell::new(Visibility::VISIBLE),
                document_valid: Cell::new(true),
                frame_active: Cell::new(true),
            }
        }

        /// `GetView()->SetBounds(...)`. The web contents has the size of its view.
        fn set_view_size(&self, size: Size) {
            self.view_size.set(size);
            self.contents_size.set(size);
        }

        /// `SetLifecycleState(kInBackForwardCache)`: the frame is no longer active.
        fn enter_back_forward_cache(&self) {
            self.frame_active.set(false);
        }

        /// `WasHidden()`, `WasOccluded()` and the like.
        fn set_visibility(&self, visibility: Visibility) {
            self.visibility.set(visibility);
        }

        /// `RenderFrameHostTester::Detach()` of the observed frame.
        fn detach_document(&self) {
            self.document_valid.set(false);
        }

        /// `DeleteContents()`.
        fn destroy(&self) {
            self.alive.set(false);
        }
    }

    impl WebContentsWindow for FakeWebContents {
        fn outermost_web_contents(&self) -> Option<&dyn OutermostWebContents> {
            Some(self)
        }
    }

    impl OutermostWebContents for FakeWebContents {
        fn is_privileged(&self) -> bool {
            self.privileged.get()
        }

        fn window_size_in_screen(&self) -> Option<Size> {
            if self.has_delegate.get() {
                self.window_size.get()
            } else {
                None
            }
        }

        fn size(&self) -> Size {
            self.contents_size.get()
        }

        fn primary_main_frame_view_size(&self) -> Option<Size> {
            Some(self.view_size.get())
        }

        fn primary_main_frame_last_committed_url(&self) -> Option<GURL> {
            Some(self.committed_url.borrow().clone())
        }

        /// The content client exempts the `chrome://` pages (WebUI).
        fn is_exempt_from_window_size_check(&self, url: &GURL) -> bool {
            url.scheme_is(b"chrome")
        }
    }

    impl CancelState for FakeWebContents {
        fn has_web_contents(&self) -> bool {
            self.alive.get()
        }

        fn document_is_valid(&self) -> bool {
            self.document_valid.get()
        }

        fn visibility(&self) -> Visibility {
            self.visibility.get()
        }

        fn render_frame_host_is_active(&self) -> bool {
            self.document_valid.get() && self.frame_active.get()
        }

        fn tab_state_allows_show(&self) -> bool {
            !self.has_delegate.get() || self.tab_active.get()
        }
    }

    /// `CreateWebContentsBasedCanceller()` of the fixture.
    fn create_for(
        state: &FakeWebContents,
        condition: CancelCondition,
    ) -> Option<WebContentsBasedCanceller> {
        WebContentsBasedCanceller::create(Some(state), condition, test_min_window_size())
    }

    /// The callback of `TestFuture<void>`: it records that it ran.
    fn cancel_flag() -> (Rc<Cell<bool>>, Box<dyn FnOnce()>) {
        let flag = Rc::new(Cell::new(false));
        let inner = flag.clone();
        (flag, Box::new(move || inner.set(true)))
    }

    #[test]
    fn create_active_visible() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            assert!(create_for(&state, condition).is_some(), "{condition:?}");
        }
    }

    #[test]
    fn create_inactive() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            state.enter_back_forward_cache();
            let created = create_for(&state, condition).is_some();
            match condition {
                CancelCondition::ActiveState | CancelCondition::Visibility => {
                    assert!(!created, "{condition:?}");
                }
                CancelCondition::WindowSize => assert!(created, "{condition:?}"),
            }
        }
    }

    #[test]
    fn create_hidden() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            state.set_visibility(Visibility::HIDDEN);
            let created = create_for(&state, condition).is_some();
            match condition {
                CancelCondition::ActiveState | CancelCondition::WindowSize => {
                    assert!(created, "{condition:?}");
                }
                CancelCondition::Visibility => assert!(!created, "{condition:?}"),
            }
        }
    }

    #[test]
    fn create_occluded() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            state.set_visibility(Visibility::OCCLUDED);
            let created = create_for(&state, condition).is_some();
            match condition {
                CancelCondition::ActiveState | CancelCondition::WindowSize => {
                    assert!(created, "{condition:?}");
                }
                // "Dialog was allowed for an OCCLUDED WebContents."
                CancelCondition::Visibility => assert!(!created, "{condition:?}"),
            }
        }
    }

    #[test]
    fn become_inactive() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            state.enter_back_forward_cache();
            ac.on_render_frame_host_state_changed(&state);
            match condition {
                CancelCondition::ActiveState | CancelCondition::Visibility => {
                    assert!(cancelled.get(), "{condition:?}");
                }
                CancelCondition::WindowSize => assert!(!cancelled.get(), "{condition:?}"),
            }
        }
    }

    #[test]
    fn become_hidden() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            state.set_visibility(Visibility::HIDDEN);
            ac.on_visibility_changed(Visibility::HIDDEN);
            // Linux and ChromeOS cancel when the tab is hidden.
            match condition {
                CancelCondition::Visibility => assert!(cancelled.get(), "{condition:?}"),
                CancelCondition::ActiveState | CancelCondition::WindowSize => {
                    assert!(!cancelled.get(), "{condition:?}");
                }
            }
        }
    }

    #[test]
    fn become_occluded() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            state.set_visibility(Visibility::OCCLUDED);
            ac.on_visibility_changed(Visibility::OCCLUDED);
            // "The file picker remains visible over a foreign foreground window,
            // enabling origin spoofing."
            match condition {
                CancelCondition::Visibility => assert!(cancelled.get(), "{condition:?}"),
                CancelCondition::ActiveState | CancelCondition::WindowSize => {
                    assert!(!cancelled.get(), "{condition:?}");
                }
            }
        }
    }

    #[test]
    fn inactive_before_setting_callback() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            state.enter_back_forward_cache();
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            match condition {
                CancelCondition::ActiveState | CancelCondition::Visibility => {
                    assert!(cancelled.get(), "{condition:?}");
                }
                CancelCondition::WindowSize => assert!(!cancelled.get(), "{condition:?}"),
            }
        }
    }

    #[test]
    fn hidden_before_setting_callback() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            state.set_visibility(Visibility::HIDDEN);
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            match condition {
                CancelCondition::Visibility => assert!(cancelled.get(), "{condition:?}"),
                CancelCondition::ActiveState | CancelCondition::WindowSize => {
                    assert!(!cancelled.get(), "{condition:?}");
                }
            }
        }
    }

    #[test]
    fn occluded_before_setting_callback() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            state.set_visibility(Visibility::OCCLUDED);
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            match condition {
                CancelCondition::Visibility => assert!(cancelled.get(), "{condition:?}"),
                CancelCondition::ActiveState | CancelCondition::WindowSize => {
                    assert!(!cancelled.get(), "{condition:?}");
                }
            }
        }
    }

    #[test]
    fn create_small() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            state.set_view_size(Size::new(100, 100));
            let created = create_for(&state, condition).is_some();
            match condition {
                CancelCondition::ActiveState => assert!(created, "{condition:?}"),
                CancelCondition::Visibility | CancelCondition::WindowSize => {
                    assert!(!created, "{condition:?}");
                }
            }
        }
    }

    #[test]
    fn become_small() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            state.set_view_size(Size::new(100, 100));
            ac.on_primary_main_frame_was_resized(&state);
            match condition {
                CancelCondition::ActiveState => assert!(!cancelled.get(), "{condition:?}"),
                CancelCondition::Visibility | CancelCondition::WindowSize => {
                    assert!(cancelled.get(), "{condition:?}");
                }
            }
        }
    }

    #[test]
    fn small_before_setting_callback() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            state.set_view_size(Size::new(100, 100));
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            match condition {
                CancelCondition::ActiveState => assert!(!cancelled.get(), "{condition:?}"),
                CancelCondition::Visibility | CancelCondition::WindowSize => {
                    assert!(cancelled.get(), "{condition:?}");
                }
            }
        }
    }

    /// "Tests that destroying does not call the callback."
    #[test]
    fn destroy() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            drop(ac);
            state.enter_back_forward_cache();
            assert!(!cancelled.get(), "{condition:?}");
        }
    }

    #[test]
    fn observed_subframe_deleted() {
        for condition in CONDITIONS {
            // The observed document is the subframe.
            let subframe = FakeWebContents::new();
            let mut ac = create_for(&subframe, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&subframe, callback);
            subframe.detach_document();
            ac.on_render_frame_deleted(&subframe, true);
            match condition {
                CancelCondition::ActiveState | CancelCondition::Visibility => {
                    assert!(cancelled.get(), "{condition:?}");
                }
                CancelCondition::WindowSize => assert!(!cancelled.get(), "{condition:?}"),
            }
        }
    }

    #[test]
    fn unrelated_subframe_deleted() {
        for condition in CONDITIONS {
            let main = FakeWebContents::new();
            let mut ac = create_for(&main, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&main, callback);
            // Another frame is detached: the observed document is still alive.
            ac.on_render_frame_deleted(&main, false);
            assert!(!cancelled.get(), "{condition:?}");
        }
    }

    #[test]
    fn web_contents_destroyed() {
        for condition in CONDITIONS {
            let state = FakeWebContents::new();
            let mut ac = create_for(&state, condition).expect("the conditions hold");
            let (cancelled, callback) = cancel_flag();
            ac.set_cancel_callback_for(&state, callback);
            state.destroy();
            ac.on_web_contents_destroyed();
            match condition {
                CancelCondition::ActiveState | CancelCondition::Visibility => {
                    assert!(cancelled.get(), "{condition:?}");
                }
                CancelCondition::WindowSize => assert!(!cancelled.get(), "{condition:?}"),
            }
        }
    }

    #[test]
    fn height_only_violation() {
        let state = FakeWebContents::new();
        state.set_view_size(Size::new(500, 200));
        assert!(is_window_too_small(Some(&state), test_min_window_size()));
        assert!(is_window_too_small_for(&state, test_min_window_size()));
    }

    #[test]
    fn web_ui_exempt_from_size_check() {
        let state = FakeWebContents::new();
        *state.committed_url.borrow_mut() = gurl("chrome://test");
        state.set_view_size(Size::new(100, 100));
        assert!(!is_window_too_small(Some(&state), test_min_window_size()));
    }

    #[test]
    fn privileged_web_contents_exempt_from_size_check() {
        let privileged = FakeWebContents::new();
        privileged.privileged.set(true);
        *privileged.committed_url.borrow_mut() = gurl("https://example.com");
        privileged.set_view_size(Size::new(100, 100));
        assert!(!is_window_too_small(
            Some(&privileged),
            test_min_window_size()
        ));
    }

    #[test]
    fn narrowed_web_contents_in_normal_top_level_window_allowed() {
        let state = FakeWebContents::new();
        state.has_delegate.set(true);
        state.window_size.set(Some(Size::new(800, 600)));
        state.set_view_size(Size::new(200, 600));
        assert!(!is_window_too_small(Some(&state), test_min_window_size()));
        // The window of the delegate is the top-level window, not the narrowed view.
        assert_eq!(get_top_level_window_size(Some(&state)), Size::new(800, 600));
        state.has_delegate.set(false);
    }

    #[test]
    fn empty_min_window_size_allows_small_window() {
        let state = FakeWebContents::new();
        state.set_view_size(Size::new(100, 100));
        assert!(!is_window_too_small(Some(&state), Size::default()));
    }

    #[test]
    fn zero_size_window_is_too_small() {
        let state = FakeWebContents::new();
        state.set_view_size(Size::default());
        assert!(is_window_too_small(Some(&state), test_min_window_size()));
    }

    /// Without a delegate window, and with an empty web contents, the size is the
    /// size of the view of the primary main frame.
    #[test]
    fn top_level_window_size_falls_back_to_the_view() {
        let state = FakeWebContents::new();
        state.contents_size.set(Size::default());
        state.view_size.set(Size::new(300, 200));
        assert_eq!(get_top_level_window_size(Some(&state)), Size::new(300, 200));
        assert!(is_window_too_small(Some(&state), test_min_window_size()));
    }

    #[test]
    fn window_size_condition_ignores_the_frame_events() {
        let state = FakeWebContents::new();
        let mut canceller =
            WebContentsBasedCanceller::new(CancelCondition::WindowSize, Size::new(100, 100));
        let (cancelled, callback) = cancel_flag();
        canceller.set_cancel_callback_for(&state, callback);
        canceller.on_web_contents_destroyed();
        canceller.on_render_frame_deleted(&state, true);
        assert!(!cancelled.get());
        assert_eq!(canceller.condition(), CancelCondition::WindowSize);
        assert_eq!(canceller.min_window_size(), Size::new(100, 100));
        let shared = Rc::new(RefCell::new(0));
        let counter = shared.clone();
        canceller.set_cancel_callback(Box::new(move || *counter.borrow_mut() += 1));
        canceller.run_cancel_callback();
        assert_eq!(*shared.borrow(), 1);
    }
}

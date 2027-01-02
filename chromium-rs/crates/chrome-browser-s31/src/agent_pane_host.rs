// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/agents/agent_pane_host.{h,cc}`.
//!
//! `AgentPaneHost` is the interface that a window uses to show agent panes in
//! its side panel. The C++ class is an `UnownedUserData` that the window
//! registers in its `UnownedUserDataHost`. Here the registration is
//! `AgentPaneHostRegistration`, which holds the `ScopedUnownedUserData` guard.
//! The implementation keeps its own `Rc`, and the registration gets a `Weak`.
//!
//! The four virtual methods are pure in C++, so the trait has no default body.
//! `agent_pane_host_from` is `AgentPaneHost::From`.

use std::rc::{Rc, Weak};

use chrome_browser_s8::ui::browser_window::public::browser_window_interface::BrowserWindowInterface;
use content_public_s3::web_contents::WebContents;
use ui_base_s3::scoped_unowned_user_data::{ScopedUnownedUserData, UserData};
use ui_base_s3::unowned_user_data_host::UnownedUserDataHost;

/// `AgentPaneFocusBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentPaneFocusBehavior {
    /// `kPreserve`: the focus stays where it is.
    Preserve,
    /// `kFocus`: the pane takes the focus.
    Focus,
}

/// `AgentPaneHost`: the side panel of one window, as seen by the agent panes.
pub trait AgentPaneHost: UserData {
    /// `DetachPaneWebContents`: synchronously detaches `web_contents` from the
    /// side-panel view of this window and clears any delegate that points to
    /// this host. It does not call back into the pane manager.
    fn detach_pane_web_contents<W: WebContents + ?Sized>(&self, web_contents: &W);

    /// `SyncSidePanelToActiveTab`: synchronously updates the side panel to match
    /// the bound pane of the active tab, showing, swapping or hiding it as needed.
    fn sync_side_panel_to_active_tab(&self, focus_behavior: AgentPaneFocusBehavior);

    /// `IsDisplayingPane`: whether `pane_id` is shown (and not hiding) in the
    /// side panel.
    fn is_displaying_pane(&self, pane_id: &str) -> bool;

    /// `IsPaneShadowed`: whether `pane_id` was replaced in the side panel by
    /// another entry and has not been shown again since.
    fn is_pane_shadowed(&self, pane_id: &str) -> bool;
}

/// `AgentPaneHost::From(browser)`: the host that the window registered, or
/// `None` if there is no browser or no host.
pub fn agent_pane_host_from<B, T>(browser: Option<&B>) -> Option<Rc<T>>
where
    B: BrowserWindowInterface + ?Sized,
    T: AgentPaneHost,
{
    browser.and_then(|browser| T::get(browser.get_unowned_user_data_host()))
}

/// The registration of an `AgentPaneHost` in its window: the member
/// `scoped_unowned_user_data_` of the C++ class. It is the guard that keeps the
/// value registered in the host, and it ends when it is dropped.
pub type AgentPaneHostRegistration<T> = ScopedUnownedUserData<T>;

/// `AgentPaneHost(UnownedUserDataHost& host)`: registers `this`, which is the
/// `Weak` value, in `host`.
pub fn register_agent_pane_host<T: AgentPaneHost>(
    host: Rc<UnownedUserDataHost>,
    this: Weak<T>,
) -> AgentPaneHostRegistration<T> {
    ScopedUnownedUserData::new(host, this)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A side panel that shows one pane. It records the calls it gets.
    struct FakePaneHost {
        shown: RefCell<Vec<String>>,
        focus_calls: RefCell<Vec<AgentPaneFocusBehavior>>,
    }

    ui_base_s3::user_data!(FakePaneHost);

    impl AgentPaneHost for FakePaneHost {
        fn detach_pane_web_contents<W: WebContents + ?Sized>(&self, _web_contents: &W) {}

        fn sync_side_panel_to_active_tab(&self, focus_behavior: AgentPaneFocusBehavior) {
            self.focus_calls.borrow_mut().push(focus_behavior);
        }

        fn is_displaying_pane(&self, pane_id: &str) -> bool {
            self.shown.borrow().iter().any(|shown| shown == pane_id)
        }

        fn is_pane_shadowed(&self, _pane_id: &str) -> bool {
            false
        }
    }

    fn new_host() -> Rc<FakePaneHost> {
        Rc::new(FakePaneHost {
            shown: RefCell::new(vec!["bookmarks".to_string()]),
            focus_calls: RefCell::new(Vec::new()),
        })
    }

    #[test]
    fn registration_is_visible_until_dropped() {
        let window_host = Rc::new(UnownedUserDataHost::new());
        let pane_host = new_host();
        let registration = register_agent_pane_host(window_host.clone(), Rc::downgrade(&pane_host));
        assert!(ScopedUnownedUserData::<FakePaneHost>::get(&window_host).is_some());
        drop(registration);
        assert!(ScopedUnownedUserData::<FakePaneHost>::get(&window_host).is_none());
    }

    #[test]
    fn fake_host_answers_pane_queries() {
        let host = new_host();
        assert!(host.is_displaying_pane("bookmarks"));
        assert!(!host.is_displaying_pane("extension"));
        assert!(!host.is_pane_shadowed("bookmarks"));
        host.sync_side_panel_to_active_tab(AgentPaneFocusBehavior::Focus);
        host.sync_side_panel_to_active_tab(AgentPaneFocusBehavior::Preserve);
        assert_eq!(
            *host.focus_calls.borrow(),
            vec![
                AgentPaneFocusBehavior::Focus,
                AgentPaneFocusBehavior::Preserve
            ]
        );
    }
}

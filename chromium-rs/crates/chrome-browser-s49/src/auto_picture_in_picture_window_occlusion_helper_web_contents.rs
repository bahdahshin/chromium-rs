// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/picture_in_picture/auto_picture_in_picture_window_occlusion_helper_web_contents.{h,cc}`.
//!
//! The helper tracks the window occlusion of a WebContents from its visibility.
//! The C++ class is a `WebContentsObserver`. Here the caller connects it: the
//! WebContents calls [`AutoPictureInPictureWindowOcclusionHelperWebContents::on_visibility_changed`]
//! when its visibility changes, as `OnVisibilityChanged()` is called in C++.
//! The C++ constructor that subscribes to the WebContents is not ported, since
//! the subscription is a registration of the caller.
//!
//! `base::Unretained` and the `WebContentsObserver` base are not needed here: the
//! base class is [`AutoPictureInPictureWindowOcclusionHelperBase`], which holds
//! the observed WebContents and the callback.

use std::rc::Rc;

use chrome_browser_s17::auto_picture_in_picture_window_occlusion_helper_base::{
    AutoPictureInPictureWindowOcclusionHelper, AutoPictureInPictureWindowOcclusionHelperBase,
    OcclusionState, OcclusionStateChangedCallback, WebContentsRef,
};
use content_public_s2::visibility::Visibility;

/// The part of `content::WebContents` that this helper calls: `GetVisibility()`.
pub trait VisibleWebContents: WebContentsRef {
    /// `GetVisibility()`.
    fn get_visibility(&self) -> Visibility;
}

/// Tracks the window occlusion of a WebContents by listening for its visibility
/// changes. On the platforms where it is used, it detects both occlusion by
/// another Chrome window and occlusion by another application's window.
pub struct AutoPictureInPictureWindowOcclusionHelperWebContents {
    base: AutoPictureInPictureWindowOcclusionHelperBase,
    is_observing: bool,
    current_visibility: Visibility,
}

impl AutoPictureInPictureWindowOcclusionHelperWebContents {
    /// Creates the helper. The current visibility is read from `web_contents`.
    pub fn new<W: VisibleWebContents + 'static>(
        web_contents: Rc<W>,
        callback: OcclusionStateChangedCallback,
    ) -> Self {
        let current_visibility = web_contents.get_visibility();
        Self {
            base: AutoPictureInPictureWindowOcclusionHelperBase::new(web_contents, callback),
            is_observing: false,
            current_visibility,
        }
    }

    /// `OnVisibilityChanged()`. Reports the new occlusion state if the helper is
    /// observing and the visibility has changed.
    pub fn on_visibility_changed(&mut self, visibility: Visibility) {
        if self.current_visibility == visibility {
            return;
        }
        self.current_visibility = visibility;
        if self.is_observing {
            self.base.run_callback(self.get_occlusion_state());
        }
    }

    /// The observed WebContents, through the base class.
    pub fn get_observed_web_contents(&self) -> &Rc<dyn WebContentsRef> {
        self.base.get_observed_web_contents()
    }
}

/// `AutoPictureInPictureWindowOcclusionHelperBase::CreatePlatformHelper()` for
/// this platform: the helper for `web_contents`.
pub fn create_platform_helper<W: VisibleWebContents + 'static>(
    web_contents: Rc<W>,
    callback: OcclusionStateChangedCallback,
) -> Box<dyn AutoPictureInPictureWindowOcclusionHelper> {
    Box::new(AutoPictureInPictureWindowOcclusionHelperWebContents::new(
        web_contents,
        callback,
    ))
}

impl AutoPictureInPictureWindowOcclusionHelper
    for AutoPictureInPictureWindowOcclusionHelperWebContents
{
    fn start_observing(&mut self) {
        if self.is_observing {
            return;
        }
        self.is_observing = true;
        // The helper already observes the WebContents, so there is nothing else to do.
    }

    fn stop_observing(&mut self) {
        if !self.is_observing {
            return;
        }
        self.is_observing = false;
        // The helper keeps observing the WebContents, so there is nothing else to do.
    }

    fn get_occlusion_state(&self) -> OcclusionState {
        match self.current_visibility {
            Visibility::VISIBLE => OcclusionState::Visible,
            Visibility::OCCLUDED => OcclusionState::Occluded,
            Visibility::HIDDEN => OcclusionState::Hidden,
        }
    }
}

impl Drop for AutoPictureInPictureWindowOcclusionHelperWebContents {
    /// The C++ destructor calls `StopObserving()`.
    fn drop(&mut self) {
        self.stop_observing();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct FakeWebContents {
        visibility: Cell<Visibility>,
    }

    impl WebContentsRef for FakeWebContents {}

    impl VisibleWebContents for FakeWebContents {
        fn get_visibility(&self) -> Visibility {
            self.visibility.get()
        }
    }

    /// A callback that records the states that it is given.
    fn recording_callback() -> (
        OcclusionStateChangedCallback,
        Rc<RefCell<Vec<OcclusionState>>>,
    ) {
        let states = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&states);
        let callback: OcclusionStateChangedCallback =
            Rc::new(move |state| recorded.borrow_mut().push(state));
        (callback, states)
    }

    fn web_contents(visibility: Visibility) -> Rc<FakeWebContents> {
        Rc::new(FakeWebContents {
            visibility: Cell::new(visibility),
        })
    }

    #[test]
    fn initial_state_is_the_visibility_of_the_web_contents() {
        let (callback, _) = recording_callback();
        let helper = AutoPictureInPictureWindowOcclusionHelperWebContents::new(
            web_contents(Visibility::OCCLUDED),
            callback,
        );
        assert_eq!(helper.get_occlusion_state(), OcclusionState::Occluded);
    }

    #[test]
    fn visibility_maps_to_occlusion_state() {
        let cases = [
            (Visibility::VISIBLE, OcclusionState::Visible),
            (Visibility::OCCLUDED, OcclusionState::Occluded),
            (Visibility::HIDDEN, OcclusionState::Hidden),
        ];
        for (visibility, expected) in cases {
            let (callback, _) = recording_callback();
            let helper = AutoPictureInPictureWindowOcclusionHelperWebContents::new(
                web_contents(visibility),
                callback,
            );
            assert_eq!(helper.get_occlusion_state(), expected);
        }
    }

    #[test]
    fn changes_are_reported_only_while_observing() {
        let (callback, states) = recording_callback();
        let mut helper = AutoPictureInPictureWindowOcclusionHelperWebContents::new(
            web_contents(Visibility::VISIBLE),
            callback,
        );

        helper.on_visibility_changed(Visibility::HIDDEN);
        assert!(states.borrow().is_empty());
        assert_eq!(helper.get_occlusion_state(), OcclusionState::Hidden);

        helper.start_observing();
        helper.on_visibility_changed(Visibility::OCCLUDED);
        assert_eq!(*states.borrow(), vec![OcclusionState::Occluded]);

        // The same visibility again is not a change.
        helper.on_visibility_changed(Visibility::OCCLUDED);
        assert_eq!(*states.borrow(), vec![OcclusionState::Occluded]);

        helper.stop_observing();
        helper.on_visibility_changed(Visibility::VISIBLE);
        assert_eq!(*states.borrow(), vec![OcclusionState::Occluded]);
        assert_eq!(helper.get_occlusion_state(), OcclusionState::Visible);
    }

    #[test]
    fn start_and_stop_are_idempotent() {
        let (callback, states) = recording_callback();
        let mut helper = AutoPictureInPictureWindowOcclusionHelperWebContents::new(
            web_contents(Visibility::VISIBLE),
            callback,
        );
        helper.start_observing();
        helper.start_observing();
        helper.on_visibility_changed(Visibility::HIDDEN);
        assert_eq!(*states.borrow(), vec![OcclusionState::Hidden]);

        helper.stop_observing();
        helper.stop_observing();
        helper.on_visibility_changed(Visibility::VISIBLE);
        assert_eq!(*states.borrow(), vec![OcclusionState::Hidden]);
    }
}

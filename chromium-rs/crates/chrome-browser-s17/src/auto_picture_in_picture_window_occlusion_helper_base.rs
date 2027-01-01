// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Base of the helpers that observe the window occlusion for auto
//! picture-in-picture (`AutoPictureInPictureWindowOcclusionHelperBase`).
//!
//! The platform helper is created by `create_platform_helper`, which the caller
//! passes to `create`: the C++ declares it and defines it in the platform file.

use std::cell::RefCell;
use std::rc::Rc;

/// `content::WebContents`, as far as the helpers hold it: they only keep the
/// pointer and pass it on to the platform code.
pub trait WebContentsRef {}

/// The occlusion of the window of the observed WebContents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OcclusionState {
    /// The window is visible to the user.
    Visible,
    /// The window is blocked by another window.
    Occluded,
    /// The window is hidden from the user, for example minimized.
    Hidden,
}

/// `OcclusionStateChangedCallback`, a repeating callback.
pub type OcclusionStateChangedCallback = Rc<dyn Fn(OcclusionState)>;

/// `FactoryCallback`: creates a helper in place of the platform one.
pub type FactoryCallback = Rc<
    dyn Fn(
        Rc<dyn WebContentsRef>,
        OcclusionStateChangedCallback,
    ) -> Box<dyn AutoPictureInPictureWindowOcclusionHelper>,
>;

/// The interface of a helper. The platform helpers implement it.
pub trait AutoPictureInPictureWindowOcclusionHelper {
    /// Starts observing the window for occlusion state changes.
    fn start_observing(&mut self);

    /// Stops observing.
    fn stop_observing(&mut self);

    /// Returns the current occlusion state.
    fn get_occlusion_state(&self) -> OcclusionState;
}

thread_local! {
    static FACTORY_FOR_TESTING: RefCell<Option<FactoryCallback>> = const { RefCell::new(None) };
}

/// `GetFactoryCallback()`: the factory that the tests set, if any.
fn get_factory_callback() -> Option<FactoryCallback> {
    FACTORY_FOR_TESTING.with(|factory| factory.borrow().clone())
}

/// `SetFactoryForTesting`. `None` removes the factory.
pub fn set_factory_for_testing(factory: Option<FactoryCallback>) {
    FACTORY_FOR_TESTING.with(|slot| *slot.borrow_mut() = factory);
}

/// The state that every helper keeps: the observed WebContents and the
/// callback that reports the occlusion state.
pub struct AutoPictureInPictureWindowOcclusionHelperBase {
    web_contents: Rc<dyn WebContentsRef>,
    callback: Option<OcclusionStateChangedCallback>,
}

impl AutoPictureInPictureWindowOcclusionHelperBase {
    pub fn new(
        web_contents: Rc<dyn WebContentsRef>,
        callback: OcclusionStateChangedCallback,
    ) -> Self {
        Self {
            web_contents,
            callback: Some(callback),
        }
    }

    /// `Create`: the factory of the tests when one is set, and the platform
    /// helper otherwise.
    pub fn create(
        web_contents: Rc<dyn WebContentsRef>,
        callback: OcclusionStateChangedCallback,
        create_platform_helper: impl FnOnce(
            Rc<dyn WebContentsRef>,
            OcclusionStateChangedCallback,
        )
            -> Box<dyn AutoPictureInPictureWindowOcclusionHelper>,
    ) -> Box<dyn AutoPictureInPictureWindowOcclusionHelper> {
        match get_factory_callback() {
            Some(factory) => factory(web_contents, callback),
            None => create_platform_helper(web_contents, callback),
        }
    }

    /// `RunCallback`: reports the state, when there is a callback.
    pub fn run_callback(&self, occlusion_state: OcclusionState) {
        if let Some(callback) = &self.callback {
            callback(occlusion_state);
        }
    }

    /// `GetObservedWebContents`.
    pub fn get_observed_web_contents(&self) -> &Rc<dyn WebContentsRef> {
        &self.web_contents
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct FakeWebContents;

    impl WebContentsRef for FakeWebContents {}

    struct FakeHelper {
        state: OcclusionState,
        observing: Rc<Cell<bool>>,
    }

    impl AutoPictureInPictureWindowOcclusionHelper for FakeHelper {
        fn start_observing(&mut self) {
            self.observing.set(true);
        }
        fn stop_observing(&mut self) {
            self.observing.set(false);
        }
        fn get_occlusion_state(&self) -> OcclusionState {
            self.state
        }
    }

    #[test]
    fn run_callback_reports_the_state() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        let base = AutoPictureInPictureWindowOcclusionHelperBase::new(
            Rc::new(FakeWebContents),
            Rc::new(move |state| sink.borrow_mut().push(state)),
        );
        base.run_callback(OcclusionState::Occluded);
        base.run_callback(OcclusionState::Hidden);
        assert_eq!(
            *seen.borrow(),
            vec![OcclusionState::Occluded, OcclusionState::Hidden]
        );
    }

    #[test]
    fn observed_web_contents_is_kept() {
        let web_contents: Rc<dyn WebContentsRef> = Rc::new(FakeWebContents);
        let base = AutoPictureInPictureWindowOcclusionHelperBase::new(
            Rc::clone(&web_contents),
            Rc::new(|_| {}),
        );
        assert!(Rc::ptr_eq(base.get_observed_web_contents(), &web_contents));
    }

    #[test]
    fn create_uses_the_platform_helper_without_a_factory() {
        set_factory_for_testing(None);
        let helper = AutoPictureInPictureWindowOcclusionHelperBase::create(
            Rc::new(FakeWebContents),
            Rc::new(|_| {}),
            |_, _| {
                Box::new(FakeHelper {
                    state: OcclusionState::Visible,
                    observing: Rc::new(Cell::new(false)),
                })
            },
        );
        assert_eq!(helper.get_occlusion_state(), OcclusionState::Visible);
    }

    #[test]
    fn create_uses_the_factory_for_testing_when_set() {
        let observing = Rc::new(Cell::new(false));
        let factory_observing = Rc::clone(&observing);
        set_factory_for_testing(Some(Rc::new(move |_, _| {
            Box::new(FakeHelper {
                state: OcclusionState::Hidden,
                observing: Rc::clone(&factory_observing),
            })
        })));
        let mut helper = AutoPictureInPictureWindowOcclusionHelperBase::create(
            Rc::new(FakeWebContents),
            Rc::new(|_| {}),
            |_, _| panic!("the platform helper must not be used"),
        );
        helper.start_observing();
        assert!(observing.get());
        assert_eq!(helper.get_occlusion_state(), OcclusionState::Hidden);
        helper.stop_observing();
        assert!(!observing.get());
        set_factory_for_testing(None);
    }
}

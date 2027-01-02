// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/picture_in_picture/auto_picture_in_picture_tab_observer_helper_base.{h,cc}`.
//!
//! The `WebContents` of the C++ is the generic type `W`, given by reference.
//! The C++ `raw_ptr` is not owning, and the reference is not either. The
//! factory `Create` is defined per platform in other files, and is not here.

/// `AutoPictureInPictureTabObserverHelperBase::ActivatedChangedCallback`:
/// `base::RepeatingCallback<void(bool is_tab_activated)>`.
pub type ActivatedChangedCallback<'a> = Box<dyn Fn(bool) + 'a>;

/// The state that every helper holds: the observed web contents and the
/// callback. The `raw_ptr` of the C++ is a reference here.
pub struct AutoPictureInPictureTabObserverHelperBase<'a, W: ?Sized> {
    web_contents: &'a W,
    callback: Option<ActivatedChangedCallback<'a>>,
}

impl<'a, W: ?Sized> AutoPictureInPictureTabObserverHelperBase<'a, W> {
    /// `AutoPictureInPictureTabObserverHelperBase(web_contents, callback)`.
    /// A `None` callback is a null `RepeatingCallback`.
    pub fn new(
        web_contents: &'a W,
        callback: Option<ActivatedChangedCallback<'a>>,
    ) -> AutoPictureInPictureTabObserverHelperBase<'a, W> {
        AutoPictureInPictureTabObserverHelperBase {
            web_contents,
            callback,
        }
    }

    /// `RunCallback(bool is_tab_activated)`: runs the callback if it is set.
    pub fn run_callback(&self, is_tab_activated: bool) {
        if let Some(callback) = &self.callback {
            callback(is_tab_activated);
        }
    }

    /// `GetObservedWebContents()`.
    pub fn get_observed_web_contents(&self) -> &'a W {
        self.web_contents
    }
}

/// The pure virtual part of `AutoPictureInPictureTabObserverHelperBase`. A
/// platform helper implements it.
pub trait AutoPictureInPictureTabObserverHelper<W: ?Sized> {
    /// Starts observing the tab model of the web contents given at construction.
    fn start_observing(&mut self);

    /// Stops observing.
    fn stop_observing(&mut self);

    /// Returns the web contents of the currently active tab in the observed
    /// model, or `None` if there is none.
    fn get_active_web_contents(&self) -> Option<&W>;

    /// Returns true if the observed tab is currently activated.
    fn is_tab_activated(&mut self) -> bool;
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn run_callback_passes_the_flag_when_set() {
        let web_contents = 7_u32;
        let seen = RefCell::new(Vec::new());
        let helper = AutoPictureInPictureTabObserverHelperBase::new(
            &web_contents,
            Some(Box::new(|activated| seen.borrow_mut().push(activated))),
        );
        helper.run_callback(true);
        helper.run_callback(false);
        assert_eq!(*seen.borrow(), vec![true, false]);
        assert_eq!(*helper.get_observed_web_contents(), 7);
    }

    #[test]
    fn run_callback_without_callback_does_nothing() {
        let web_contents = 1_u32;
        let helper: AutoPictureInPictureTabObserverHelperBase<'_, u32> =
            AutoPictureInPictureTabObserverHelperBase::new(&web_contents, None);
        helper.run_callback(true);
        assert_eq!(*helper.get_observed_web_contents(), 1);
    }
}

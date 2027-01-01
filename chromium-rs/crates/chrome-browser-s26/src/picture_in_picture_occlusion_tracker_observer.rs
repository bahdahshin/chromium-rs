// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/picture_in_picture/picture_in_picture_occlusion_tracker_observer.{h,cc}`.
//!
//! `views::Widget` and `PictureInPictureOcclusionObserver` are in no crate of
//! this tree, so they are type parameters. The C++ raw pointers are references
//! here, so they cannot be null.

/// `PictureInPictureOcclusionTrackerObserver`: pairs an occludable widget with
/// the observer of its occlusion.
#[derive(Debug)]
pub struct PictureInPictureOcclusionTrackerObserver<'a, Widget: ?Sized, Observer: ?Sized> {
    occludable_widget: &'a Widget,
    occlusion_observer: &'a Observer,
}

impl<'a, Widget: ?Sized, Observer: ?Sized>
    PictureInPictureOcclusionTrackerObserver<'a, Widget, Observer>
{
    /// The constructor: `occludable_widget` and `occlusion_observer`.
    pub fn new(
        occludable_widget: &'a Widget,
        occlusion_observer: &'a Observer,
    ) -> PictureInPictureOcclusionTrackerObserver<'a, Widget, Observer> {
        PictureInPictureOcclusionTrackerObserver {
            occludable_widget,
            occlusion_observer,
        }
    }

    /// `occludable_widget()`.
    pub fn occludable_widget(&self) -> &'a Widget {
        self.occludable_widget
    }

    /// `occlusion_observer()`.
    pub fn occlusion_observer(&self) -> &'a Observer {
        self.occlusion_observer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_both_references() {
        let widget = String::from("widget");
        let observer = 5_u8;
        let tracker = PictureInPictureOcclusionTrackerObserver::new(&widget, &observer);
        assert_eq!(tracker.occludable_widget(), "widget");
        assert_eq!(*tracker.occlusion_observer(), 5);
    }
}

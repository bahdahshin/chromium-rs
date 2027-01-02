// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/decoration/decoration_source.h` and `.cc`: the source of the decoration
//! (a nine-patch frame) that a window draws around its content.
//!
//! The C++ class is abstract, with `GetDetails` pure virtual, so it is a
//! trait. The callback that is told about a change, and its `Details` and
//! `Appearance` types, are plain values. The state that the C++ class keeps
//! (the callback) is a [`DecorationSourceBase`] that an implementation holds and
//! gives back through [`DecorationSource::base_mut`].
//!
//! The C++ class derives from `ui::SafeCastable`, which is not part of this
//! port: the trait does not carry the run-time cast.

use std::time::Duration;

use ui_gfx_s1::geometry::{Insets, Outsets};
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;

/// `decoration::DecorationSource::Appearance`: the nine-patch image and how it
/// is stretched and spaced.
#[derive(Clone, Default)]
pub struct Appearance {
    /// The image that is cut into a nine-patch frame.
    pub nine_patch_image: ImageSkia,
    /// The insets of the stretchable middle of the image.
    pub aperture_insets: Insets,
    /// The margins that the frame is drawn outside of.
    pub margins: Outsets,
}

impl PartialEq for Appearance {
    /// The images are equal when they are backed by the same object, as the
    /// C++ `BackedBySameObjectAs` compares them.
    fn eq(&self, other: &Self) -> bool {
        self.aperture_insets == other.aperture_insets
            && self.margins == other.margins
            && self
                .nine_patch_image
                .backed_by_same_object_as(&other.nine_patch_image)
    }
}

/// `decoration::DecorationSource::Details`: the appearance and the rectangle
/// that the decoration occludes.
#[derive(Clone, Default, PartialEq)]
pub struct Details {
    /// See [`Appearance`].
    pub appearance: Appearance,
    /// The rectangle that the decoration covers.
    pub occlusion_rect: Rect,
}

/// `DecorationSource::OnDetailsChangedCallback`: called with the cross-fade
/// duration, if there is one, when the details change.
pub type OnDetailsChangedCallback = Box<dyn FnMut(Option<Duration>)>;

/// The state of a `DecorationSource`: its details-changed callback.
#[derive(Default)]
pub struct DecorationSourceBase {
    on_details_changed_callback: Option<OnDetailsChangedCallback>,
}

impl DecorationSourceBase {
    /// `set_details_changed_callback(callback)`. `None` removes the callback.
    pub fn set_details_changed_callback(&mut self, callback: Option<OnDetailsChangedCallback>) {
        self.on_details_changed_callback = callback;
    }

    /// `NotifyDecorationChanged(cross_fade_duration)`: runs the callback, if
    /// there is one.
    pub fn notify_decoration_changed(&mut self, cross_fade_duration: Option<Duration>) {
        if let Some(callback) = self.on_details_changed_callback.as_mut() {
            callback(cross_fade_duration);
        }
    }
}

/// `decoration::DecorationSource`.
pub trait DecorationSource {
    /// The state of the source, which the default methods use.
    fn base_mut(&mut self) -> &mut DecorationSourceBase;

    /// `GetDetails(content_bounds, rounded_corners)`: the decoration for the
    /// content, or `None` if there is none.
    fn get_details(
        &mut self,
        content_bounds: &Rect,
        rounded_corners: &RoundedCornersF,
    ) -> Option<Details>;

    /// `set_details_changed_callback(callback)`.
    fn set_details_changed_callback(&mut self, callback: Option<OnDetailsChangedCallback>) {
        self.base_mut().set_details_changed_callback(callback);
    }

    /// `NotifyDecorationChanged(cross_fade_duration)`.
    fn notify_decoration_changed(&mut self, cross_fade_duration: Option<Duration>) {
        self.base_mut()
            .notify_decoration_changed(cross_fade_duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeSource {
        base: DecorationSourceBase,
        details: Option<Details>,
    }

    impl DecorationSource for FakeSource {
        fn base_mut(&mut self) -> &mut DecorationSourceBase {
            &mut self.base
        }

        fn get_details(
            &mut self,
            _content_bounds: &Rect,
            _rounded_corners: &RoundedCornersF,
        ) -> Option<Details> {
            self.details.clone()
        }
    }

    #[test]
    fn notify_without_a_callback_does_nothing() {
        let mut source = FakeSource::default();
        source.notify_decoration_changed(None);
    }

    #[test]
    fn notify_runs_the_callback_with_the_cross_fade_duration() {
        let mut source = FakeSource::default();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_clone = Rc::clone(&seen);
        source.set_details_changed_callback(Some(Box::new(move |duration| {
            seen_clone.borrow_mut().push(duration);
        })));

        source.notify_decoration_changed(None);
        source.notify_decoration_changed(Some(Duration::from_millis(250)));
        assert_eq!(*seen.borrow(), vec![None, Some(Duration::from_millis(250))]);
    }

    #[test]
    fn setting_no_callback_removes_the_callback() {
        let mut source = FakeSource::default();
        let calls = Rc::new(RefCell::new(0));
        let calls_clone = Rc::clone(&calls);
        source.set_details_changed_callback(Some(Box::new(move |_| {
            *calls_clone.borrow_mut() += 1;
        })));
        source.set_details_changed_callback(None);
        source.notify_decoration_changed(None);
        assert_eq!(*calls.borrow(), 0);
    }

    #[test]
    fn get_details_returns_what_the_source_holds() {
        let mut source = FakeSource::default();
        let bounds = Rect::default();
        let corners = RoundedCornersF::default();
        assert!(source.get_details(&bounds, &corners).is_none());

        let details = Details {
            appearance: Appearance::default(),
            occlusion_rect: Rect::default(),
        };
        source.details = Some(details.clone());
        assert!(source.get_details(&bounds, &corners) == Some(details));
    }

    #[test]
    fn appearance_equality_compares_insets_and_margins() {
        let a = Appearance::default();
        let mut b = a.clone();
        assert!(a == b);
        b.margins = Outsets::new(5);
        assert!(a != b);
        let mut c = a.clone();
        c.aperture_insets = Insets::new(3);
        assert!(a != c);
    }
}

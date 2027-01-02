// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/omnibox_icon_source.{h,cc}`.
//!
//! The process-wide source of omnibox icons. The default source renders no
//! icon. [`set_omnibox_icon_source_for_testing`] replaces the source until the
//! returned guard is dropped, as `base::AutoReset` does in the C++.
//!
//! Differences from the C++: the source is per thread, because the C++ global
//! is not thread-safe and an `Rc` cannot be shared between threads. The C++
//! `SkBitmap` is the [`Bitmap`] of `third_party_api`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_proto::third_party::omnibox_proto::icon_resource_ids::IconResourceIds;
use third_party_api::skia::{Bitmap, Color};

/// `OmniboxIconSource::Observer`.
pub trait OmniboxIconSourceObserver {
    /// The set of available icons changed.
    fn on_icons_changed(&self);
}

/// `omnibox::OmniboxIconSource`.
pub trait OmniboxIconSource {
    /// Returns the icon as a bitmap. Monochrome paths are painted in `tint_color`.
    fn render_bitmap(&self, id: IconResourceIds, size_px: i32, tint_color: Color)
        -> Option<Bitmap>;

    /// Returns whether the icon has its own colors, which `render_bitmap` keeps
    /// regardless of `tint_color`, so callers must not re-tint it. False for
    /// monochrome and unknown icons.
    fn is_multi_color(&self, id: IconResourceIds) -> bool;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn OmniboxIconSourceObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn OmniboxIconSourceObserver>);
}

/// `OmniboxIconSourceImpl`: the default source, which has no icons.
#[derive(Default)]
pub struct OmniboxIconSourceImpl {
    observers: ObserverList<dyn OmniboxIconSourceObserver>,
}

impl OmniboxIconSource for OmniboxIconSourceImpl {
    fn render_bitmap(
        &self,
        _id: IconResourceIds,
        _size_px: i32,
        _tint_color: Color,
    ) -> Option<Bitmap> {
        None
    }

    fn is_multi_color(&self, _id: IconResourceIds) -> bool {
        false
    }

    fn add_observer(&self, observer: &Rc<dyn OmniboxIconSourceObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn OmniboxIconSourceObserver>) {
        self.observers.remove(observer);
    }
}

thread_local! {
    /// `g_source_for_testing`: the source set by a test, if any.
    static SOURCE_FOR_TESTING: RefCell<Option<Rc<dyn OmniboxIconSource>>> =
        const { RefCell::new(None) };
    /// The default source, created on first use (`base::NoDestructor`).
    static DEFAULT_SOURCE: Rc<OmniboxIconSourceImpl> = Rc::new(OmniboxIconSourceImpl::default());
}

/// `omnibox::GetOmniboxIconSource()`: the test source if one is set, otherwise
/// the default source.
pub fn get_omnibox_icon_source() -> Rc<dyn OmniboxIconSource> {
    if let Some(source) = SOURCE_FOR_TESTING.with(|slot| slot.borrow().clone()) {
        return source;
    }
    DEFAULT_SOURCE.with(|source| Rc::clone(source) as Rc<dyn OmniboxIconSource>)
}

/// The guard of [`set_omnibox_icon_source_for_testing`]. Dropping it restores the
/// source that was in place before.
#[must_use]
pub struct ScopedOmniboxIconSourceForTesting {
    previous: Option<Rc<dyn OmniboxIconSource>>,
}

impl Drop for ScopedOmniboxIconSourceForTesting {
    fn drop(&mut self) {
        let previous = self.previous.take();
        SOURCE_FOR_TESTING.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// `omnibox::SetOmniboxIconSourceForTesting(source)`: makes `source` the icon
/// source until the returned guard is dropped.
pub fn set_omnibox_icon_source_for_testing(
    source: Rc<dyn OmniboxIconSource>,
) -> ScopedOmniboxIconSourceForTesting {
    let previous = SOURCE_FOR_TESTING.with(|slot| slot.borrow_mut().replace(source));
    ScopedOmniboxIconSourceForTesting { previous }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MockOmniboxIconSource`: a source that renders nothing.
    struct MockOmniboxIconSource;

    impl OmniboxIconSource for MockOmniboxIconSource {
        fn render_bitmap(
            &self,
            _id: IconResourceIds,
            _size_px: i32,
            _tint_color: Color,
        ) -> Option<Bitmap> {
            None
        }

        fn is_multi_color(&self, _id: IconResourceIds) -> bool {
            false
        }

        fn add_observer(&self, _observer: &Rc<dyn OmniboxIconSourceObserver>) {}

        fn remove_observer(&self, _observer: &Rc<dyn OmniboxIconSourceObserver>) {}
    }

    #[test]
    fn set_source_for_testing_is_scoped() {
        let default_source = get_omnibox_icon_source();
        let mock: Rc<dyn OmniboxIconSource> = Rc::new(MockOmniboxIconSource);
        {
            let _reset = set_omnibox_icon_source_for_testing(Rc::clone(&mock));
            assert!(Rc::ptr_eq(&get_omnibox_icon_source(), &mock));
        }
        assert!(Rc::ptr_eq(&get_omnibox_icon_source(), &default_source));
    }

    #[test]
    fn default_source_has_no_icons() {
        let source = get_omnibox_icon_source();
        assert!(source
            .render_bitmap(IconResourceIds::PLACE_WHITE, 16, 0xff00_0000)
            .is_none());
        assert!(!source.is_multi_color(IconResourceIds::PLACE_WHITE));
    }
}

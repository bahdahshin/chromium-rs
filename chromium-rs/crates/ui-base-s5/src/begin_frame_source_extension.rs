// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::BeginFrameSourceExtension`: a window's source of begin-frame signals.
//!
//! The C++ stores the source as a property of the window. Here the window
//! gives access to its property handler through `BeginFrameWindow`, and the
//! source is held as a shared `Rc<RefCell<dyn ...>>`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use ui_base_s1::class_property::{OwnedClassProperty, PropertyHandler};

/// `ui::BeginFrameSourceExtension::Delegate`.
pub trait BeginFrameSourceDelegate {
    /// Called for each begin frame. `ack_callback` gets true if the frame has
    /// damage.
    fn on_begin_frame(
        &mut self,
        frame_time: TimeTicks,
        deadline: TimeTicks,
        interval: TimeDelta,
        ack_callback: Box<dyn FnOnce(bool)>,
    );

    /// Called when the vsync interval changes. The default does nothing.
    fn on_vsync_interval_changed(&mut self, _timebase: TimeTicks, _interval: TimeDelta) {}
}

/// `ui::BeginFrameSourceExtension`.
pub trait BeginFrameSourceExtension {
    fn reset(&mut self);

    /// Sets the delegate that receives the begin frames. `None` removes it.
    fn set_delegate(
        &mut self,
        delegate: Option<std::rc::Weak<RefCell<dyn BeginFrameSourceDelegate>>>,
    );

    fn set_needs_begin_frame(&mut self, needs: bool);

    fn set_preferred_interval(&mut self, interval: TimeDelta);
}

/// The shared begin frame source of a window.
pub type SharedBeginFrameSource = Rc<RefCell<dyn BeginFrameSourceExtension>>;

/// `kBeginFrameSourceExtensionKey`.
pub const BEGIN_FRAME_SOURCE_EXTENSION_KEY: OwnedClassProperty<SharedBeginFrameSource> =
    OwnedClassProperty::new("ui::kBeginFrameSourceExtensionKey");

/// The part of `ui::PlatformWindow` that holds the properties.
pub trait BeginFrameWindow {
    fn property_handler(&self) -> &PropertyHandler;
    fn property_handler_mut(&mut self) -> &mut PropertyHandler;
}

/// `BeginFrameSourceExtension::SetBeginFrameSourceExtension`: registers `source`
/// on `window`.
///
/// # Panics
///
/// Panics if `source` is set and the window already has one, as the C++ CHECK
/// does.
pub fn set_begin_frame_source_extension<W: BeginFrameWindow + ?Sized>(
    window: &mut W,
    source: Option<SharedBeginFrameSource>,
) {
    assert!(
        source.is_none() || get_begin_frame_source_extension(window).is_none(),
        "a window has at most one begin frame source"
    );
    window
        .property_handler_mut()
        .set_owned_property(&BEGIN_FRAME_SOURCE_EXTENSION_KEY, source.map(Box::new));
}

/// `GetBeginFrameSourceExtension`: the source of `window`, if it has one.
pub fn get_begin_frame_source_extension<W: BeginFrameWindow + ?Sized>(
    window: &W,
) -> Option<SharedBeginFrameSource> {
    window
        .property_handler()
        .get_owned_property(&BEGIN_FRAME_SOURCE_EXTENSION_KEY)
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeSource {
        resets: usize,
    }

    impl BeginFrameSourceExtension for FakeSource {
        fn reset(&mut self) {
            self.resets += 1;
        }
        fn set_delegate(
            &mut self,
            _delegate: Option<std::rc::Weak<RefCell<dyn BeginFrameSourceDelegate>>>,
        ) {
        }
        fn set_needs_begin_frame(&mut self, _needs: bool) {}
        fn set_preferred_interval(&mut self, _interval: TimeDelta) {}
    }

    #[derive(Default)]
    struct FakeWindow {
        properties: PropertyHandler,
    }

    impl BeginFrameWindow for FakeWindow {
        fn property_handler(&self) -> &PropertyHandler {
            &self.properties
        }
        fn property_handler_mut(&mut self) -> &mut PropertyHandler {
            &mut self.properties
        }
    }

    fn source() -> SharedBeginFrameSource {
        Rc::new(RefCell::new(FakeSource::default()))
    }

    #[test]
    fn a_window_without_source_has_none() {
        let window = FakeWindow::default();
        assert!(get_begin_frame_source_extension(&window).is_none());
    }

    #[test]
    fn set_then_get_returns_the_same_source() {
        let mut window = FakeWindow::default();
        let shared = source();
        set_begin_frame_source_extension(&mut window, Some(Rc::clone(&shared)));
        let found = get_begin_frame_source_extension(&window);
        assert!(found.is_some_and(|found| Rc::ptr_eq(&found, &shared)));
    }

    #[test]
    fn clearing_the_source_removes_it() {
        let mut window = FakeWindow::default();
        set_begin_frame_source_extension(&mut window, Some(source()));
        set_begin_frame_source_extension(&mut window, None);
        assert!(get_begin_frame_source_extension(&window).is_none());
    }

    #[test]
    #[should_panic(expected = "at most one begin frame source")]
    fn a_second_source_panics() {
        let mut window = FakeWindow::default();
        set_begin_frame_source_extension(&mut window, Some(source()));
        set_begin_frame_source_extension(&mut window, Some(source()));
    }
}

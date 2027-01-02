// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/platform_window/wm/wm_drag_handler.h` and `.cc`: the interface that
//! starts and cancels a drag for a window manager, and the delegate that
//! receives the drag location.
//!
//! The C++ classes are pure virtual apart from the destructors and
//! `ShouldReleaseCaptureForDrag`, so they are traits. The types that no crate
//! generates are associated types: `mojom::DragOperation` and
//! `mojom::DragEventSource` of `ui/base/dragdrop/mojom`, `OSExchangeData`, and
//! the `NativeCursor` of the platform. `ui-gfx-s9`'s `wm_drop_handler` does the
//! same for `OSExchangeData`.
//!
//! The handler is stored as a window property, as a non-owning handle. See
//! `ui-gfx-s9`'s `platform_window_properties`. The C++ `GetWmDragHandler`
//! returns the handler of any type. Here the caller names the handler type, and
//! a handler of another type gives `None`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_base_s1::class_property::OwnedClassProperty;
use ui_events_s3::pointer_details::PointerId;
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::vector2d::Vector2d;
use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s1::native_ui_types::AcceleratedWidget;
use ui_gfx_s9::platform_window_properties::PlatformWindowProperties;

/// `ui::WmDragHandler::LocationDelegate`: told where the drag is, when a
/// platform draws the drag image itself.
pub trait LocationDelegate {
    /// `mojom::DragOperation`.
    type DragOperation;

    /// `OnDragLocationChanged(screen_point_px)`: called every time the drag
    /// location has changed.
    fn on_drag_location_changed(&mut self, screen_point_px: &Point);

    /// `OnDragOperationChanged(operation)`: called when the currently
    /// negotiated operation has changed.
    fn on_drag_operation_changed(&mut self, operation: Self::DragOperation);

    /// `GetDragWidget()`: the widget to ignore when finding the top window and
    /// dispatching mouse events, if there is one.
    fn get_drag_widget(&mut self) -> Option<AcceleratedWidget>;
}

/// `ui::WmDragHandler`.
pub trait WmDragHandler {
    /// `OSExchangeData`: the data that is dragged.
    type ExchangeData;
    /// `mojom::DragOperation`: the operations, and the one that is chosen.
    type DragOperation;
    /// `mojom::DragEventSource`: the event type that starts the drag.
    type DragEventSource;
    /// `gfx::NativeCursor`.
    type Cursor;

    /// `StartDrag(data, operations, source, touch_id, cursor, can_grab_pointer,
    /// drag_started_callback, drag_finished_callback, location_delegate)`.
    ///
    /// `operations` is a bitmask of the drag operations that the source
    /// allows. `drag_started_callback` runs if and only if the drag starts.
    /// `drag_finished_callback` runs with the chosen operation when the drag
    /// ends. Returns whether the drag ended without being cancelled.
    #[allow(clippy::too_many_arguments)]
    fn start_drag(
        &mut self,
        data: &Self::ExchangeData,
        operations: i32,
        source: Self::DragEventSource,
        touch_id: Option<PointerId>,
        cursor: Self::Cursor,
        can_grab_pointer: bool,
        drag_started_callback: Box<dyn FnOnce()>,
        drag_finished_callback: Box<dyn FnOnce(Self::DragOperation)>,
        location_delegate: Option<&mut dyn LocationDelegate<DragOperation = Self::DragOperation>>,
    ) -> bool;

    /// `CancelDrag()`.
    fn cancel_drag(&mut self);

    /// `UpdateDragImage(image, offset)`: an empty image hides the drag image,
    /// and a non-empty one shows it again. Only during a drag.
    fn update_drag_image(&mut self, image: &ImageSkia, offset: &Vector2d);

    /// `ShouldReleaseCaptureForDrag(data)`: whether capture is released before
    /// `start_drag`. Chrome expects it to be, so the default is true.
    fn should_release_capture_for_drag(&self, _data: &mut Self::ExchangeData) -> bool {
        true
    }
}

/// The key of the `WmDragHandler` property. Its value is a boxed
/// `Weak<RefCell<H>>`, where `H` is the handler type named by the caller.
static WM_DRAG_HANDLER_KEY: OwnedClassProperty<Box<dyn Any>> =
    OwnedClassProperty::new("WmDragHandler");

/// `SetWmDragHandler(platform_window, drag_handler)`. The window keeps a
/// non-owning handle. `None` removes it.
pub fn set_wm_drag_handler<H: ?Sized + 'static>(
    platform_window: &mut impl PlatformWindowProperties,
    drag_handler: Option<&Rc<RefCell<H>>>,
) {
    let value = drag_handler
        .map(|drag_handler| Box::new(Box::new(Rc::downgrade(drag_handler)) as Box<dyn Any>));
    platform_window
        .properties_mut()
        .set_owned_property(&WM_DRAG_HANDLER_KEY, value);
}

/// `GetWmDragHandler(platform_window)`. `None` if none is set, if it has been
/// dropped, or if it is not of type `H`.
pub fn get_wm_drag_handler<H: ?Sized + 'static>(
    platform_window: &impl PlatformWindowProperties,
) -> Option<Rc<RefCell<H>>> {
    let stored = platform_window
        .properties()
        .get_owned_property(&WM_DRAG_HANDLER_KEY)?;
    (**stored).downcast_ref::<Weak<RefCell<H>>>()?.upgrade()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_base_s1::class_property::PropertyHandler;
    use ui_gfx_s1::geometry::point::Point;

    #[derive(Default)]
    struct FakeWindow {
        properties: PropertyHandler,
    }

    impl PlatformWindowProperties for FakeWindow {
        fn properties(&self) -> &PropertyHandler {
            &self.properties
        }

        fn properties_mut(&mut self) -> &mut PropertyHandler {
            &mut self.properties
        }
    }

    /// Records the calls that it gets, as text.
    #[derive(Default)]
    struct FakeHandler {
        calls: Vec<String>,
    }

    impl WmDragHandler for FakeHandler {
        type ExchangeData = String;
        type DragOperation = u32;
        type DragEventSource = u32;
        type Cursor = u32;

        fn start_drag(
            &mut self,
            data: &String,
            operations: i32,
            source: u32,
            touch_id: Option<PointerId>,
            cursor: u32,
            can_grab_pointer: bool,
            drag_started_callback: Box<dyn FnOnce()>,
            drag_finished_callback: Box<dyn FnOnce(u32)>,
            location_delegate: Option<&mut dyn LocationDelegate<DragOperation = u32>>,
        ) -> bool {
            self.calls.push(format!(
                "start {data} {operations} {source} {touch_id:?} {cursor} {can_grab_pointer}"
            ));
            drag_started_callback();
            if let Some(delegate) = location_delegate {
                delegate.on_drag_location_changed(&Point::new(3, 4));
                delegate.on_drag_operation_changed(2);
                self.calls
                    .push(format!("widget {:?}", delegate.get_drag_widget()));
            }
            drag_finished_callback(2);
            true
        }

        fn cancel_drag(&mut self) {
            self.calls.push("cancel".to_string());
        }

        fn update_drag_image(&mut self, image: &ImageSkia, offset: &Vector2d) {
            self.calls
                .push(format!("image {} {:?}", image.is_null(), offset));
        }
    }

    /// Records the location and operation that the delegate is given.
    #[derive(Default)]
    struct FakeDelegate {
        location: Option<(i32, i32)>,
        operation: Option<u32>,
    }

    impl LocationDelegate for FakeDelegate {
        type DragOperation = u32;

        fn on_drag_location_changed(&mut self, screen_point_px: &Point) {
            self.location = Some((screen_point_px.x(), screen_point_px.y()));
        }

        fn on_drag_operation_changed(&mut self, operation: u32) {
            self.operation = Some(operation);
        }

        fn get_drag_widget(&mut self) -> Option<AcceleratedWidget> {
            Some(9)
        }
    }

    #[test]
    fn handler_is_none_until_set() {
        let window = FakeWindow::default();
        assert!(get_wm_drag_handler::<FakeHandler>(&window).is_none());
    }

    #[test]
    fn handler_set_on_window_is_returned_and_is_called() {
        let mut window = FakeWindow::default();
        let handler = Rc::new(RefCell::new(FakeHandler::default()));
        set_wm_drag_handler(&mut window, Some(&handler));

        let found = get_wm_drag_handler::<FakeHandler>(&window).expect("handler is set");
        assert!(Rc::ptr_eq(&found, &handler));
        found.borrow_mut().cancel_drag();
        assert_eq!(handler.borrow().calls, vec!["cancel".to_string()]);
    }

    #[test]
    fn handler_of_another_type_is_not_returned() {
        let mut window = FakeWindow::default();
        let handler = Rc::new(RefCell::new(FakeHandler::default()));
        set_wm_drag_handler(&mut window, Some(&handler));
        assert!(get_wm_drag_handler::<u8>(&window).is_none());
    }

    #[test]
    fn setting_none_removes_the_handler() {
        let mut window = FakeWindow::default();
        let handler = Rc::new(RefCell::new(FakeHandler::default()));
        set_wm_drag_handler(&mut window, Some(&handler));
        set_wm_drag_handler::<FakeHandler>(&mut window, None);
        assert!(get_wm_drag_handler::<FakeHandler>(&window).is_none());
    }

    #[test]
    fn dropped_handler_is_not_returned() {
        let mut window = FakeWindow::default();
        {
            let handler = Rc::new(RefCell::new(FakeHandler::default()));
            set_wm_drag_handler(&mut window, Some(&handler));
        }
        assert!(get_wm_drag_handler::<FakeHandler>(&window).is_none());
    }

    #[test]
    fn should_release_capture_defaults_to_true() {
        let handler = FakeHandler::default();
        let mut data = String::new();
        assert!(handler.should_release_capture_for_drag(&mut data));
    }

    #[test]
    fn start_drag_passes_the_arguments_and_runs_the_callbacks_in_order() {
        let mut handler = FakeHandler::default();
        let started = Rc::new(RefCell::new(Vec::new()));
        let finished = Rc::new(RefCell::new(None));
        let started_clone = Rc::clone(&started);
        let finished_clone = Rc::clone(&finished);
        let mut delegate = FakeDelegate::default();

        let ok = handler.start_drag(
            &"data".to_string(),
            5,
            1,
            Some(7),
            8,
            true,
            Box::new(move || started_clone.borrow_mut().push("started")),
            Box::new(move |operation| *finished_clone.borrow_mut() = Some(operation)),
            Some(&mut delegate),
        );

        assert!(ok);
        assert_eq!(*started.borrow(), vec!["started"]);
        assert_eq!(*finished.borrow(), Some(2));
        assert_eq!(delegate.location, Some((3, 4)));
        assert_eq!(delegate.operation, Some(2));
        assert_eq!(
            handler.calls,
            vec![
                "start data 5 1 Some(7) 8 true".to_string(),
                "widget Some(9)".to_string(),
            ]
        );
    }

    #[test]
    fn update_drag_image_sees_the_empty_flag() {
        let mut handler = FakeHandler::default();
        handler.update_drag_image(&ImageSkia::default(), &Vector2d::default());
        assert_eq!(
            handler.calls,
            vec![format!("image true {:?}", Vector2d::default())]
        );
    }
}

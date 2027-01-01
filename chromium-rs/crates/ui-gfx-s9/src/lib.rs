// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files. Each has a module of the same name.
//!
//! - `ui/gfx/text_utils.h` and `text_utils.cc`: [`text_utils`].
//! - `ui/gfx/break_list.h`: [`break_list`].
//! - `ui/gfx/delegated_ink_point.h` and `.cc`: [`delegated_ink_point`].
//! - `ui/gfx/mojom/linear_gradient_mojom_traits.h` and `.cc`: [`linear_gradient_mojom_traits`].
//! - `ui/gfx/mojom/overlay_transform_mojom_traits.h`: [`overlay_transform_mojom_traits`].
//! - `ui/gfx/mojom/transform_mojom_traits.h`: [`transform_mojom_traits`].
//! - `ui/events/back_gesture_event.h` and `.cc`: [`back_gesture_event`].
//! - `ui/events/devices/device_hotplug_event_observer.h`: [`device_hotplug_event_observer`].
//! - `ui/events/devices/gamepad_device.h` and `.cc`: [`gamepad_device`].
//! - `ui/events/platform/wayland/wayland_event_watcher_fdwatch.h` and `.cc`:
//!   [`wayland_event_watcher_fdwatch`].
//! - `ui/platform_window/extensions/workspace_extension.h` and `.cc`: [`workspace_extension`].
//! - `ui/platform_window/extensions/wayland_extension.h` and `.cc`: [`wayland_extension`].
//! - `ui/platform_window/wm/wm_drop_handler.h` and `.cc`: [`wm_drop_handler`].
//! - `ui/platform_window/wm/wm_move_resize_handler.h` and `.cc`: [`wm_move_resize_handler`].
//! - `components/image_fetcher/core/cache/image_metadata_store.h`: [`image_metadata_store`].
//! - `components/image_fetcher/core/cache/image_metadata_store_leveldb.h` and
//!   `.cc`: [`image_metadata_store_leveldb`].
//! - `components/image_fetcher/core/cache/proto/cached_image_metadata.proto`:
//!   [`cached_image_metadata_proto`]. `chromium-proto` does not generate it.
//!
//! The window properties of the `Set*` and `Get*` functions are in
//! [`platform_window_properties`]. Each property is an owned non-owning handle
//! (`Weak`), as the C++ property is an unowned pointer.
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared all of
//! its files with the C++ yet.
//!
//! ## Not ported
//!
//! - `UnionTraits<gfx::mojom::TransformDataDataView, gfx::Transform>::GetTag` and
//!   `axis_2d` in `transform_mojom_traits`. They need to know whether a
//!   `Transform` holds a full matrix, and what its axis transform is.
//!   `ui-gfx-s4` keeps `full_matrix` and `axis_2d` private and has no public
//!   accessor for them. These are the missing accessors for `missing_from_dependencies`:
//!   `Transform::full_matrix` (a `bool`) and `Transform::axis_2d`
//!   (`&AxisTransform2d`) in `ui-gfx-s4`.
//! - `GetStringWidth` and `GetStringWidthF`. They are declared in the header,
//!   but their definitions are not in `text_utils.cc`. [`text_utils::StringWidth`]
//!   stands for them.
//!
//! ## Tests not ported
//!
//! The tests of `image_metadata_store_leveldb_unittest.cc` are all ported, in
//! `image_metadata_store_leveldb/tests.rs`, with the 32 `TEST_F` cases of
//! `CachedImageFetcherImageMetadataStoreLevelDBTest`.
//!
//! The tests of `text_utils_unittest.cc` and `break_list_unittest.cc` are all
//! ported. Their `TEST_P` cases are one test function each, which runs every
//! case in the same order and names the failing case in the message.
//!
//! `wayland_event_watcher_fdwatch.cc` has no unit test in the C++ tree. The tests
//! of [`wayland_event_watcher_fdwatch`] check the behaviour of the class with a
//! fake display and a fake run loop.
//!
//! ## Differences from the C++
//!
//! - ICU's `u_charType` is the trait [`text_utils::CharTypes`]. The text width
//!   is [`text_utils::StringWidth`]. `base::i18n::IsRTL()` is the parameter
//!   `is_rtl` of [`text_utils::maybe_flip_for_rtl`]. The UTF-16 iterator of
//!   `base::i18n` is a private helper of `text_utils`.
//! - The tests of `text_utils` use a fake font list, whose metrics follow its
//!   size, and a fake width of six per UTF-16 unit. They use a table of
//!   general categories for the code points that the tests use. They do not
//!   use real font metrics or ICU.
//! - [`back_gesture_event::BackGestureEvent::new`] takes the time from a
//!   monotonic clock that starts at its first call in the process.
//! - [`break_list::BreakList`] returns indices into `breaks()`, where the C++
//!   returns iterators. `set_max` needs `T: PartialEq`, because it runs the
//!   checks of the C++ `CheckBreaks`.
//! - A [`break_list::BreakList::get_range`] for a position beyond 32 bits is
//!   invalid, since `Range` stores `u32` bounds.
//! - `ui::mojom::DragEventSource` is not in the tree, so it is the type
//!   parameter of [`wayland_extension::WaylandToplevelExtension`]. `OSExchangeData`
//!   is the associated type `ExchangeData` of [`wm_drop_handler::WmDropHandler`].
//! - `GamepadDevice` and the device types keep the `InputDevice` base as the
//!   field `base`.
//! - A null nullable union of `Transform` is read as the identity.
//! - `AddStep` of a gradient checks the fraction in debug builds, as the C++
//!   `DCHECK` does. A fraction outside `[0, 1]` from the wire panics in debug
//!   builds only.
//! - `DelegatedInkPoint::new` takes the pointer ID, and
//!   `with_default_pointer_id` takes the C++ default, `INT32_MIN`.
//! - The window properties are not stored in the C++ raw pointer form. Each
//!   `Set*` takes `Option<&Rc<RefCell<dyn T>>>` and keeps a `Weak`. Each `Get*`
//!   returns `None` when the object has been dropped. The window is any type
//!   that implements [`platform_window_properties::PlatformWindowProperties`].
//! - The store [`image_metadata_store_leveldb::ImageMetadataStoreLevelDB`] takes
//!   the database as a `BoxedProtoDatabase` of the provider, and the clock as
//!   `Rc<dyn Clock>`. The C++ `base::Clock*` is owned by the service, so the
//!   store shares the clock. The histograms are passed to the constructor, as
//!   the C++ records them in the global UMA system.
//! - The store keeps the database in a shared cell and never holds the state
//!   borrow while it calls the database. Its callbacks hold a `Weak` reference
//!   to the state, so a callback whose store has gone is dropped without running.
//! - `CachedImageMetadataProto` is written by hand with the fields and defaults
//!   of the `.proto`. Its key is `Vec<u8>`, because the C++ string holds bytes.
//! - `GetMetadataToRemove` sorts with a stable sort. The C++ `std::sort` is not
//!   stable, so entries with the same last used time may come out in another
//!   order.
//! - A database callback that reports success without the entries, or without
//!   the keys, is handled as a failed read. The C++ dereferences the pointer.
//! - `DVLOG` messages are not ported.
//! - The fake database of the tests has its methods that the store does not call
//!   as a panic.
//! - `WaylandEventWatcherFdWatch` keeps the base watcher of `ui-events-s3`. The
//!   base registers the fd through the run loop, and then the class prepares the
//!   read. In C++ the prepare comes first. Nothing can run between the two.
//! - The run loop does not call the watcher. The owner of the watcher calls
//!   `on_file_can_read_without_blocking` when the fd is readable, so that the
//!   watcher does not own the object that it calls back.
//! - The `CHECK`s of the fd watch are `assert!`s with the same conditions.

//! ## Shared helper
//!
//! The rules of `geometry_mojom_traits.h` for `Vector2dF` (a value that is not
//! finite is rejected) are repeated in `transform_mojom_traits.rs`, because
//! the helper of `ui-gfx-s8` is private to that crate.

pub mod back_gesture_event;
pub mod break_list;
pub mod cached_image_metadata_proto;
pub mod delegated_ink_point;
pub mod device_hotplug_event_observer;
pub mod gamepad_device;
pub mod image_metadata_store;
pub mod image_metadata_store_leveldb;
pub mod linear_gradient_mojom_traits;
pub mod overlay_transform_mojom_traits;
pub mod platform_window_properties;
pub mod text_utils;
pub mod transform_mojom_traits;
pub mod wayland_event_watcher_fdwatch;
pub mod wayland_extension;
pub mod wm_drop_handler;
pub mod wm_move_resize_handler;
pub mod workspace_extension;

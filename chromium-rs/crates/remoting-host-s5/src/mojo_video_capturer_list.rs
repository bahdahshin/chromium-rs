// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/mojo_video_capturer_list.{h,cc}`.
//!
//! The list keeps up to one capturer per screen. A capturer is removed when its
//! Mojo endpoints disconnect. `MojoVideoCapturer` itself is planned for
//! `remoting-host-s6`, so the calls that the list makes on it are the trait
//! [`MojoCapturer`]. The caller creates the capturer, as the C++ code does with
//! `environment->CreateVideoCapturer()` and `std::make_unique`.
//!
//! Differences from the C++:
//! - `CreateVideoCapturer()` takes a function that creates the capturer. It
//!   returns `None` if the function does not create one; the C++ would pass a
//!   null capturer on.
//! - The disconnect handler finds its capturer by a token, not by the screen
//!   ID alone. A handler of a capturer that has been replaced or removed does
//!   nothing, as the C++ cancels it.
//! - Capturers that are removed are dropped after the list is no longer
//!   borrowed, since dropping one may run code that uses the list.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::remoting::host::mojom::desktop_session::CreateVideoCapturerResult;
use remoting_host_s1::webrtc_types::{ScreenId, FULL_DESKTOP_SCREEN_ID};

/// The calls that `MojoVideoCapturerList` makes on a `MojoVideoCapturer`.
pub trait MojoCapturer {
    /// `MojoVideoCapturer::CreateMojoEndpoints()`: creates the Mojo endpoints
    /// of the capturer, and returns the ones for the client.
    fn create_mojo_endpoints(&mut self) -> CreateVideoCapturerResult;

    /// `MojoVideoCapturer::SetDisconnectHandler()`: `handler` runs when the
    /// Mojo endpoints of the capturer are disconnected.
    fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>);
}

/// A capturer in the list, with the token of the `CreateVideoCapturer()` call
/// that created it.
struct Entry<C> {
    token: u64,
    /// Kept alive while it is in the list. Dropping it deletes the capturer.
    _capturer: C,
}

/// `MojoVideoCapturerList`: up to one capturer per screen.
pub struct MojoVideoCapturerList<C> {
    /// Shared with the disconnect handlers, which remove their capturers. A
    /// handler holds it weakly, as the C++ handlers use `this`.
    video_capturers: Rc<RefCell<BTreeMap<ScreenId, Entry<C>>>>,
    /// The token of the last capturer that was created.
    last_token: u64,
}

impl<C> Default for MojoVideoCapturerList<C> {
    fn default() -> Self {
        Self {
            video_capturers: Rc::new(RefCell::new(BTreeMap::new())),
            last_token: 0,
        }
    }
}

impl<C: MojoCapturer + 'static> MojoVideoCapturerList<C> {
    /// `CreateVideoCapturer()`: creates and starts a capturer for the screen.
    /// `create_capturer` creates the capturer, and any capturer that was
    /// created for `screen_id` is deleted. Returns the new Mojo endpoints, for
    /// the client, or `None` if `create_capturer` returned no capturer.
    pub fn create_video_capturer(
        &mut self,
        screen_id: ScreenId,
        create_capturer: impl FnOnce() -> Option<C>,
    ) -> Option<CreateVideoCapturerResult> {
        // Work around b/332935355 by destroying any full-desktop capturer before
        // creating a per-screen capturer. When switching from single-stream to
        // multi-stream, the Network process destroys the full-desktop capturer
        // and creates new capturers for each display. The Mojo pipes of the
        // capturers are separate, so the destruction of the previous capturer
        // is not guaranteed to happen before the new one is created, and the
        // overlapping lifetimes appear to trigger the bug.
        // The hack is to be removed when the Windows host no longer supports
        // single-stream (b/326319067).
        let full_desktop = self
            .video_capturers
            .borrow_mut()
            .remove(&FULL_DESKTOP_SCREEN_ID);
        drop(full_desktop);

        let mut capturer = create_capturer()?;
        let result = capturer.create_mojo_endpoints();

        self.last_token += 1;
        let token = self.last_token;
        // Removes the capturer when it is no longer needed. The handler does
        // nothing if the list has gone, or if its capturer has been replaced.
        let weak = Rc::downgrade(&self.video_capturers);
        capturer.set_disconnect_handler(Box::new(move || {
            let Some(video_capturers) = weak.upgrade() else {
                return;
            };
            let removed = {
                let mut map = video_capturers.borrow_mut();
                if map
                    .get(&screen_id)
                    .is_some_and(|entry| entry.token == token)
                {
                    map.remove(&screen_id)
                } else {
                    None
                }
            };
            drop(removed);
        }));

        // Stores the new capturer. This deletes any previous capturer for the
        // same screen, whose handler is then ignored.
        let previous = self.video_capturers.borrow_mut().insert(
            screen_id,
            Entry {
                token,
                _capturer: capturer,
            },
        );
        drop(previous);
        Some(result)
    }

    /// Returns true if there are no capturers in the list.
    pub fn is_empty(&self) -> bool {
        self.video_capturers.borrow().is_empty()
    }

    /// Deletes and removes all capturers from the list.
    pub fn clear(&mut self) {
        let removed = std::mem::take(&mut *self.video_capturers.borrow_mut());
        drop(removed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use chromium_mojom::remoting::host::mojom::desktop_session::{
        VideoCapturer, VideoCapturerEventHandler,
    };

    /// The disconnect handler that a fake capturer keeps, for the test to run
    /// as the Mojo endpoints would.
    type HandlerSlot = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

    /// A capturer whose disconnect handler the test can run.
    struct FakeCapturer {
        handler: HandlerSlot,
        queue: TaskQueue,
    }

    impl MojoCapturer for FakeCapturer {
        fn create_mojo_endpoints(&mut self) -> CreateVideoCapturerResult {
            let (video_capturer, _) = pipe::<dyn VideoCapturer>(&self.queue);
            let (_, video_capturer_event_handler) =
                pipe::<dyn VideoCapturerEventHandler>(&self.queue);
            CreateVideoCapturerResult {
                video_capturer,
                video_capturer_event_handler,
            }
        }

        fn set_disconnect_handler(&mut self, handler: Box<dyn FnOnce()>) {
            *self.handler.borrow_mut() = Some(handler);
        }
    }

    /// Makes a fake capturer, and the slot where its disconnect handler is kept.
    fn fake(queue: &TaskQueue) -> (FakeCapturer, HandlerSlot) {
        let handler = Rc::new(RefCell::new(None));
        (
            FakeCapturer {
                handler: handler.clone(),
                queue: queue.clone(),
            },
            handler,
        )
    }

    #[test]
    fn new_list_is_empty() {
        let list: MojoVideoCapturerList<FakeCapturer> = MojoVideoCapturerList::default();
        assert!(list.is_empty());
    }

    #[test]
    fn non_empty_after_capturer_created() {
        let queue = TaskQueue::default();
        let mut list = MojoVideoCapturerList::default();
        let (capturer, _handler) = fake(&queue);
        assert!(list.is_empty());
        let result = list.create_video_capturer(1, || Some(capturer));
        assert!(result.is_some());
        assert!(!list.is_empty());
    }

    #[test]
    fn disconnecting_endpoint_removes_capturer() {
        let queue = TaskQueue::default();
        let mut list = MojoVideoCapturerList::default();
        let (capturer, handler) = fake(&queue);
        let _result = list.create_video_capturer(1, || Some(capturer));
        assert!(!list.is_empty());
        let on_disconnect = handler.borrow_mut().take();
        if let Some(on_disconnect) = on_disconnect {
            on_disconnect();
        }
        assert!(list.is_empty());
    }

    #[test]
    fn replaced_capturer_is_not_removed_by_the_old_handler() {
        let queue = TaskQueue::default();
        let mut list = MojoVideoCapturerList::default();
        let (first, first_handler) = fake(&queue);
        let _ = list.create_video_capturer(1, || Some(first));
        let (second, _second_handler) = fake(&queue);
        let _ = list.create_video_capturer(1, || Some(second));
        // The first capturer was deleted, so its handler is cancelled.
        let on_disconnect = first_handler.borrow_mut().take();
        if let Some(on_disconnect) = on_disconnect {
            on_disconnect();
        }
        assert!(!list.is_empty());
    }

    #[test]
    fn no_capturer_from_the_environment_creates_nothing() {
        let mut list: MojoVideoCapturerList<FakeCapturer> = MojoVideoCapturerList::default();
        assert!(list.create_video_capturer(1, || None).is_none());
        assert!(list.is_empty());
    }

    #[test]
    fn clear_removes_all_capturers() {
        let queue = TaskQueue::default();
        let mut list = MojoVideoCapturerList::default();
        let (capturer, _handler) = fake(&queue);
        let _ = list.create_video_capturer(2, || Some(capturer));
        assert!(!list.is_empty());
        list.clear();
        assert!(list.is_empty());
    }
}

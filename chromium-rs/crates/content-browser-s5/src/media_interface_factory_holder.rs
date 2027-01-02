// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/media/media_interface_factory_holder`: the connection to the
//! `media::mojom::InterfaceFactory` of the media service. It is made on the first
//! use, and made again after the media service disconnects.
//!
//! The media service and the frame interfaces are not generated in
//! `chromium-mojom`, so the service is a trait here. The type of the frame
//! interfaces is a parameter `F`, which the caller supplies.

use std::rc::Rc;
use std::thread::{self, ThreadId};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::media::mojo::mojom::interface_factory::InterfaceFactory;

/// `media::mojom::MediaService`: it creates the interface factory.
pub trait MediaService<F: ?Sized + 'static> {
    /// `CreateInterfaceFactory(pending_receiver, pending_remote frame_interfaces)`.
    /// `frame_interfaces` gives the interfaces that the caller hosts.
    fn create_interface_factory(
        &self,
        receiver: PendingReceiver<dyn InterfaceFactory>,
        frame_interfaces: PendingRemote<F>,
    );
}

/// `content::MediaInterfaceFactoryHolder`. The media service and the frame
/// services are given by the getters, which are called on the thread that made
/// the holder.
pub struct MediaInterfaceFactoryHolder<F: ?Sized + 'static> {
    /// `media_service_getter_`.
    media_service_getter: Box<dyn Fn() -> Rc<dyn MediaService<F>>>,
    /// `frame_services_getter_`.
    frame_services_getter: Box<dyn Fn() -> PendingRemote<F>>,
    /// `interface_factory_remote_`: `None` until the first connection.
    interface_factory_remote: Option<Remote<dyn InterfaceFactory>>,
    /// The queue that serves the pipe to the interface factory.
    queue: TaskQueue,
    /// The thread that the holder is used on.
    thread: ThreadId,
}

impl<F: ?Sized + 'static> MediaInterfaceFactoryHolder<F> {
    /// `MediaInterfaceFactoryHolder(media_service_getter, frame_services_getter)`.
    /// The pipe to the interface factory is served on `queue`, and the holder
    /// must be used on the thread that made it.
    pub fn new(
        queue: &TaskQueue,
        media_service_getter: Box<dyn Fn() -> Rc<dyn MediaService<F>>>,
        frame_services_getter: Box<dyn Fn() -> PendingRemote<F>>,
    ) -> Self {
        Self {
            media_service_getter,
            frame_services_getter,
            interface_factory_remote: None,
            queue: queue.clone(),
            thread: thread::current().id(),
        }
    }

    /// `Get()`: the interface factory. It connects to the media service when
    /// there is no connection. A connection that has ended is dropped first, as
    /// `reset_on_disconnect` makes the C++ reset the remote.
    pub fn get(&mut self) -> &Remote<dyn InterfaceFactory> {
        debug_assert!(
            thread::current().id() == self.thread,
            "MediaInterfaceFactoryHolder must be used on its own thread"
        );
        if self
            .interface_factory_remote
            .as_ref()
            .is_some_and(|remote| !remote.is_connected())
        {
            self.interface_factory_remote = None;
        }
        let queue = &self.queue;
        let media_service_getter = &self.media_service_getter;
        let frame_services_getter = &self.frame_services_getter;
        self.interface_factory_remote.get_or_insert_with(|| {
            connect_to_media_service(queue, media_service_getter, frame_services_getter)
        })
    }
}

/// `ConnectToMediaService()`: asks the media service for an interface factory,
/// and returns the remote to it.
fn connect_to_media_service<F: ?Sized + 'static>(
    queue: &TaskQueue,
    media_service_getter: &dyn Fn() -> Rc<dyn MediaService<F>>,
    frame_services_getter: &dyn Fn() -> PendingRemote<F>,
) -> Remote<dyn InterfaceFactory> {
    let service = media_service_getter();
    let frame_services = frame_services_getter();
    let (pending_remote, pending_receiver) = bindings::pipe::<dyn InterfaceFactory>(queue);
    service.create_interface_factory(pending_receiver, frame_services);
    pending_remote.bind()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A media service that counts the factories that it creates. It keeps the
    /// receivers, so that the pipes stay connected.
    struct FakeMediaService {
        created: Rc<Cell<usize>>,
        held: RefCell<Vec<PendingReceiver<dyn InterfaceFactory>>>,
    }

    impl MediaService<dyn InterfaceFactory> for FakeMediaService {
        fn create_interface_factory(
            &self,
            receiver: PendingReceiver<dyn InterfaceFactory>,
            _frame_interfaces: PendingRemote<dyn InterfaceFactory>,
        ) {
            self.created.set(self.created.get() + 1);
            self.held.borrow_mut().push(receiver);
        }
    }

    #[test]
    fn first_get_connects_and_later_gets_reuse_the_connection() {
        let created = Rc::new(Cell::new(0));
        let service: Rc<dyn MediaService<dyn InterfaceFactory>> = Rc::new(FakeMediaService {
            created: created.clone(),
            held: RefCell::new(Vec::new()),
        });
        let queue = TaskQueue::default();
        let frame_queue = queue.clone();
        let mut holder = MediaInterfaceFactoryHolder::new(
            &queue,
            Box::new(move || service.clone()),
            Box::new(move || bindings::pipe::<dyn InterfaceFactory>(&frame_queue).0),
        );
        assert_eq!(0, created.get());
        assert!(holder.get().is_connected());
        assert!(holder.get().is_connected());
        assert_eq!(1, created.get());
    }
}

// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/jpeg_accelerator_provider.{h,cc}`.
//!
//! [`JpegAcceleratorProviderImpl`] registers with the ChromeOS mojo service
//! manager as the provider of the JPEG accelerator service. It gives out the
//! accelerators through two factories, and it answers the receivers that are
//! added to its receiver set on the UI task queue.
//!
//! The C++ code takes the service manager, the receiver set and the generated
//! interfaces from other code. The crate of the generated bindings has the
//! service manager and the MJPEG decoder interface, but not the
//! `JpegAcceleratorProvider` and `JpegEncodeAccelerator` interfaces. So the
//! class is generic over the two accelerator interfaces, and it takes the calls
//! it makes on the service manager and on the receiver set as traits, with
//! fakes in the tests.
//!
//! Differences from the C++:
//! - The service name, `chromeos::mojo_services::kCrosJpegAccelerator`, is a
//!   parameter. Its value is in a header that is not in the source tree.
//! - The sequence checks, `CHECK(ui_task_runner_->RunsTasksInCurrentSequence())`,
//!   are left out. The class runs on the task queue it is given, on one thread.
//! - The receiver set and the service provider bind a `Weak` reference to the
//!   class, so the bindings do not keep the class alive.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{Handle, PendingReceiver};
use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ProcessIdentity, ServiceProvider,
};

/// The calls that the class makes on the ChromeOS mojo service manager: the
/// `IsServiceManagerBound()` check and the `Register` call of the proxy.
pub trait ServiceManager {
    /// `ash::mojo_service_manager::IsServiceManagerBound()`.
    fn is_service_manager_bound(&self) -> bool;

    /// `ServiceManagerProxy::Register(service_name, provider)`. The service
    /// manager calls `provider` when a client requests the service.
    fn register(&self, service_name: &str, provider: Box<dyn ServiceProvider>);
}

/// The calls that the receiver set of `JpegAcceleratorProvider` makes on the
/// class: it passes a receiver to `target`, which answers the calls.
pub trait JpegAcceleratorProviderReceiverSet<E: ?Sized + 'static, D: ?Sized + 'static> {
    /// `mojo::ReceiverSet::Add(this, PendingReceiver<JpegAcceleratorProvider>)`.
    fn add(&self, target: Rc<dyn JpegAcceleratorProviderCalls<E, D>>, receiver: Handle);
}

/// The calls of `cros::mojom::JpegAcceleratorProvider` that a receiver makes on
/// the class.
pub trait JpegAcceleratorProviderCalls<E: ?Sized + 'static, D: ?Sized + 'static> {
    /// `GetJpegEncodeAccelerator`.
    fn get_jpeg_encode_accelerator(&self, jea_receiver: PendingReceiver<E>);

    /// `GetMjpegDecodeAccelerator`.
    fn get_mjpeg_decode_accelerator(&self, jda_receiver: PendingReceiver<D>);
}

/// `JpegAcceleratorProviderImpl`: the provider of the JPEG accelerators.
///
/// `E` is the interface of the JPEG encode accelerator, and `D` is the interface
/// of the MJPEG decode accelerator.
pub struct JpegAcceleratorProviderImpl<E: ?Sized + 'static, D: ?Sized + 'static> {
    /// `ui_task_runner_`.
    ui_task_queue: TaskQueue,
    /// `jda_factory_`.
    jda_factory: Box<dyn Fn(PendingReceiver<D>)>,
    /// `jea_factory_`.
    jea_factory: Box<dyn Fn(PendingReceiver<E>)>,
    /// `receiver_set_`.
    receiver_set: Box<dyn JpegAcceleratorProviderReceiverSet<E, D>>,
    /// `weak_factory_`: the references that the posted tasks and the receivers
    /// use.
    weak_self: Weak<JpegAcceleratorProviderImpl<E, D>>,
}

/// The service provider that the class registers: it is the `ServiceProvider`
/// receiver of the C++ class, which holds a `WeakPtr` to the class.
struct ServiceProviderTarget<E: ?Sized + 'static, D: ?Sized + 'static> {
    weak: Weak<JpegAcceleratorProviderImpl<E, D>>,
}

/// The target of a receiver of the receiver set. It holds a `Weak` reference,
/// as the receiver of the C++ class is bound to `this` without owning it.
struct ReceiverTarget<E: ?Sized + 'static, D: ?Sized + 'static> {
    weak: Weak<JpegAcceleratorProviderImpl<E, D>>,
}

impl<E: ?Sized + 'static, D: ?Sized + 'static> JpegAcceleratorProviderImpl<E, D> {
    /// `JpegAcceleratorProviderImpl::JpegAcceleratorProviderImpl`: checks that
    /// the service manager is bound, then registers the service.
    ///
    /// # Panics
    ///
    /// Panics if the service manager is not bound, as the C++ `CHECK` does.
    pub fn new(
        service_manager: &dyn ServiceManager,
        service_name: &str,
        ui_task_queue: TaskQueue,
        jda_factory: Box<dyn Fn(PendingReceiver<D>)>,
        jea_factory: Box<dyn Fn(PendingReceiver<E>)>,
        receiver_set: Box<dyn JpegAcceleratorProviderReceiverSet<E, D>>,
    ) -> Rc<Self> {
        assert!(
            service_manager.is_service_manager_bound(),
            "CHECK(IsServiceManagerBound())"
        );
        let this = Rc::new_cyclic(|weak| Self {
            ui_task_queue,
            jda_factory,
            jea_factory,
            receiver_set,
            weak_self: weak.clone(),
        });
        service_manager.register(
            service_name,
            Box::new(ServiceProviderTarget {
                weak: Rc::downgrade(&this),
            }),
        );
        this
    }

    /// `JpegAcceleratorProviderImpl::GetJpegEncodeAccelerator`: the factory
    /// makes the accelerator for the receiver.
    pub fn get_jpeg_encode_accelerator(&self, jea_receiver: PendingReceiver<E>) {
        (self.jea_factory)(jea_receiver);
    }

    /// `JpegAcceleratorProviderImpl::GetMjpegDecodeAccelerator`: the factory
    /// makes the accelerator for the receiver.
    pub fn get_mjpeg_decode_accelerator(&self, jda_receiver: PendingReceiver<D>) {
        (self.jda_factory)(jda_receiver);
    }

    /// `JpegAcceleratorProviderImpl::AddReceiver`: adds the receiver to the
    /// receiver set. The set answers its calls while the class lives.
    fn add_receiver(&self, message_pipe: Handle) {
        let target: Rc<dyn JpegAcceleratorProviderCalls<E, D>> = Rc::new(ReceiverTarget {
            weak: self.weak_self.clone(),
        });
        self.receiver_set.add(target, message_pipe);
    }

    /// `JpegAcceleratorProviderImpl::Request`: the service manager asks for the
    /// service. The receiver is added on the UI task queue, if the class still
    /// lives when the task runs.
    fn request(&self, _client_identity: ProcessIdentity, receiver: Handle) {
        let weak = self.weak_self.clone();
        self.ui_task_queue.post(move || {
            if let Some(this) = weak.upgrade() {
                this.add_receiver(receiver);
            }
        });
    }
}

impl<E: ?Sized + 'static, D: ?Sized + 'static> ServiceProvider for ServiceProviderTarget<E, D> {
    fn request(&self, client_identity: ProcessIdentity, receiver: Handle) {
        if let Some(this) = self.weak.upgrade() {
            this.request(client_identity, receiver);
        }
    }
}

impl<E: ?Sized + 'static, D: ?Sized + 'static> JpegAcceleratorProviderCalls<E, D>
    for ReceiverTarget<E, D>
{
    fn get_jpeg_encode_accelerator(&self, jea_receiver: PendingReceiver<E>) {
        if let Some(this) = self.weak.upgrade() {
            this.get_jpeg_encode_accelerator(jea_receiver);
        }
    }

    fn get_mjpeg_decode_accelerator(&self, jda_receiver: PendingReceiver<D>) {
        if let Some(this) = self.weak.upgrade() {
            this.get_mjpeg_decode_accelerator(jda_receiver);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Handle, PendingReceiver};
    use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
        ProcessIdentity, ServiceProvider,
    };

    use super::{
        JpegAcceleratorProviderCalls, JpegAcceleratorProviderImpl,
        JpegAcceleratorProviderReceiverSet, ServiceManager,
    };

    /// Stands in for the JPEG encode accelerator interface, which has no
    /// generated bindings in this crate.
    struct JpegEncodeInterface;

    /// Stands in for `chromeos_camera::mojom::MjpegDecodeAccelerator`.
    struct MjpegDecodeInterface;

    type Provider = JpegAcceleratorProviderImpl<JpegEncodeInterface, MjpegDecodeInterface>;
    type Registrations = Rc<RefCell<Vec<(String, Box<dyn ServiceProvider>)>>>;
    type Target = Rc<dyn JpegAcceleratorProviderCalls<JpegEncodeInterface, MjpegDecodeInterface>>;

    const SERVICE_NAME: &str = "test.CrosJpegAccelerator";

    /// A service manager that keeps the providers that are registered with it.
    struct FakeServiceManager {
        bound: bool,
        registrations: Registrations,
    }

    impl ServiceManager for FakeServiceManager {
        fn is_service_manager_bound(&self) -> bool {
            self.bound
        }

        fn register(&self, service_name: &str, provider: Box<dyn ServiceProvider>) {
            self.registrations
                .borrow_mut()
                .push((service_name.to_owned(), provider));
        }
    }

    /// A receiver set that keeps the receivers and their targets.
    #[derive(Default)]
    struct FakeReceiverSet {
        added: RefCell<Vec<(Handle, Target)>>,
    }

    /// Shares the fake receiver set between the fixture and the provider.
    struct SharedReceiverSet(Rc<FakeReceiverSet>);

    impl JpegAcceleratorProviderReceiverSet<JpegEncodeInterface, MjpegDecodeInterface>
        for SharedReceiverSet
    {
        fn add(&self, target: Target, receiver: Handle) {
            self.0.added.borrow_mut().push((receiver, target));
        }
    }

    /// Counts the calls of the factories, and keeps the receivers they get.
    #[derive(Default)]
    struct Factories {
        encode_calls: Rc<Cell<usize>>,
        decode_calls: Rc<Cell<usize>>,
        encode_receivers: Rc<RefCell<Vec<PendingReceiver<JpegEncodeInterface>>>>,
        decode_receivers: Rc<RefCell<Vec<PendingReceiver<MjpegDecodeInterface>>>>,
    }

    impl Factories {
        fn jea(&self) -> Box<dyn Fn(PendingReceiver<JpegEncodeInterface>)> {
            let calls = self.encode_calls.clone();
            let receivers = self.encode_receivers.clone();
            Box::new(move |receiver| {
                calls.set(calls.get() + 1);
                receivers.borrow_mut().push(receiver);
            })
        }

        fn jda(&self) -> Box<dyn Fn(PendingReceiver<MjpegDecodeInterface>)> {
            let calls = self.decode_calls.clone();
            let receivers = self.decode_receivers.clone();
            Box::new(move |receiver| {
                calls.set(calls.get() + 1);
                receivers.borrow_mut().push(receiver);
            })
        }
    }

    /// The fixture: a provider with its fakes.
    struct Fixture {
        bound: bool,
        registrations: Registrations,
        receivers: Rc<FakeReceiverSet>,
        factories: Factories,
        ui: TaskQueue,
    }

    impl Fixture {
        fn new(bound: bool) -> Self {
            Self {
                bound,
                registrations: Rc::default(),
                receivers: Rc::default(),
                factories: Factories::default(),
                ui: TaskQueue::default(),
            }
        }

        /// `JpegAcceleratorProviderImpl(jda_factory, jea_factory)`.
        fn make_provider(&self) -> Rc<Provider> {
            let service_manager = FakeServiceManager {
                bound: self.bound,
                registrations: self.registrations.clone(),
            };
            Provider::new(
                &service_manager,
                SERVICE_NAME,
                self.ui.clone(),
                self.factories.jda(),
                self.factories.jea(),
                Box::new(SharedReceiverSet(self.receivers.clone())),
            )
        }

        /// Calls `request` on the provider that was registered with the service
        /// manager.
        fn request(&self, receiver: Handle) {
            let registrations = self.registrations.borrow();
            assert_eq!(registrations.len(), 1, "one service is registered");
            registrations[0]
                .1
                .request(ProcessIdentity::default(), receiver);
        }
    }

    /// `JpegAcceleratorProviderImpl` registers itself with the service manager.
    #[test]
    fn constructor_registers_the_service() {
        let fixture = Fixture::new(true);
        let _provider = fixture.make_provider();
        let registrations = fixture.registrations.borrow();
        assert_eq!(registrations.len(), 1);
        assert_eq!(registrations[0].0, SERVICE_NAME);
    }

    /// `CHECK(IsServiceManagerBound())`.
    #[test]
    #[should_panic(expected = "IsServiceManagerBound")]
    fn constructor_checks_that_the_service_manager_is_bound() {
        let fixture = Fixture::new(false);
        let _provider = fixture.make_provider();
    }

    /// `GetJpegEncodeAccelerator` hands the receiver to the encode factory.
    #[test]
    fn get_jpeg_encode_accelerator_runs_the_encode_factory() {
        let fixture = Fixture::new(true);
        let provider = fixture.make_provider();
        let (_remote, receiver) = pipe::<JpegEncodeInterface>(&fixture.ui);
        provider.get_jpeg_encode_accelerator(receiver);
        assert_eq!(fixture.factories.encode_calls.get(), 1);
        assert_eq!(fixture.factories.decode_calls.get(), 0);
        assert_eq!(fixture.factories.encode_receivers.borrow().len(), 1);
    }

    /// `GetMjpegDecodeAccelerator` hands the receiver to the decode factory.
    #[test]
    fn get_mjpeg_decode_accelerator_runs_the_decode_factory() {
        let fixture = Fixture::new(true);
        let provider = fixture.make_provider();
        let (_remote, receiver) = pipe::<MjpegDecodeInterface>(&fixture.ui);
        provider.get_mjpeg_decode_accelerator(receiver);
        assert_eq!(fixture.factories.decode_calls.get(), 1);
        assert_eq!(fixture.factories.encode_calls.get(), 0);
        assert_eq!(fixture.factories.decode_receivers.borrow().len(), 1);
    }

    /// `Request` adds the receiver on the UI task queue, not at once.
    #[test]
    fn request_adds_the_receiver_on_the_ui_queue() {
        let fixture = Fixture::new(true);
        let _provider = fixture.make_provider();
        fixture.request(Handle(7));
        assert!(fixture.receivers.added.borrow().is_empty());
        fixture.ui.run_until_idle();

        let added = fixture.receivers.added.borrow();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].0, Handle(7));
    }

    /// The receiver that was added answers the calls of the class.
    #[test]
    fn added_receiver_reaches_the_factories() {
        let fixture = Fixture::new(true);
        let _provider = fixture.make_provider();
        fixture.request(Handle(7));
        fixture.ui.run_until_idle();

        let target = Rc::clone(&fixture.receivers.added.borrow()[0].1);
        let (_remote, encode) = pipe::<JpegEncodeInterface>(&fixture.ui);
        target.get_jpeg_encode_accelerator(encode);
        let (_remote, decode) = pipe::<MjpegDecodeInterface>(&fixture.ui);
        target.get_mjpeg_decode_accelerator(decode);
        assert_eq!(fixture.factories.encode_calls.get(), 1);
        assert_eq!(fixture.factories.decode_calls.get(), 1);
    }

    /// A request that is still queued adds nothing once the class is gone.
    #[test]
    fn request_after_the_provider_is_dropped_adds_nothing() {
        let fixture = Fixture::new(true);
        let provider = fixture.make_provider();
        fixture.request(Handle(7));
        drop(provider);
        fixture.ui.run_until_idle();
        assert!(fixture.receivers.added.borrow().is_empty());
    }

    /// The bindings hold only a `Weak` reference to the class, so the class is
    /// released when its owner drops it.
    #[test]
    fn bindings_do_not_keep_the_provider_alive() {
        let fixture = Fixture::new(true);
        let provider = fixture.make_provider();
        fixture.request(Handle(7));
        fixture.ui.run_until_idle();
        assert_eq!(fixture.receivers.added.borrow().len(), 1);

        let weak: Weak<Provider> = Rc::downgrade(&provider);
        drop(provider);
        assert!(weak.upgrade().is_none(), "the provider is released");
    }
}

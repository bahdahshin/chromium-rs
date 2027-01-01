// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/mojo_service_manager_observer.cc` and
//! its header.
//!
//! [`MojoServiceManagerObserver`] watches one service of the Mojo service
//! manager. The C++ class is created on the UI thread and its callbacks run
//! there too; this port runs them on the thread that the service manager
//! calls, which is the same thread in the C++ code.

use std::sync::{Arc, Weak};

use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
    ErrorOrServiceState, ServiceEvent, ServiceEvent_Type, ServiceObserver, ServiceState,
};

use crate::camera_mojo::ServiceManagerProxy;

/// A callback that runs when the service registers or unregisters. It is
/// `base::RepeatingClosure`.
pub type RepeatingClosure = Box<dyn Fn() + Send + Sync>;

/// `media::MojoServiceManagerObserver`.
///
/// The observer is released when the observation is no longer needed. Its
/// callbacks stop running after that, as the service manager holds only a weak
/// handle to it.
pub struct MojoServiceManagerObserver {
    inner: Arc<Inner>,
}

struct Inner {
    service_name: String,
    on_register_callback: RepeatingClosure,
    on_unregister_callback: RepeatingClosure,
}

/// The `ServiceObserver` that the service manager calls. It holds a weak
/// handle, so that the service manager does not keep the observer alive.
struct ServiceObserverTarget(Weak<Inner>);

impl ServiceObserver for ServiceObserverTarget {
    fn on_service_event(&self, event: ServiceEvent) {
        if let Some(inner) = self.0.upgrade() {
            inner.on_service_event(event);
        }
    }
}

impl MojoServiceManagerObserver {
    /// `MojoServiceManagerObserver::Create`.
    ///
    /// `on_register_callback` runs when the service is registered, either when
    /// the observer is created and the service is already registered, or later.
    /// `on_unregister_callback` runs when the service is unregistered after the
    /// observer is created. Returns `None` when the service manager is not
    /// bound.
    pub fn create(
        service_manager: &dyn ServiceManagerProxy,
        service_name: &str,
        on_register_callback: RepeatingClosure,
        on_unregister_callback: RepeatingClosure,
    ) -> Option<Box<Self>> {
        if !service_manager.is_bound() {
            return None;
        }
        let inner = Arc::new(Inner {
            service_name: service_name.to_owned(),
            on_register_callback,
            on_unregister_callback,
        });
        // The C++ constructor adds the observer before it queries the service.
        service_manager
            .add_service_observer(Box::new(ServiceObserverTarget(Arc::downgrade(&inner))));
        let weak = Arc::downgrade(&inner);
        service_manager.query(
            service_name,
            Box::new(move |result| {
                if let Some(inner) = weak.upgrade() {
                    inner.query_callback(result);
                }
            }),
        );
        Some(Box::new(Self { inner }))
    }

    /// The name of the observed service.
    pub fn service_name(&self) -> &str {
        &self.inner.service_name
    }
}

impl Inner {
    /// `OnServiceEvent`.
    fn on_service_event(&self, event: ServiceEvent) {
        if event.service_name != self.service_name {
            return;
        }
        match event.r#type {
            ServiceEvent_Type::kRegistered => (self.on_register_callback)(),
            ServiceEvent_Type::kUnRegistered => (self.on_unregister_callback)(),
            ServiceEvent_Type::kUnknown => {}
        }
    }

    /// `QueryCallback`. An error is logged in the C++ code, and ignored here.
    fn query_callback(&self, result: ErrorOrServiceState) {
        match result {
            ErrorOrServiceState::State(ServiceState::RegisteredState(_)) => {
                (self.on_register_callback)();
            }
            ErrorOrServiceState::State(ServiceState::UnregisteredState(_))
            | ErrorOrServiceState::State(ServiceState::DefaultType(_))
            | ErrorOrServiceState::Error(_)
            | ErrorOrServiceState::DefaultType(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::{
        ErrorOrServiceState, RegisteredServiceState, ServiceEvent, ServiceEvent_Type,
        ServiceObserver, ServiceProvider, ServiceState, UnregisteredServiceState,
    };

    use super::*;
    use crate::camera_mojo::{CrosCameraService, VideoCaptureDeviceInfoMonitor};

    type QueryCallback = Box<dyn FnOnce(ErrorOrServiceState) + Send>;

    /// A service manager that keeps the observers and the queries, so that a
    /// test can send events and replies.
    #[derive(Default)]
    struct FakeServiceManager {
        bound: bool,
        observers: Mutex<Vec<Box<dyn ServiceObserver + Send + Sync>>>,
        queries: Mutex<Vec<(String, QueryCallback)>>,
    }

    impl FakeServiceManager {
        fn bound() -> Self {
            Self {
                bound: true,
                ..Self::default()
            }
        }

        /// Sends `event` to every observer that the service manager holds.
        fn send_event(&self, event: ServiceEvent) {
            for observer in self
                .observers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
            {
                observer.on_service_event(event.clone());
            }
        }

        /// Replies to the first query for `name` with `state`.
        fn reply_query(&self, name: &str, state: ErrorOrServiceState) {
            let callback = {
                let mut queries = self.queries.lock().unwrap_or_else(|e| e.into_inner());
                let Some(index) = queries.iter().position(|(n, _)| n == name) else {
                    return;
                };
                queries.remove(index).1
            };
            callback(state);
        }

        fn query_count(&self) -> usize {
            self.queries.lock().unwrap_or_else(|e| e.into_inner()).len()
        }
    }

    impl ServiceManagerProxy for FakeServiceManager {
        fn is_bound(&self) -> bool {
            self.bound
        }

        fn register(&self, _service_name: &str, _provider: Box<dyn ServiceProvider + Send + Sync>) {
            panic!("register is not used by the observer");
        }

        fn add_service_observer(&self, observer: Box<dyn ServiceObserver + Send + Sync>) {
            self.observers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(observer);
        }

        fn query(&self, service_name: &str, callback: QueryCallback) {
            self.queries
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((service_name.to_owned(), callback));
        }

        fn request_cros_camera_service(&self) -> Box<dyn CrosCameraService> {
            panic!("request is not used by the observer");
        }

        fn request_video_capture_device_info_monitor(
            &self,
        ) -> Box<dyn VideoCaptureDeviceInfoMonitor> {
            panic!("request is not used by the observer");
        }
    }

    /// Counts the calls of the two callbacks.
    #[derive(Default)]
    struct Counts {
        registered: Mutex<u32>,
        unregistered: Mutex<u32>,
    }

    fn observer_for(
        service_manager: &FakeServiceManager,
        name: &str,
        counts: &Arc<Counts>,
    ) -> Option<Box<MojoServiceManagerObserver>> {
        let on_register = Arc::clone(counts);
        let on_unregister = Arc::clone(counts);
        MojoServiceManagerObserver::create(
            service_manager,
            name,
            Box::new(move || {
                *on_register
                    .registered
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) += 1;
            }),
            Box::new(move || {
                *on_unregister
                    .unregistered
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) += 1;
            }),
        )
    }

    fn event(name: &str, kind: ServiceEvent_Type) -> ServiceEvent {
        ServiceEvent {
            r#type: kind,
            service_name: name.to_owned(),
            ..ServiceEvent::default()
        }
    }

    fn registered() -> ErrorOrServiceState {
        ErrorOrServiceState::State(ServiceState::RegisteredState(
            RegisteredServiceState::default(),
        ))
    }

    fn unregistered() -> ErrorOrServiceState {
        ErrorOrServiceState::State(ServiceState::UnregisteredState(
            UnregisteredServiceState::default(),
        ))
    }

    #[test]
    fn create_returns_none_when_the_service_manager_is_not_bound() {
        let service_manager = FakeServiceManager::default();
        let counts = Arc::new(Counts::default());
        assert!(observer_for(&service_manager, "svc", &counts).is_none());
        assert_eq!(service_manager.query_count(), 0);
    }

    #[test]
    fn create_adds_the_observer_and_queries_the_service() {
        let service_manager = FakeServiceManager::bound();
        let counts = Arc::new(Counts::default());
        let observer = observer_for(&service_manager, "svc", &counts);
        assert!(observer.is_some());
        assert_eq!(
            service_manager
                .observers
                .lock()
                .map(|v| v.len())
                .unwrap_or(0),
            1
        );
        assert_eq!(service_manager.query_count(), 1);
        assert_eq!(
            observer.map(|o| o.service_name().to_owned()).as_deref(),
            Some("svc")
        );
    }

    #[test]
    fn a_registered_service_runs_the_register_callback_on_query() {
        let service_manager = FakeServiceManager::bound();
        let counts = Arc::new(Counts::default());
        let _observer = observer_for(&service_manager, "svc", &counts);
        service_manager.reply_query("svc", registered());
        assert_eq!(
            *counts.registered.lock().unwrap_or_else(|e| e.into_inner()),
            1
        );
        assert_eq!(
            *counts
                .unregistered
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
            0
        );
    }

    #[test]
    fn an_unregistered_service_runs_no_callback_on_query() {
        let service_manager = FakeServiceManager::bound();
        let counts = Arc::new(Counts::default());
        let _observer = observer_for(&service_manager, "svc", &counts);
        service_manager.reply_query("svc", unregistered());
        service_manager.reply_query(
            "svc",
            ErrorOrServiceState::Error(chromium_mojom::chromeos::ash::components::mojo_service_manager::mojom::mojo_service_manager::Error::default()),
        );
        assert_eq!(
            *counts.registered.lock().unwrap_or_else(|e| e.into_inner()),
            0
        );
    }

    #[test]
    fn events_run_the_callbacks_only_for_the_observed_service() {
        let service_manager = FakeServiceManager::bound();
        let counts = Arc::new(Counts::default());
        let _observer = observer_for(&service_manager, "svc", &counts);

        service_manager.send_event(event("other", ServiceEvent_Type::kRegistered));
        service_manager.send_event(event("svc", ServiceEvent_Type::kUnknown));
        assert_eq!(
            *counts.registered.lock().unwrap_or_else(|e| e.into_inner()),
            0
        );
        assert_eq!(
            *counts
                .unregistered
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
            0
        );

        service_manager.send_event(event("svc", ServiceEvent_Type::kRegistered));
        service_manager.send_event(event("svc", ServiceEvent_Type::kUnRegistered));
        assert_eq!(
            *counts.registered.lock().unwrap_or_else(|e| e.into_inner()),
            1
        );
        assert_eq!(
            *counts
                .unregistered
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
            1
        );
    }

    #[test]
    fn dropping_the_observer_stops_its_callbacks() {
        let service_manager = FakeServiceManager::bound();
        let counts = Arc::new(Counts::default());
        let observer = observer_for(&service_manager, "svc", &counts);
        drop(observer);
        service_manager.send_event(event("svc", ServiceEvent_Type::kRegistered));
        service_manager.reply_query("svc", registered());
        assert_eq!(
            *counts.registered.lock().unwrap_or_else(|e| e.into_inner()),
            0
        );
    }
}

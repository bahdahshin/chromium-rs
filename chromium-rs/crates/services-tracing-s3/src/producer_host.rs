// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::ProducerHost` (`services/tracing/perfetto/producer_host.{h,cc}`).
//!
//! The service side of the Perfetto producer pair. It registers the data
//! sources of a process with Perfetto in `OnConnect()`, forwards the control
//! messages of Perfetto to the process's producer client, and passes the
//! commits of the producer on to Perfetto.
//!
//! The C++ class is both a mojo interface and a Perfetto `Producer`. In Rust
//! it implements [`mojom::ProducerHost`] and [`Producer`]. It is always held in
//! an `Rc`, because it gives Perfetto and the callbacks a weak reference to
//! itself: [`ProducerHost::new`] builds it that way.
//!
//! Differences from the C++:
//! - For a commit or a registration before `Initialize` succeeded, the port
//!   does nothing. The C++ expects `producer_endpoint_` to be set then. A commit callback is dropped, which closes the reply.
//! - The `DCHECK`s are `debug_assert!`s. The `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   checks are left out, since everything runs on one thread.
//! - `Initialize` is generic over the [`SharedMemoryMapper`]. The C++ builds
//!   the `ChromeBaseSharedMemory` itself, and the mapper is the place where the
//!   system calls are.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::tracing::public::mojom::perfetto_service as mojom;
use services_tracing_s1::shared_memory::{ChromeBaseSharedMemory, SharedMemoryMapper};
use services_tracing_s4::perfetto::{DataSourceConfig, DataSourceDescriptor};

use crate::commit_data_request_mojom_traits::CommitDataRequest;
use crate::perfetto_api::{
    DataSourceInstanceId, FlushRequestId, Producer, ServiceProducerEndpoint, SharedMemory,
    TracingService,
};

/// `ProducerHost::InitializationResult`. The values are persisted to logs, so
/// they are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitializationResult {
    Success = 0,
    SmbMappingFailed = 1,
    SmbNotAdopted = 2,
    ProducerEndpointConstructionFailed = 3,
}

impl InitializationResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ProducerEndpointConstructionFailed;
}

impl<M: SharedMemoryMapper + 'static> SharedMemory for ChromeBaseSharedMemory<M>
where
    M::Mapping: 'static,
{
    fn start(&self) -> &[u8] {
        ChromeBaseSharedMemory::start(self)
    }

    fn size(&self) -> usize {
        ChromeBaseSharedMemory::size(self)
    }
}

/// The callback that sees every commit, for the tests.
pub type CommitDataObserver = Rc<dyn Fn(&CommitDataRequest)>;

/// `tracing::ProducerHost`.
pub struct ProducerHost {
    weak_self: Weak<ProducerHost>,
    on_initial_data_sources_registered: RefCell<Option<Box<dyn FnOnce()>>>,
    producer_client: RefCell<Option<Remote<dyn mojom::ProducerClient>>>,
    /// The endpoint is shared, so that a call into it does not keep a borrow of
    /// this host while it runs.
    producer_endpoint: RefCell<Option<Rc<dyn ServiceProducerEndpoint>>>,
    on_commit_callback_for_testing: RefCell<Option<CommitDataObserver>>,
}

impl ProducerHost {
    /// `ProducerHost(on_initial_data_sources_registered)`. The callback may be
    /// absent (`base::NullCallback()`).
    pub fn new(on_initial_data_sources_registered: Option<Box<dyn FnOnce()>>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            on_initial_data_sources_registered: RefCell::new(on_initial_data_sources_registered),
            producer_client: RefCell::new(None),
            producer_endpoint: RefCell::new(None),
            on_commit_callback_for_testing: RefCell::new(None),
        })
    }

    /// `Initialize(producer_client, service, name, shared_memory, page_size)`:
    /// registers the producer with Perfetto, connects it to the producer client,
    /// and sets up the shared memory buffer.
    pub fn initialize<M: SharedMemoryMapper + 'static>(
        self: &Rc<Self>,
        producer_client: PendingRemote<dyn mojom::ProducerClient>,
        service: &dyn TracingService,
        name: &str,
        shared_memory: UnsafeSharedMemoryRegion,
        shared_memory_buffer_page_size_bytes: u64,
    ) -> InitializationResult
    where
        M::Mapping: 'static,
    {
        debug_assert!(self.producer_endpoint.borrow().is_none());
        *self.producer_client.borrow_mut() = Some(producer_client.bind());

        let shm = ChromeBaseSharedMemory::<M>::from_region(shared_memory);
        // We may fail to map the buffer provided by the ProducerClient.
        if shm.start().is_empty() {
            return InitializationResult::SmbMappingFailed;
        }
        let shm_size = shm.size();
        let shm: Rc<dyn SharedMemory> = Rc::new(shm);

        // In some cases, the service may deny the producer connection (for
        // example, if too many producers are registered).
        let as_producer: Rc<dyn Producer> = self.clone();
        let weak_producer: Weak<dyn Producer> = Rc::downgrade(&as_producer);
        let endpoint = service.connect_producer(
            weak_producer,
            name,
            shm_size,
            shared_memory_buffer_page_size_bytes as usize,
            shm,
        );
        let Some(endpoint) = endpoint else {
            return InitializationResult::ProducerEndpointConstructionFailed;
        };
        // The endpoint is kept even if the service did not adopt the memory, as
        // in the C++ code.
        let adopted = endpoint.shared_memory_adopted();
        *self.producer_endpoint.borrow_mut() = Some(Rc::from(endpoint));

        // The service adopts the shared memory buffer provided by the
        // ProducerClient as long as it is correctly sized.
        if !adopted {
            return InitializationResult::SmbNotAdopted;
        }
        // The arbiter binding for the client API is not implemented in the C++ yet.
        InitializationResult::Success
    }

    /// `set_on_commit_callback_for_testing_`: the callback runs with every
    /// commit, before it is passed on.
    pub fn set_on_commit_callback_for_testing(&self, callback: Option<CommitDataObserver>) {
        *self.on_commit_callback_for_testing.borrow_mut() = callback;
    }

    /// The endpoint, if it is there. The borrow of the field is not held by
    /// the caller.
    fn endpoint(&self) -> Option<Rc<dyn ServiceProducerEndpoint>> {
        self.producer_endpoint.borrow().clone()
    }

    /// Whether the producer client is still connected: `if (producer_client_)`.
    fn client_is_bound(&self) -> bool {
        self.producer_client
            .borrow()
            .as_ref()
            .is_some_and(|client| client.is_connected())
    }

    /// Sends a message to the producer client. A client that is not connected
    /// drops it, as mojo does.
    fn with_client(&self, send: impl FnOnce(&(dyn mojom::ProducerClient + 'static)) + 'static) {
        if let Some(client) = self.producer_client.borrow().as_ref() {
            client.call(send);
        }
    }

    /// `CommitData(data_request, callback)`, after the mojom conversion.
    fn commit_data_impl(&self, data_request: CommitDataRequest, callback: Box<dyn FnOnce()>) {
        let testing_callback = self.on_commit_callback_for_testing.borrow().clone();
        if let Some(testing_callback) = testing_callback {
            testing_callback(&data_request);
        }
        let Some(endpoint) = self.endpoint() else {
            // Nothing to commit to before `Initialize`.
            return;
        };
        // This assumes that CommitData() runs the callback synchronously.
        let slot = Rc::new(RefCell::new(Some(callback)));
        let run_slot = slot.clone();
        endpoint.commit_data(
            &data_request,
            Some(Box::new(move || {
                let callback = run_slot.borrow_mut().take();
                if let Some(callback) = callback {
                    callback();
                }
            })),
        );
        // Should have been run synchronously above.
        debug_assert!(slot.borrow().is_none());
    }

    /// `OnInitialDataSourcesRegistered()`, which runs the callback once.
    fn run_on_initial_data_sources_registered(&self) {
        let callback = self.on_initial_data_sources_registered.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// Calls `use_endpoint` if the endpoint is there.
    fn with_endpoint(&self, use_endpoint: impl FnOnce(&(dyn ServiceProducerEndpoint + 'static))) {
        if let Some(endpoint) = self.endpoint() {
            use_endpoint(endpoint.as_ref());
        }
    }
}

impl Drop for ProducerHost {
    fn drop(&mut self) {
        // Manually reset to prevent any callbacks from the ProducerEndpoint when
        // we're in a half-destructed state.
        self.producer_endpoint.get_mut().take();
    }
}

impl Producer for ProducerHost {
    fn on_connect(&self) {}

    /// Deliberately empty. The service invokes this after the producer endpoint
    /// is destroyed.
    fn on_disconnect(&self) {}

    fn on_tracing_setup(&self) {
        self.with_client(|client| client.on_tracing_start());
    }

    fn setup_data_source(&self, id: DataSourceInstanceId, config: &DataSourceConfig) {
        if self.client_is_bound() {
            let config = config.to_mojom();
            self.with_client(move |client| client.setup_data_source(id, config));
        }
    }

    fn start_data_source(&self, id: DataSourceInstanceId, _config: &DataSourceConfig) {
        let weak = self.weak_self.clone();
        self.with_client(move |client| {
            client.start_data_source(
                id,
                Box::new(move || {
                    if let Some(host) = weak.upgrade() {
                        host.with_endpoint(|endpoint| endpoint.notify_data_source_started(id));
                    }
                }),
            );
        });
    }

    fn stop_data_source(&self, id: DataSourceInstanceId) {
        if self.client_is_bound() {
            let weak = self.weak_self.clone();
            self.with_client(move |client| {
                client.stop_data_source(
                    id,
                    Box::new(move || {
                        if let Some(host) = weak.upgrade() {
                            host.with_endpoint(|endpoint| endpoint.notify_data_source_stopped(id));
                        }
                    }),
                );
            });
        }
    }

    fn flush(&self, id: FlushRequestId, data_source_ids: &[DataSourceInstanceId]) {
        debug_assert!(self.client_is_bound());
        let data_source_ids = data_source_ids.to_vec();
        self.with_client(move |client| client.flush(id, data_source_ids));
    }

    fn clear_incremental_state(&self, _data_source_ids: &[DataSourceInstanceId]) {
        debug_assert!(self.client_is_bound());
        self.with_client(|client| client.clear_incremental_state());
    }
}

impl mojom::ProducerHost for ProducerHost {
    /// The data comes from a child process that may be compromised. There is no
    /// check here: the endpoint's `CommitData` is written to deal with
    /// malformed input.
    fn commit_data(&self, data_request: mojom::CommitDataRequest, callback: Box<dyn FnOnce()>) {
        self.commit_data_impl(CommitDataRequest::from_mojom(&data_request), callback);
    }

    fn register_data_source(&self, registration_info: mojom::DataSourceRegistration) {
        let descriptor = DataSourceDescriptor::from_mojom(registration_info);
        self.with_endpoint(|endpoint| endpoint.register_data_source(&descriptor));
    }

    fn on_initial_data_sources_registered(&self) {
        self.run_on_initial_data_sources_registered();
    }

    fn update_data_source(&self, registration_info: mojom::DataSourceRegistration) {
        let descriptor = DataSourceDescriptor::from_mojom(registration_info);
        self.with_endpoint(|endpoint| endpoint.update_data_source(&descriptor));
    }

    fn register_trace_writer(&self, writer_id: u32, target_buffer: u32) {
        self.with_endpoint(|endpoint| endpoint.register_trace_writer(writer_id, target_buffer));
    }

    fn unregister_trace_writer(&self, writer_id: u32) {
        self.with_endpoint(|endpoint| endpoint.unregister_trace_writer(writer_id));
    }
}

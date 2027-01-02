// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/tcp_socket/nearby_connections_tcp_socket_factory.{h,cc}`.
//!
//! The implementation of the `sharing.mojom.TcpSocketFactory` service that
//! creates the TCP sockets of the Nearby Connections WifiLan medium.
//!
//! Differences from the C++:
//! - The network context is reached through [`TcpSocketNetworkContext`], a
//!   trait with the two socket calls. The mojom `NetworkContext` has 106
//!   methods, and `impl TcpSocketNetworkContext for dyn NetworkContext` below
//!   forwards the two calls to it. Tests use a fake with two methods.
//! - `base::OneShotTimer` is a delayed task of the [`TaskQueue`] that the
//!   factory is given. The C++ timer is stopped by cancelling the task.
//! - `base::Unretained(this)` and `base::WeakPtr` are replaced by a `Weak` of
//!   the map of connect tasks, and of a liveness token of the factory. When
//!   the factory is dropped, no callback of it runs.
//! - A network callback that arrives after the timeout is ignored: the C++
//!   invalidates its weak pointers, so the callback is never run.
//! - `base::UmaHistogramTimes` records its sample in milliseconds into the
//!   [`Histograms`] that the factory is given.
//! - The `CHECK`s that are `NotFatalUntil::M160` do not end the process, so
//!   a task that is missing from the map is ignored.
//! - The traffic annotation is only passed on. It has the value of the
//!   test annotation in the unit tests, where only equality is checked.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::{Random, SystemRandom, UnguessableToken};
use chromium_mojom::bindings::{
    DataPipeConsumer, DataPipeProducer, PendingReceiver, PendingRemote,
};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::tcp_server_socket_port::TcpServerSocketPort as MojomTcpServerSocketPort;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::tcp_socket_factory::TcpSocketFactory;
use chromium_mojom::services::network::public::mojom::address_list::AddressList;
use chromium_mojom::services::network::public::mojom::ip_address::IPAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use chromium_mojom::services::network::public::mojom::tcp_socket::{
    SocketObserver, TCPConnectedSocket, TCPConnectedSocketOptions, TCPServerSocket,
    TCPServerSocketOptions,
};
use net_base_s2::net_errors::{ERR_FAILED, ERR_TIMED_OUT, OK};

/// The histogram of `base::UmaHistogramTimes`, which records milliseconds.
pub const TIME_TO_CONNECT_HISTOGRAM: &str = "Nearby.Connections.WifiLan.TimeToConnect";

/// The `CreateTCPServerSocketCallback` of the mojom interface.
pub type CreateTcpServerSocketCallback = Box<dyn FnOnce(i32, Option<IPEndPoint>)>;

/// The `CreateTCPConnectedSocketCallback` of the mojom interface.
pub type CreateTcpConnectedSocketCallback = Box<
    dyn FnOnce(
        i32,
        Option<IPEndPoint>,
        Option<IPEndPoint>,
        Option<DataPipeConsumer>,
        Option<DataPipeProducer>,
    ),
>;

/// The two socket calls of `network::mojom::NetworkContext` that this factory makes.
pub trait TcpSocketNetworkContext {
    /// `NetworkContext::CreateTCPServerSocket`.
    fn create_tcp_server_socket(
        &self,
        local_addr: IPEndPoint,
        options: TCPServerSocketOptions,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        socket: PendingReceiver<dyn TCPServerSocket>,
        callback: CreateTcpServerSocketCallback,
    );

    /// `NetworkContext::CreateTCPConnectedSocket`. The parameters are the C++
    /// ones, so there are more than clippy's default limit.
    #[allow(clippy::too_many_arguments)]
    fn create_tcp_connected_socket(
        &self,
        local_addr: Option<IPEndPoint>,
        remote_addr_list: AddressList,
        tcp_connected_socket_options: Option<TCPConnectedSocketOptions>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        socket: PendingReceiver<dyn TCPConnectedSocket>,
        observer: Option<PendingRemote<dyn SocketObserver>>,
        callback: CreateTcpConnectedSocketCallback,
    );
}

impl TcpSocketNetworkContext for dyn NetworkContext {
    fn create_tcp_server_socket(
        &self,
        local_addr: IPEndPoint,
        options: TCPServerSocketOptions,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        socket: PendingReceiver<dyn TCPServerSocket>,
        callback: CreateTcpServerSocketCallback,
    ) {
        NetworkContext::create_tcp_server_socket(
            self,
            local_addr,
            options,
            traffic_annotation,
            socket,
            callback,
        );
    }

    fn create_tcp_connected_socket(
        &self,
        local_addr: Option<IPEndPoint>,
        remote_addr_list: AddressList,
        tcp_connected_socket_options: Option<TCPConnectedSocketOptions>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        socket: PendingReceiver<dyn TCPConnectedSocket>,
        observer: Option<PendingRemote<dyn SocketObserver>>,
        callback: CreateTcpConnectedSocketCallback,
    ) {
        NetworkContext::create_tcp_connected_socket(
            self,
            local_addr,
            remote_addr_list,
            tcp_connected_socket_options,
            traffic_annotation,
            socket,
            observer,
            callback,
        );
    }
}

/// `NetworkContextGetter`: returns the network context, or `None` if there is none.
pub type NetworkContextGetter<N> = Rc<dyn Fn() -> Option<Rc<N>>>;

/// `NearbyConnectionsTcpSocketFactory::ConnectTask`: runs
/// `CreateTCPConnectedSocket` with a timeout of the caller's choosing.
pub struct ConnectTask {
    queue: TaskQueue,
    histograms: Histograms,
    /// `callback_`: taken when the task finishes, so it runs at most once.
    callback: RefCell<Option<CreateTcpConnectedSocketCallback>>,
    /// `task_`: the network call, taken by `run`.
    task: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `timer_`: the pending timeout, cancelled when the task finishes.
    timer: Cell<Option<TaskId>>,
    /// `start_time_`.
    start_time: Cell<TimeTicks>,
    /// False after the timeout. The network callback is then not run.
    accepts_network_result: Cell<bool>,
    weak_self: Weak<ConnectTask>,
}

impl ConnectTask {
    /// Builds the task. `callback` is the callback of the caller.
    #[allow(clippy::too_many_arguments)]
    fn new<N: TcpSocketNetworkContext + ?Sized + 'static>(
        queue: TaskQueue,
        histograms: Histograms,
        network_context: Rc<N>,
        local_addr: Option<IPEndPoint>,
        remote_addr_list: AddressList,
        tcp_connected_socket_options: Option<TCPConnectedSocketOptions>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        receiver: PendingReceiver<dyn TCPConnectedSocket>,
        observer: Option<PendingRemote<dyn SocketObserver>>,
        callback: CreateTcpConnectedSocketCallback,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self: &Weak<ConnectTask>| {
            let weak_for_network = weak_self.clone();
            let task: Box<dyn FnOnce()> = Box::new(move || {
                network_context.create_tcp_connected_socket(
                    local_addr,
                    remote_addr_list,
                    tcp_connected_socket_options,
                    traffic_annotation,
                    receiver,
                    observer,
                    Box::new(move |result, local, peer, receive, send| {
                        // The C++ binds this with a `WeakPtr` to the task.
                        let Some(task) = weak_for_network.upgrade() else {
                            return;
                        };
                        if task.accepts_network_result.get() {
                            task.on_finished(result, local, peer, receive, send);
                        }
                    }),
                );
            });
            ConnectTask {
                queue,
                histograms,
                callback: RefCell::new(Some(callback)),
                task: RefCell::new(Some(task)),
                timer: Cell::new(None),
                start_time: Cell::new(TimeTicks::default()),
                accepts_network_result: Cell::new(true),
                weak_self: weak_self.clone(),
            }
        })
    }

    /// `Run(timeout)`: starts the timer, then the network call. Only once.
    fn run(&self, timeout: TimeDelta) {
        let weak = self.weak_self.clone();
        let timer = self.queue.post_delayed(timeout, move || {
            if let Some(task) = weak.upgrade() {
                task.on_timeout();
            }
        });
        self.timer.set(Some(timer));
        self.start_time.set(self.queue.now_ticks());
        let task = self.task.borrow_mut().take();
        if let Some(task) = task {
            task();
        }
    }

    /// `OnFinished`.
    fn on_finished(
        &self,
        result: i32,
        local_addr: Option<IPEndPoint>,
        peer_addr: Option<IPEndPoint>,
        receive_stream: Option<DataPipeConsumer>,
        send_stream: Option<DataPipeProducer>,
    ) {
        if let Some(timer) = self.timer.take() {
            self.queue.cancel(timer);
        }
        if result == OK {
            let elapsed = self.queue.now_ticks() - self.start_time.get();
            self.histograms
                .record(TIME_TO_CONNECT_HISTOGRAM, elapsed.in_millis());
        }
        // Protects against a finish and a timeout that race.
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result, local_addr, peer_addr, receive_stream, send_stream);
        }
    }

    /// `OnTimeout`.
    fn on_timeout(&self) {
        self.accepts_network_result.set(false);
        self.on_finished(ERR_TIMED_OUT, None, None, None, None);
    }
}

/// `NearbyConnectionsTcpSocketFactory`: implements the mojom
/// `sharing.mojom.TcpSocketFactory` service.
pub struct NearbyConnectionsTcpSocketFactory<N: TcpSocketNetworkContext + ?Sized + 'static> {
    network_context_getter: NetworkContextGetter<N>,
    queue: TaskQueue,
    histograms: Histograms,
    random: Box<dyn Random>,
    /// `connect_tasks_`. Shared, so that the callbacks can reach it weakly.
    connect_tasks: Rc<RefCell<BTreeMap<UnguessableToken, Rc<ConnectTask>>>>,
    /// Dropped with the factory. The callbacks that it makes hold a `Weak` of it.
    liveness: Rc<()>,
}

impl<N: TcpSocketNetworkContext + ?Sized + 'static> NearbyConnectionsTcpSocketFactory<N> {
    /// `explicit NearbyConnectionsTcpSocketFactory(NetworkContextGetter)`.
    /// `queue` runs the timeouts. `histograms` gets the time to connect.
    pub fn new(
        network_context_getter: NetworkContextGetter<N>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            network_context_getter,
            queue,
            histograms,
            random: Box::new(SystemRandom),
            connect_tasks: Rc::new(RefCell::new(BTreeMap::new())),
            liveness: Rc::new(()),
        }
    }

    /// `OnTcpServerSocketCreated`, bound with a `WeakPtr` to the factory.
    fn wrap_tcp_server_socket_callback(
        &self,
        callback: CreateTcpServerSocketCallback,
    ) -> CreateTcpServerSocketCallback {
        let alive = Rc::downgrade(&self.liveness);
        Box::new(move |result, local_addr| {
            if alive.upgrade().is_some() {
                callback(result, local_addr);
            }
        })
    }

    /// `OnTcpConnectedSocketCreated`: runs the caller's callback, then erases the task.
    fn wrap_tcp_connected_socket_callback(
        &self,
        task_id: UnguessableToken,
        callback: CreateTcpConnectedSocketCallback,
    ) -> CreateTcpConnectedSocketCallback {
        let tasks = Rc::downgrade(&self.connect_tasks);
        Box::new(
            move |result, local_addr, peer_addr, receive_stream, send_stream| {
                callback(result, local_addr, peer_addr, receive_stream, send_stream);
                if let Some(tasks) = tasks.upgrade() {
                    // `CHECK(contains, NotFatalUntil::M160)`: a missing entry is ignored.
                    let removed = tasks.borrow_mut().remove(&task_id);
                    drop(removed);
                }
            },
        )
    }
}

impl<N: TcpSocketNetworkContext + ?Sized + 'static> TcpSocketFactory
    for NearbyConnectionsTcpSocketFactory<N>
{
    fn create_tcp_server_socket(
        &self,
        local_addr: IPAddress,
        port: MojomTcpServerSocketPort,
        backlog: u32,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        socket: PendingReceiver<dyn TCPServerSocket>,
        callback: Box<dyn FnOnce(i32, Option<IPEndPoint>)>,
    ) {
        let Some(network_context) = (self.network_context_getter)() else {
            callback(ERR_FAILED, None);
            return;
        };
        let options = TCPServerSocketOptions {
            backlog,
            ipv6_only: None,
            connection_tracker: None,
        };
        network_context.create_tcp_server_socket(
            IPEndPoint {
                address: local_addr,
                port: port.port,
            },
            options,
            traffic_annotation,
            socket,
            self.wrap_tcp_server_socket_callback(callback),
        );
    }

    fn create_tcp_connected_socket(
        &self,
        timeout: TimeDelta,
        local_addr: Option<IPEndPoint>,
        remote_addr_list: AddressList,
        tcp_connected_socket_options: Option<TCPConnectedSocketOptions>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        socket: PendingReceiver<dyn TCPConnectedSocket>,
        observer: Option<PendingRemote<dyn SocketObserver>>,
        callback: CreateTcpConnectedSocketCallback,
    ) {
        let Some(network_context) = (self.network_context_getter)() else {
            callback(ERR_FAILED, None, None, None, None);
            return;
        };

        let task_id = UnguessableToken::create(self.random.as_ref());
        let task = ConnectTask::new(
            self.queue.clone(),
            self.histograms.clone(),
            network_context,
            local_addr,
            remote_addr_list,
            tcp_connected_socket_options,
            traffic_annotation,
            socket,
            observer,
            self.wrap_tcp_connected_socket_callback(task_id, callback),
        );
        self.connect_tasks
            .borrow_mut()
            .insert(task_id, Rc::clone(&task));
        // The task may finish inside `run`, and then it is erased from the map.
        // The `Rc` held here keeps it alive until `run` returns.
        task.run(timeout);
    }
}

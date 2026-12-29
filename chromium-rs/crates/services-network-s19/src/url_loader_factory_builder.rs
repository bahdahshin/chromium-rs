// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/url_loader_factory_builder.{h,cc}`.
//!
//! `URLLoaderFactoryBuilder` builds a `URLLoaderFactory` whose requests go
//! through interceptors, in the order of the [`URLLoaderFactoryBuilder::append`]
//! calls, and then to a terminal factory. The pipes are the `chromium-mojom`
//! bindings, which deliver the calls through a [`TaskQueue`].
//!
//! Differences from the C++:
//!
//! - `mojo::FusePipes` is not in the bindings. [`URLLoaderFactoryBuilder::finish_into_receiver`]
//!   gets the same routing by binding the given receiver to a forwarder that
//!   calls the head of the chain. The returned [`Receiver`] keeps the
//!   forwarder alive: drop it and the pipe is closed.
//! - The C++ `Finish<OutType>` template is three methods here:
//!   [`URLLoaderFactoryBuilder::finish`] (a shared factory, the default),
//!   [`URLLoaderFactoryBuilder::finish_pending`] and
//!   [`URLLoaderFactoryBuilder::finish_into_receiver`]. Each takes a
//!   [`Terminal`], which is the C++ `terminal_args`.
//! - The network context is the small trait [`CreateURLLoaderFactory`], which
//!   every `mojom::NetworkContext` implements. The builder uses only that one
//!   method.
//! - The C++ `CHECK`s are `assert!`s, with a `# Panics` note.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::network_context::{
    NetworkContext, URLLoaderFactoryParams,
};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s13::wrapper_shared_url_loader_factory::WrapperSharedURLLoaderFactory;

/// `mojom::NetworkContext::CreateURLLoaderFactory`, the one method of a network
/// context that the builder uses. Every [`NetworkContext`] has it.
pub trait CreateURLLoaderFactory {
    /// Creates the factory that `receiver` is bound to, with `params`.
    fn create_url_loader_factory(
        &self,
        receiver: PendingReceiver<dyn URLLoaderFactory>,
        params: URLLoaderFactoryParams,
    );
}

impl<T: NetworkContext + ?Sized> CreateURLLoaderFactory for T {
    fn create_url_loader_factory(
        &self,
        receiver: PendingReceiver<dyn URLLoaderFactory>,
        params: URLLoaderFactoryParams,
    ) {
        NetworkContext::create_url_loader_factory(self, receiver, params);
    }
}

/// The terminal of a builder: the `terminal_args` of the C++ `Finish()`.
pub enum Terminal {
    /// A `mojo::Remote<mojom::URLLoaderFactory>`. Only for the connecting
    /// `Finish` variants, as in the C++.
    Remote(Remote<dyn URLLoaderFactory>),
    /// A `mojo::PendingRemote<mojom::URLLoaderFactory>`.
    PendingRemote(PendingRemote<dyn URLLoaderFactory>),
    /// A `scoped_refptr<SharedURLLoaderFactory>`.
    Shared(Rc<dyn SharedURLLoaderFactory>),
    /// A `mojom::NetworkContext` and its `URLLoaderFactoryParams`.
    Context(Rc<dyn CreateURLLoaderFactory>, Box<URLLoaderFactoryParams>),
}

/// The head and the tail of the chain of interceptors: `head_` and `tail_`.
struct Chain {
    /// The remote that the builder hands out.
    head: PendingRemote<dyn URLLoaderFactory>,
    /// The receiver that the last interceptor is connected to.
    tail: PendingReceiver<dyn URLLoaderFactory>,
}

/// `network::URLLoaderFactoryBuilder`.
pub struct URLLoaderFactoryBuilder {
    queue: TaskQueue,
    /// `None` if there are no interceptors. Otherwise the chain is
    /// `head -(interceptors)-> tail`.
    chain: Option<Chain>,
    target_network: NetworkHandle,
    num_interceptors: usize,
}

/// Forwards each call to the remote that it holds. It is the receiver of a
/// `Finish` into a receiver, instead of `mojo::FusePipes`.
struct ForwardingFactory {
    remote: Remote<dyn URLLoaderFactory>,
}

impl URLLoaderFactory for ForwardingFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.remote.call(move |factory| {
            factory.create_loader_and_start(
                loader,
                request_id,
                options,
                request,
                client,
                traffic_annotation,
            );
        });
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        self.remote
            .call(move |target| URLLoaderFactory::clone(target, factory));
    }
}

impl URLLoaderFactoryBuilder {
    /// Creates a builder with no interceptors. The pipes are on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            chain: None,
            target_network: INVALID_NETWORK_HANDLE,
            num_interceptors: 0,
        }
    }

    /// `Append()`. Adds an interceptor. The caller binds the returned receiver
    /// to the interceptor, and connects the returned remote to the interceptor's
    /// target.
    pub fn append(
        &mut self,
    ) -> (
        PendingReceiver<dyn URLLoaderFactory>,
        PendingRemote<dyn URLLoaderFactory>,
    ) {
        self.num_interceptors += 1;
        match self.chain.take() {
            None => {
                let (head, head_receiver) = pipe(&self.queue);
                let (tail_remote, tail) = pipe(&self.queue);
                self.chain = Some(Chain { head, tail });
                (head_receiver, tail_remote)
            }
            Some(chain) => {
                // The chain after this call is: the previous tail, the new
                // interceptor, and a new pipe to the new tail.
                let (factory_remote, tail) = pipe(&self.queue);
                self.chain = Some(Chain {
                    head: chain.head,
                    tail,
                });
                (chain.tail, factory_remote)
            }
        }
    }

    /// `IsEmpty()`: there are no interceptors.
    fn is_empty(&self) -> bool {
        self.chain.is_none()
    }

    /// `SetTargetNetwork`.
    pub fn set_target_network(&mut self, target_network: NetworkHandle) {
        self.target_network = target_network;
    }

    /// `RequiresFreshFactory()`: whether a new factory is needed, because the
    /// factory must be made for a target network.
    pub fn requires_fresh_factory(&self) -> bool {
        self.target_network != INVALID_NETWORK_HANDLE
    }

    /// `target_network_for_testing()`.
    pub fn target_network_for_testing(&self) -> NetworkHandle {
        self.target_network
    }

    /// `num_interceptors()`.
    pub fn num_interceptors(&self) -> usize {
        self.num_interceptors
    }

    /// `Finish()` with the default output: a shared factory. The output is the
    /// terminal itself if there are no interceptors and no target network.
    pub fn finish(mut self, terminal: Terminal) -> Rc<dyn SharedURLLoaderFactory> {
        self.add_empty_interceptor_for_target_network();
        match self.chain.take() {
            None => match terminal {
                Terminal::Shared(shared) => shared,
                other => {
                    let remote = other.into_pending(&self.queue);
                    Rc::new(WrapperSharedURLLoaderFactory::from_pending(
                        self.queue.clone(),
                        remote,
                    ))
                }
            },
            Some(chain) => {
                self.connect_terminal(chain.tail, terminal);
                Rc::new(WrapperSharedURLLoaderFactory::from_pending(
                    self.queue.clone(),
                    chain.head,
                ))
            }
        }
    }

    /// `Finish()` with a `PendingRemote` output.
    pub fn finish_pending(mut self, terminal: Terminal) -> PendingRemote<dyn URLLoaderFactory> {
        self.add_empty_interceptor_for_target_network();
        match self.chain.take() {
            None => terminal.into_pending(&self.queue),
            Some(chain) => {
                self.connect_terminal(chain.tail, terminal);
                chain.head
            }
        }
    }

    /// `Finish(PendingReceiver, ...)`. The receiver is connected to the head of
    /// the chain, so its calls reach the interceptors. If there are no
    /// interceptors, the receiver is connected to the terminal directly, and
    /// `None` is returned. Otherwise the returned receiver must be kept: it
    /// keeps the connection open.
    pub fn finish_into_receiver(
        self,
        receiver: PendingReceiver<dyn URLLoaderFactory>,
        terminal: Terminal,
    ) -> Option<Receiver<dyn URLLoaderFactory>> {
        let Self {
            queue: _,
            chain,
            target_network,
            num_interceptors: _,
        } = self;
        match chain {
            None => {
                connect_terminal(target_network, receiver, terminal);
                None
            }
            Some(chain) => {
                connect_terminal(target_network, chain.tail, terminal);
                let forwarder: Rc<dyn URLLoaderFactory> = Rc::new(ForwardingFactory {
                    remote: chain.head.bind(),
                });
                Some(receiver.bind(forwarder))
            }
        }
    }

    /// `if (target_network_ != kInvalid && IsEmpty())`: adds an interceptor
    /// that passes the calls on, so that the connection to the terminal can set
    /// the target network.
    fn add_empty_interceptor_for_target_network(&mut self) {
        if self.target_network != INVALID_NETWORK_HANDLE && self.is_empty() {
            let (head, tail) = pipe(&self.queue);
            self.chain = Some(Chain { head, tail });
        }
    }

    /// `ConnectTerminal`: connects `receiver` to the terminal.
    fn connect_terminal(
        &self,
        receiver: PendingReceiver<dyn URLLoaderFactory>,
        terminal: Terminal,
    ) {
        connect_terminal(self.target_network, receiver, terminal);
    }
}

impl Terminal {
    /// `WrapAs<PendingRemote>`: the pending remote of a factory that the
    /// terminal makes. A remote or a pending remote is passed on as it is.
    fn into_pending(self, queue: &TaskQueue) -> PendingRemote<dyn URLLoaderFactory> {
        match self {
            Terminal::PendingRemote(remote) => remote,
            Terminal::Remote(remote) => remote.unbind(),
            Terminal::Shared(shared) => {
                let (remote, receiver) = pipe(queue);
                shared.clone_receiver(receiver);
                remote
            }
            Terminal::Context(context, params) => {
                let (remote, receiver) = pipe(queue);
                context.create_url_loader_factory(receiver, *params);
                remote
            }
        }
    }
}

/// `ConnectTerminal`: connects `receiver` to the terminal.
///
/// # Panics
///
/// Panics if `target_network` is set and the terminal is a factory that already
/// exists. The C++ `CHECK` ends the process.
fn connect_terminal(
    target_network: NetworkHandle,
    receiver: PendingReceiver<dyn URLLoaderFactory>,
    terminal: Terminal,
) {
    let check_no_target_network = || {
        assert_eq!(
            target_network, INVALID_NETWORK_HANDLE,
            "target_network set on builder but terminal is an already created factory."
        );
    };
    match terminal {
        Terminal::Context(context, mut params) => {
            if target_network != INVALID_NETWORK_HANDLE {
                params.target_network = Some(target_network);
            }
            context.create_url_loader_factory(receiver, *params);
        }
        Terminal::Remote(remote) => {
            check_no_target_network();
            remote.call(move |factory| URLLoaderFactory::clone(factory, receiver));
        }
        Terminal::PendingRemote(pending) => {
            check_no_target_network();
            pending
                .bind()
                .call(move |factory| URLLoaderFactory::clone(factory, receiver));
        }
        Terminal::Shared(shared) => {
            check_no_target_network();
            shared.clone_receiver(receiver);
        }
    }
}

/// `PendingSharedURLLoaderFactoryWithBuilder`: a pending factory that is made
/// by a builder, with a pending terminal factory.
pub struct PendingSharedURLLoaderFactoryWithBuilder {
    factory_builder: URLLoaderFactoryBuilder,
    terminal_pending_factory: Box<dyn PendingSharedURLLoaderFactory>,
}

impl PendingSharedURLLoaderFactoryWithBuilder {
    /// Takes the builder and the pending terminal factory.
    pub fn new(
        factory_builder: URLLoaderFactoryBuilder,
        terminal_pending_factory: Box<dyn PendingSharedURLLoaderFactory>,
    ) -> Self {
        Self {
            factory_builder,
            terminal_pending_factory,
        }
    }
}

impl PendingSharedURLLoaderFactory for PendingSharedURLLoaderFactoryWithBuilder {
    /// `CreateFactory()`: finishes the builder with the terminal.
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        let this = *self;
        let terminal = <dyn SharedURLLoaderFactory>::create(this.terminal_pending_factory);
        this.factory_builder.finish(Terminal::Shared(terminal))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, ReceiverSet, Remote};
    use chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides;
    use chromium_mojom::services::network::public::mojom::isolation_info::IsolationInfo;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::network_context::{
        TrustTokenOperationPolicyVerdict, URLLoaderFactoryParams,
    };
    use chromium_mojom::services::network::public::mojom::originating_process_id::{
        BrowserProcessId, OriginatingProcessId,
    };
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;

    use super::*;

    // The C++ test shows, through logging interceptors, the order of the
    // factories that a request goes through. The fakes here log the same way.

    type Logs = Rc<RefCell<Vec<String>>>;
    type Kept = Rc<RefCell<Vec<Rc<dyn SharedURLLoaderFactory>>>>;

    /// The state that the fakes share: the queue, the log, and the factories
    /// that are kept alive until the end of the test.
    #[derive(Clone)]
    struct Env {
        queue: TaskQueue,
        logs: Logs,
        kept: Kept,
    }

    impl Env {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                logs: Rc::default(),
                kept: Rc::default(),
            }
        }

        fn logs(&self) -> Vec<String> {
            self.logs.borrow().clone()
        }
    }

    /// `LoggingURLLoaderFactory`: logs each request, and forwards it to its
    /// target if it has one. Clones of it share the factory.
    struct LoggingFactory {
        logs: Logs,
        name: String,
        target: Option<Remote<dyn URLLoaderFactory>>,
        receivers: ReceiverSet<dyn URLLoaderFactory>,
        this: Weak<LoggingFactory>,
    }

    /// The target of a receiver of a [`LoggingFactory`]. It holds a `Weak`, so
    /// that the factory does not keep itself alive through its receivers.
    struct WeakFactory(Weak<LoggingFactory>);

    impl URLLoaderFactory for WeakFactory {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            request_id: i32,
            options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            if let Some(factory) = self.0.upgrade() {
                URLLoaderFactory::create_loader_and_start(
                    &*factory,
                    loader,
                    request_id,
                    options,
                    request,
                    client,
                    traffic_annotation,
                );
            }
        }

        fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
            if let Some(this) = self.0.upgrade() {
                URLLoaderFactory::clone(&*this, factory);
            }
        }
    }

    impl URLLoaderFactory for LoggingFactory {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            request_id: i32,
            options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.logs.borrow_mut().push(self.name.clone());
            if let Some(target) = &self.target {
                target.call(move |factory| {
                    factory.create_loader_and_start(
                        loader,
                        request_id,
                        options,
                        request,
                        client,
                        traffic_annotation,
                    );
                });
            }
        }

        fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
            let target: Rc<dyn URLLoaderFactory> = Rc::new(WeakFactory(self.this.clone()));
            self.receivers.add(target, factory);
        }
    }

    impl SharedURLLoaderFactory for LoggingFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            // The C++ `Clone()` is NOTREACHED in the test, and no test calls it.
            panic!("clone_pending is not used by these tests");
        }
    }

    /// `LoggingURLLoaderFactory::Create`: a factory that logs under `name` and
    /// forwards to `target`. It is kept alive by `env`.
    fn create_factory(
        env: &Env,
        name: &str,
        target: Option<PendingRemote<dyn URLLoaderFactory>>,
    ) -> Rc<dyn SharedURLLoaderFactory> {
        let factory = Rc::new_cyclic(|this| LoggingFactory {
            logs: env.logs.clone(),
            name: name.to_string(),
            target: target.map(PendingRemote::bind),
            receivers: ReceiverSet::default(),
            this: this.clone(),
        });
        let shared: Rc<dyn SharedURLLoaderFactory> = factory;
        env.kept.borrow_mut().push(shared.clone());
        shared
    }

    /// `LoggingURLLoaderFactory::CreateTerminal`: a factory with no target.
    fn create_terminal(env: &Env, name: &str) -> Rc<dyn SharedURLLoaderFactory> {
        create_factory(env, name, None)
    }

    /// `CreateTerminalPendingRemote`.
    fn create_terminal_pending_remote(
        env: &Env,
        name: &str,
    ) -> PendingRemote<dyn URLLoaderFactory> {
        let (remote, receiver) = pipe(&env.queue);
        create_terminal(env, name).clone_receiver(receiver);
        remote
    }

    /// `LoggingNetworkContext`: each factory that it creates is a terminal.
    struct LoggingNetworkContext {
        env: Env,
        name: String,
    }

    impl CreateURLLoaderFactory for LoggingNetworkContext {
        fn create_url_loader_factory(
            &self,
            receiver: PendingReceiver<dyn URLLoaderFactory>,
            _params: URLLoaderFactoryParams,
        ) {
            create_terminal(&self.env, &self.name).clone_receiver(receiver);
        }
    }

    /// `mojom::URLLoaderFactoryParams::New()`, with the defaults of the mojom.
    fn url_loader_factory_params() -> URLLoaderFactoryParams {
        URLLoaderFactoryParams {
            process_id: OriginatingProcessId::BrowserProcessId(BrowserProcessId {}),
            request_initiator_origin_lock: None,
            is_orb_enabled: false,
            ignore_isolated_world_origin: true,
            isolated_world_origin_lock: None,
            unsafe_non_webby_initiator: false,
            disable_web_security: false,
            header_client: None,
            isolation_info: IsolationInfo::default(),
            disable_secure_dns: false,
            is_trusted: true,
            is_outermost_main_frame: false,
            automatically_assign_isolation_info: false,
            top_frame_id: None,
            factory_override: None,
            client_security_state: None,
            coep_reporter: None,
            dip_reporter: None,
            cookie_observer: None,
            trust_token_observer: None,
            shared_dictionary_observer: None,
            url_loader_network_observer: None,
            devtools_observer: None,
            device_bound_session_observer: None,
            trust_token_issuance_policy: TrustTokenOperationPolicyVerdict::kPotentiallyPermit,
            trust_token_redemption_policy: TrustTokenOperationPolicyVerdict::kPotentiallyPermit,
            debug_tag: String::new(),
            cookie_setting_overrides: CookieSettingOverrides::default(),
            devtools_cookie_setting_overrides: CookieSettingOverrides::default(),
            require_cross_site_request_for_cookies: false,
            ignore_factory_reset: false,
            is_main_frame_origin_recently_accessed: false,
            renderer_accessible_http_cache_write_enabled: false,
            network_restrictions_id: None,
            prefer_factory_site_for_cookies: false,
            target_network: None,
            is_storage_access_potentially_allowed: true,
            devtools_throttling_profile_id: None,
        }
    }

    /// `AddInterceptors`: appends `count` interceptors named `Interceptor1`,
    /// `Interceptor2`, and so on.
    fn add_interceptors(env: &Env, builder: &mut URLLoaderFactoryBuilder, count: usize) {
        for i in 0..count {
            let (receiver, remote) = builder.append();
            let interceptor = create_factory(env, &format!("Interceptor{}", i + 1), Some(remote));
            interceptor.clone_receiver(receiver);
        }
    }

    /// `CreateLoaderAndStart` on a factory: a request with a new loader and
    /// client pipe.
    fn create_loader_and_start(env: &Env, factory: &dyn URLLoaderFactory) {
        let (_loader_remote, loader) = pipe::<dyn URLLoader>(&env.queue);
        let (client_remote, _client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
        factory.create_loader_and_start(
            loader,
            0,
            0,
            URLRequest::default(),
            client_remote,
            MutableNetworkTrafficAnnotationTag::default(),
        );
    }

    /// `CreateLoaderAndStart` on a `mojo::Remote`.
    fn create_loader_and_start_remote(env: &Env, remote: &Remote<dyn URLLoaderFactory>) {
        let (_loader_remote, loader) = pipe::<dyn URLLoader>(&env.queue);
        let (client_remote, _client_receiver) = pipe::<dyn URLLoaderClient>(&env.queue);
        remote.call(move |factory| {
            factory.create_loader_and_start(
                loader,
                0,
                0,
                URLRequest::default(),
                client_remote,
                MutableNetworkTrafficAnnotationTag::default(),
            );
        });
    }

    #[test]
    fn basic() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        let terminal = create_terminal(&env, "Terminal");
        let result = builder.finish(Terminal::Shared(terminal));

        create_loader_and_start(&env, &*result);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    fn empty() {
        let env = Env::new();
        let builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        let terminal = create_terminal(&env, "Terminal");
        let result = builder.finish(Terminal::Shared(terminal));

        create_loader_and_start(&env, &*result);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Terminal"]);
    }

    #[test]
    fn requires_fresh_factory() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        assert!(!builder.requires_fresh_factory());
        builder.set_target_network(1);
        assert!(builder.requires_fresh_factory());
        builder.set_target_network(INVALID_NETWORK_HANDLE);
        assert!(!builder.requires_fresh_factory());
    }

    #[test]
    fn basic_with_pending_receiver() {
        let env = Env::new();
        let (root_pending, root_receiver) = pipe(&env.queue);
        let root_remote = root_pending.bind();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        let terminal = create_terminal(&env, "Terminal");

        // The receiver is kept: it keeps the forwarder of the chain alive.
        let _forwarder = builder.finish_into_receiver(root_receiver, Terminal::Shared(terminal));

        create_loader_and_start_remote(&env, &root_remote);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    fn empty_with_pending_receiver() {
        let env = Env::new();
        let (root_pending, root_receiver) = pipe(&env.queue);
        let root_remote = root_pending.bind();
        let builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        let terminal = create_terminal(&env, "Terminal");

        let forwarder = builder.finish_into_receiver(root_receiver, Terminal::Shared(terminal));
        assert!(forwarder.is_none());

        create_loader_and_start_remote(&env, &root_remote);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Terminal"]);
    }

    #[test]
    fn add_interceptors_by_reference() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        assert_eq!(builder.num_interceptors(), 2);
        let terminal = create_terminal(&env, "Terminal");
        let result = builder.finish(Terminal::Shared(terminal));

        create_loader_and_start(&env, &*result);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    fn add_no_interceptors_by_reference() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 0);
        let terminal = create_terminal(&env, "Terminal");
        let result = builder.finish(Terminal::Shared(terminal));

        create_loader_and_start(&env, &*result);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Terminal"]);
    }

    #[test]
    fn url_loader_factory_from_terminal_pending_remote() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        let terminal = create_terminal_pending_remote(&env, "Terminal");
        let result = builder.finish(Terminal::PendingRemote(terminal));

        create_loader_and_start(&env, &*result);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    fn url_loader_factory_from_terminal_network_context() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        let context = LoggingNetworkContext {
            env: env.clone(),
            name: "Terminal".to_string(),
        };
        let result = builder.finish(Terminal::Context(
            Rc::new(context),
            Box::new(url_loader_factory_params()),
        ));

        create_loader_and_start(&env, &*result);
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    fn pending_remote_from_terminal_pending_remote() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        let terminal = create_terminal_pending_remote(&env, "Terminal");
        let result = builder.finish_pending(Terminal::PendingRemote(terminal));

        create_loader_and_start_remote(&env, &result.bind());
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    fn pending_remote_from_terminal_network_context() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        add_interceptors(&env, &mut builder, 2);
        let context = LoggingNetworkContext {
            env: env.clone(),
            name: "Terminal".to_string(),
        };
        let result = builder.finish_pending(Terminal::Context(
            Rc::new(context),
            Box::new(url_loader_factory_params()),
        ));

        create_loader_and_start_remote(&env, &result.bind());
        env.queue.run_until_idle();

        assert_eq!(env.logs(), ["Interceptor1", "Interceptor2", "Terminal"]);
    }

    #[test]
    #[should_panic(expected = "target_network set on builder")]
    fn finish_with_target_network_asserts_for_shared_terminal() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        builder.set_target_network(123);
        let terminal = create_terminal(&env, "Terminal");
        let _ = builder.finish(Terminal::Shared(terminal));
    }

    #[test]
    #[should_panic(expected = "target_network set on builder")]
    fn finish_with_target_network_asserts_for_pending_remote_terminal() {
        let env = Env::new();
        let mut builder = URLLoaderFactoryBuilder::new(env.queue.clone());
        builder.set_target_network(123);
        let (terminal_remote, _terminal_receiver) = pipe(&env.queue);
        let _ = builder.finish_pending(Terminal::PendingRemote(terminal_remote));
    }
}

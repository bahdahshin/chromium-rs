// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `services/tracing/public/cpp/perfetto/perfetto_traced_process.{h,cc}`.
//!
//! [`PerfettoTracedProcess`] is the process-level state that the Perfetto
//! tracing system expects. [`DataSourceBase`] is the base of the data sources
//! that run on it, and [`DataSourceProxy`] adapts such a data source to the
//! Perfetto client library.
//!
//! The C++ class is process-wide. Here the instance is held per thread, as the
//! other process-wide state of this crate is (see
//! [`crate::trace_startup_config`]), because the tests run on several threads.
//!
//! Everything that the C++ gets from outside this file is reached through
//! [`PerfettoEnvironment`]: the Perfetto client library (`perfetto::Tracing`,
//! `perfetto::Platform`, `perfetto::TracingPolicy`, `perfetto::TrackEvent`),
//! `base::Thread`, `base::tracing::PerfettoPlatform`, `PerfettoTracingBackend`,
//! the common data sources, the feature parameters of `tracing_features`, UMA
//! histograms, the process IDs, and the mojo system tracing service. Each of
//! these classes is in no crate of this tree, or is not ported yet, so the
//! class calls them through the trait, and the logic around the calls is
//! ported here.
//!
//! The C++ `LOG` in `OnPerfettoLogMessage` is left out, as the porting rules
//! say for logging.

use std::cell::{Cell, OnceCell, RefCell};
use std::marker::PhantomData;
use std::os::fd::OwnedFd;
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::mojo::public::mojom::base::file::File as MojoFile;
use chromium_mojom::services::tracing::public::mojom::perfetto_service::PerfettoService;
use chromium_mojom::services::tracing::public::mojom::system_tracing_service::SystemTracingService;
use chromium_mojom::services::tracing::public::mojom::tracing_service::TracingService;

use crate::chrome_trace_config::ChromeTraceConfig;
use crate::perfetto_model::{ChromeConfig, DataSourceConfig};
use crate::trace_startup_config;

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `base::RepeatingClosure`.
pub type RepeatingClosure = Rc<dyn Fn()>;

/// The factory that the C++ takes as `mojom::TracingService& (*)()`. The C++
/// returns a reference to a remote that the caller owns; here the service
/// object is returned as a shared handle.
pub type ConsumerConnectionFactory = fn() -> Rc<dyn TracingService>;

/// `perfetto::CreateSocketCallback`, for the platform file that
/// `SystemTracingService::OpenProducerSocket` returns.
pub type CreateSocketCallback = Rc<dyn Fn(OwnedFd)>;

/// `base::SequencedTaskRunner`, for the calls that this file makes on a task
/// runner. A runner is used on one thread, so it is not `Send`.
pub trait SequencedTaskRunner {
    /// `PostTask(FROM_HERE, task)`.
    fn post_task(&self, task: OnceClosure);

    /// `PostDelayedTask(FROM_HERE, task, delay)`.
    fn post_delayed_task(&self, task: OnceClosure, delay: TimeDelta);

    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;
}

/// `base::Thread`, for the thread that runs the Perfetto tracing services
/// (`PerfettoTrace`, restartable). The thread object is shared, as the C++
/// `trace_process_thread_` is returned by `GetTraceThread()`.
pub trait TraceThread {
    /// `StartWithOptions(base::Thread::Options(base::MessagePumpType::IO, 0))`.
    fn start_io(&self) -> bool;

    /// `task_runner()`: `None` before the thread is started.
    fn task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>>;
}

/// `PerfettoTracingBackend`, the custom tracing backend that connects the
/// process to the mojo tracing service. The calls that this file makes on it.
pub trait PerfettoTracingBackend {
    /// `SetConsumerConnectionFactory(factory, task_runner)`.
    fn set_consumer_connection_factory(
        &self,
        factory: ConsumerConnectionFactory,
        task_runner: Rc<dyn SequencedTaskRunner>,
    );

    /// `OnProducerConnected(perfetto_service)`.
    fn on_producer_connected(&self, perfetto_service: PendingRemote<dyn PerfettoService>);

    /// `DetachFromMuxerSequence()`.
    fn detach_from_muxer_sequence(&self);
}

/// The arguments of `base::tracing::PerfettoPlatform::Options`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformOptions {
    pub defer_delayed_tasks: bool,
    pub real_process_id: i32,
}

/// `perfetto::TracingInitArgs`, for the fields that `SetupClientLibrary` sets.
/// The C++ `platform` and `log_message_callback` are not here: the platform is
/// the `PerfettoPlatform` singleton that the environment owns, and the log
/// callback only forwards to `LOG`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TracingInitArgs {
    /// `backends |= perfetto::kCustomBackend`, with `custom_backend` set to the
    /// process's `PerfettoTracingBackend`.
    pub custom_backend: bool,
    /// `backends |= perfetto::kSystemBackend`.
    pub system_backend: bool,
    /// `tracing_policy = this`: the client asks the process whether a consumer
    /// session is allowed, through `should_allow_consumer_session`.
    pub tracing_policy: bool,
    /// `create_socket_async = ConnectProducerSocketAsync`.
    pub create_socket_async: bool,
    pub shmem_batch_commits_duration_ms: u32,
    pub shmem_size_hint_kb: u32,
    pub shmem_direct_patching_enabled: bool,
    pub use_monotonic_clock: bool,
    pub disallow_merging_with_system_tracks: bool,
    /// `process_uuid`: `std::optional<uint64_t>`.
    pub process_uuid: Option<u64>,
}

/// `base::trace_event::PerfettoPlatform`, `perfetto::Platform`, `perfetto::
/// Tracing`, `perfetto::TrackEvent`, the common data sources, the feature
/// parameters and the mojo system tracing service.
pub trait PerfettoEnvironment {
    /// `std::make_unique<base::Thread>("PerfettoTrace", base::Thread::Restartable{})`.
    fn new_trace_thread(&self) -> Rc<dyn TraceThread>;

    /// `std::make_unique<PerfettoTracingBackend>()`.
    fn new_tracing_backend(&self) -> Rc<dyn PerfettoTracingBackend>;

    /// `base::GetUniqueIdForProcess().GetUnsafeValue()`.
    fn real_process_id(&self) -> i32;

    /// `base::GetCurrentProcId()`.
    fn current_process_id(&self) -> i32;

    /// `perfetto::Platform::SetCurrentProcessId(pid)`.
    fn set_current_process_id(&self, pid: i32);

    /// `base::SequencedTaskRunner::GetCurrentDefault()`, as an `Option`: the C++
    /// CHECKs that it is set.
    fn current_sequence_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>>;

    /// `base::TimeTicks::Now()`.
    fn time_ticks_now(&self) -> TimeTicks;

    /// `base::UmaHistogramTimes(name, base::TimeTicks::Now() - start)`.
    fn uma_histogram_times_since(&self, name: &str, start: TimeTicks);

    /// `base::tracing::PerfettoPlatform::MaybeCreateInstance(task_runner, options)`.
    fn platform_maybe_create_instance(
        &self,
        task_runner: Option<Rc<dyn SequencedTaskRunner>>,
        options: PlatformOptions,
    );

    /// `base::tracing::PerfettoPlatform::Get().ResetTaskRunner(task_runner)`.
    fn platform_reset_task_runner(&self, task_runner: Rc<dyn SequencedTaskRunner>);

    /// `features::kPerfettoBrowserSharedMemorySizeBytes.Get()` when
    /// `browser` is true, else `features::kPerfettoSharedMemorySizeBytes.Get()`.
    fn perfetto_shared_memory_size_bytes(&self, browser: bool) -> i32;

    /// `perfetto::Tracing::Initialize(init_args)`, with the custom backend
    /// `custom_backend`.
    fn tracing_initialize(
        &self,
        args: &TracingInitArgs,
        custom_backend: &dyn PerfettoTracingBackend,
    );

    /// `RegisterCommonPerfettoDataSources(enable_consumer, defer_thread_pool_data_sources)`.
    fn register_common_perfetto_data_sources(
        &self,
        enable_consumer: bool,
        defer_thread_pool_data_sources: bool,
    );

    /// `base::TrackEvent::Flush()`.
    fn track_event_flush(&self);

    /// `base::trace_event::TraceConfig(startup_json).IsEquivalentTo(
    /// base::trace_event::TraceConfig(service_json))`. The strings are the
    /// `trace_config()` fields of the two Chrome configs.
    fn is_equivalent_trace_config(&self, startup_json: &str, service_json: &str) -> bool;

    /// `perfetto::DataSourceBase::CanAdoptStartupSession(startup, service)`,
    /// the default of the Perfetto client library. Its source is not in the tree.
    fn perfetto_can_adopt_startup_session(
        &self,
        startup_config: &DataSourceConfig,
        service_config: &DataSourceConfig,
    ) -> bool;

    /// `TracedProcessImpl::GetInstance()->system_tracing_service()`. `None`
    /// when the remote is not bound.
    fn system_tracing_service(&self) -> Option<Rc<dyn SystemTracingService>>;

    /// `file.IsValid()` and `file.TakePlatformFile()` of a mojo file: `None`
    /// if the file is not valid. The platform file is the descriptor that
    /// Perfetto's socket callback takes.
    fn take_platform_file(&self, file: MojoFile) -> Option<OwnedFd>;
}

/// The callback of `SystemTracingService::OpenProducerSocket`.
type MojoCallback = Box<dyn FnOnce(Option<MojoFile>)>;

/// `perfetto::TracingPolicy::ShouldAllowConsumerSessionArgs::backend_type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendType {
    SystemBackend,
    Other,
}

thread_local! {
    /// `g_instance`: the process-wide instance, here one per thread. It is weak,
    /// so that the owner of an instance that was made with a task runner ends
    /// it by dropping it, as the C++ destructor does.
    static G_INSTANCE: RefCell<Option<Weak<PerfettoTracedProcess>>> = const { RefCell::new(None) };

    /// The `static base::NoDestructor` of `MaybeCreateInstance()`: it is
    /// created once, and later calls return it.
    static G_MAYBE_CREATED: OnceCell<Rc<PerfettoTracedProcess>> = const { OnceCell::new() };

    /// `g_system_consumer_enabled_for_testing`.
    static G_SYSTEM_CONSUMER_ENABLED_FOR_TESTING: Cell<bool> = const { Cell::new(false) };
}

/// `PerfettoTracedProcess::DataSourceBase`'s data members: `name_` and
/// `data_source_id_`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSourceState {
    name: String,
    data_source_id: u64,
}

impl DataSourceState {
    /// `DataSourceBase(const std::string& name)`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `name` is empty (DCHECK).
    pub fn new(name: &str) -> Self {
        debug_assert!(!name.is_empty());
        Self {
            name: name.to_owned(),
            data_source_id: 0,
        }
    }
}

/// `PerfettoTracedProcess::DataSourceBase`. The C++ class has virtual methods
/// that subclasses override; here they are the methods of this trait, with the
/// C++ default bodies. The name and the ID are in [`DataSourceState`].
///
/// The DCHECKs that the C++ methods make on `perfetto_sequence_checker_` are
/// not ported: each data source is used on its own task runner.
pub trait DataSourceBase {
    /// The state that the C++ base class holds.
    fn state(&self) -> &DataSourceState;

    /// The state that the C++ base class holds, for writing.
    fn state_mut(&mut self) -> &mut DataSourceState;

    /// `name()`.
    fn name(&self) -> &str {
        &self.state().name
    }

    /// `data_source_id()`.
    fn data_source_id(&self) -> u64 {
        self.state().data_source_id
    }

    /// `StartTracing(data_source_id, data_source_config)`: stores the ID, then
    /// calls [`DataSourceBase::start_tracing_impl`].
    fn start_tracing(&mut self, data_source_id: u64, data_source_config: &DataSourceConfig) {
        self.state_mut().data_source_id = data_source_id;
        self.start_tracing_impl(data_source_config);
    }

    /// `StopTracing(stop_complete_callback)`: passes
    /// [`DataSourceBase::stop_tracing_impl`] a callback that runs the original
    /// one if there is one. The C++ wrapper is always non-null.
    fn stop_tracing(&mut self, stop_complete_callback: Option<OnceClosure>) {
        self.stop_tracing_impl(Some(Box::new(move || {
            if let Some(original_callback) = stop_complete_callback {
                original_callback();
            }
        })));
    }

    /// `StartTracingImpl(data_source_config)`: the default does nothing.
    fn start_tracing_impl(&mut self, _data_source_config: &DataSourceConfig) {}

    /// `StopTracingImpl(stop_complete_callback)`: the default runs the callback.
    fn stop_tracing_impl(&mut self, stop_complete_callback: Option<OnceClosure>) {
        if let Some(callback) = stop_complete_callback {
            callback();
        }
    }

    /// `Flush(flush_complete_callback)`: the default flushes the TrackEvent
    /// data and runs the callback.
    fn flush(&mut self, flush_complete_callback: Option<RepeatingClosure>) {
        PerfettoTracedProcess::track_event_flush();
        if let Some(callback) = flush_complete_callback {
            callback();
        }
    }

    /// `ClearIncrementalState()`: the default does nothing.
    fn clear_incremental_state(&mut self) {}

    /// `SetupStartupTracing(trace_config, privacy_filtering_enabled)`: the
    /// default does nothing.
    fn setup_startup_tracing(
        &mut self,
        _trace_config: &dyn ChromeTraceConfig,
        _privacy_filtering_enabled: bool,
    ) {
    }

    /// `AbortStartupTracing()`: the default does nothing.
    fn abort_startup_tracing(&mut self) {}

    /// `GetTaskRunner()`. The C++ default is the task runner of the
    /// `PerfettoPlatform`, which is the process's task runner.
    fn get_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
        PerfettoTracedProcess::get_task_runner()
    }
}

/// A data source that the process and its proxies share.
pub type DataSourceRef = Rc<RefCell<dyn DataSourceBase>>;

/// A shared place that holds the data source of a proxy, which the holder may
/// change (`raw_ptr<DataSourceBase>*` in the C++).
pub type DataSourceSlotRef = Rc<RefCell<Option<DataSourceRef>>>;

/// The data source that a [`DataSourceProxy`] forwards to: a fixed one, or
/// one that the holder may change.
#[derive(Clone)]
enum DataSourceSlot {
    Fixed(DataSourceRef),
    Changing(DataSourceSlotRef),
}

/// `PerfettoTracedProcess::DataSourceProxy<T>`: adapts a [`DataSourceBase`]
/// into a Perfetto data source. The `T` is the tag of the Perfetto data source
/// class, which the C++ template parameter is.
pub struct DataSourceProxy<T> {
    data_source: DataSourceSlot,
    data_source_config: DataSourceConfig,
    _tag: PhantomData<T>,
}

impl<T> DataSourceProxy<T> {
    /// `kSupportsMultipleInstances`.
    pub const SUPPORTS_MULTIPLE_INSTANCES: bool = false;

    /// `DataSourceProxy(PerfettoTracedProcess::DataSourceBase*)`: a proxy for
    /// a singleton data source.
    pub fn new(data_source: DataSourceRef) -> Self {
        Self {
            data_source: DataSourceSlot::Fixed(data_source),
            data_source_config: DataSourceConfig::default(),
            _tag: PhantomData,
        }
    }

    /// `DataSourceProxy(raw_ptr<DataSourceBase>*)`: a proxy for a data source
    /// that may change, typically between test iterations.
    pub fn new_changing(data_source_ptr: DataSourceSlotRef) -> Self {
        Self {
            data_source: DataSourceSlot::Changing(data_source_ptr),
            data_source_config: DataSourceConfig::default(),
            _tag: PhantomData,
        }
    }

    /// `*data_source_ptr_`.
    ///
    /// # Panics
    ///
    /// Panics if the holder of a changing data source has cleared it.
    fn current(&self) -> DataSourceRef {
        match &self.data_source {
            DataSourceSlot::Fixed(data_source) => Rc::clone(data_source),
            DataSourceSlot::Changing(data_source_ptr) => match data_source_ptr.borrow().as_ref() {
                Some(data_source) => Rc::clone(data_source),
                None => panic!("the data source of the proxy is null"),
            },
        }
    }

    /// `OnSetup(args)`: keeps the data source config.
    pub fn on_setup(&mut self, config: &DataSourceConfig) {
        self.data_source_config = config.clone();
    }

    /// `OnStart(args)`: posts `StartTracingImpl` with the saved config to the
    /// data source's task runner.
    ///
    /// # Panics
    ///
    /// Panics if the task runner is null.
    pub fn on_start(&mut self) {
        let data_source = self.current();
        let Some(task_runner) = data_source.borrow().get_task_runner() else {
            panic!("the data source has no task runner");
        };
        let config = self.data_source_config.clone();
        task_runner.post_task(Box::new(move || {
            data_source.borrow_mut().start_tracing_impl(&config);
        }));
    }

    /// `OnStop(args)`: `handle_stop_asynchronously` is `args.HandleStopAsynchronously()`,
    /// which returns the callback that finishes the stop. It is passed to
    /// `StopTracingImpl`, which runs on the data source's task runner.
    ///
    /// # Panics
    ///
    /// Panics if the task runner is null.
    pub fn on_stop(&mut self, handle_stop_asynchronously: impl FnOnce() -> OnceClosure) {
        let finish_async_stop = handle_stop_asynchronously();
        let stop_callback: OnceClosure = Box::new(finish_async_stop);
        let data_source = self.current();
        let Some(task_runner) = data_source.borrow().get_task_runner() else {
            panic!("the data source has no task runner");
        };
        task_runner.post_task(Box::new(move || {
            data_source
                .borrow_mut()
                .stop_tracing_impl(Some(stop_callback));
        }));
    }

    /// `WillClearIncrementalState(args)`.
    pub fn will_clear_incremental_state(&mut self) {
        self.current().borrow_mut().clear_incremental_state();
    }

    /// `CanAdoptStartupSession(startup_config, service_config)`. If both configs
    /// have a Chrome config, their trace configs must be equivalent, and the
    /// Chrome configs are then cleared before the Perfetto default is asked.
    ///
    /// The C++ method uses no process state, so it needs no instance here: the
    /// environment that makes the two calls is passed in.
    pub fn can_adopt_startup_session(
        env: &dyn PerfettoEnvironment,
        startup_config: &DataSourceConfig,
        service_config: &DataSourceConfig,
    ) -> bool {
        let mut startup_config_stripped = startup_config.clone();
        let mut service_config_stripped = service_config.clone();
        if let (Some(startup_chrome), Some(service_chrome)) =
            (&startup_config.chrome_config, &service_config.chrome_config)
        {
            let startup_json = startup_chrome.trace_config.as_deref().unwrap_or("");
            let service_json = service_chrome.trace_config.as_deref().unwrap_or("");
            if !env.is_equivalent_trace_config(startup_json, service_json) {
                return false;
            }
            startup_config_stripped.chrome_config = Some(ChromeConfig::default());
            service_config_stripped.chrome_config = Some(ChromeConfig::default());
        }
        env.perfetto_can_adopt_startup_session(&startup_config_stripped, &service_config_stripped)
    }
}

/// `PerfettoTracedProcess`: the process-level state of Perfetto tracing.
pub struct PerfettoTracedProcess {
    env: Rc<dyn PerfettoEnvironment>,
    task_runner: RefCell<Option<Rc<dyn SequencedTaskRunner>>>,
    tracing_backend: Rc<dyn PerfettoTracingBackend>,
    trace_process_thread: Option<Rc<dyn TraceThread>>,
    will_trace_thread_restart: Cell<bool>,
    allow_system_consumer: RefCell<AllowSystemConsumer>,
    /// `system_tracing_producer_socket_cb_`: runs once the thread restarts.
    system_tracing_producer_socket_cb: RefCell<Option<OnceClosure>>,
}

/// `allow_system_consumer_callback_` and its runner, guarded by
/// `allow_system_consumer_lock_` in the C++.
#[derive(Default)]
struct AllowSystemConsumer {
    callback: Option<Rc<dyn Fn() -> bool>>,
    callback_runner: Option<Rc<dyn SequencedTaskRunner>>,
}

/// `ConnectProducerSocketViaMojo(cb, retry_delay)`.
fn connect_producer_socket_via_mojo(
    env: Rc<dyn PerfettoEnvironment>,
    cb: CreateSocketCallback,
    retry_delay: TimeDelta,
) {
    let max_retry = TimeDelta::from_millis(30 * 1000);
    let doubled = retry_delay.mul(2);
    let next_retry_delay = if doubled < max_retry {
        doubled
    } else {
        max_retry
    };
    let delayed_reconnect_cb: RepeatingClosure = {
        let env = Rc::clone(&env);
        let cb = Rc::clone(&cb);
        Rc::new(move || {
            connect_producer_socket_via_mojo(Rc::clone(&env), Rc::clone(&cb), next_retry_delay)
        })
    };

    let Some(remote) = env.system_tracing_service() else {
        post_delayed_on_process_task_runner(next_retry_delay, move || delayed_reconnect_cb());
        return;
    };

    let callback: MojoCallback = Box::new(move |file: Option<MojoFile>| {
        // `!file.IsValid()` and `file.TakePlatformFile()` are one call on the
        // environment, which returns `None` for an invalid file.
        match file.and_then(|file| env.take_platform_file(file)) {
            None => {
                post_delayed_on_process_task_runner(retry_delay, move || delayed_reconnect_cb());
            }
            Some(fd) => cb(fd),
        }
    });
    remote.open_producer_socket(callback);
}

/// `PerfettoTracedProcess::GetTaskRunner()->PostDelayedTask(...)`.
///
/// # Panics
///
/// Panics if there is no instance or no task runner.
fn post_delayed_on_process_task_runner(delay: TimeDelta, task: impl FnOnce() + 'static) {
    let Some(task_runner) = PerfettoTracedProcess::get_task_runner() else {
        panic!("the Perfetto task runner is null");
    };
    task_runner.post_delayed_task(Box::new(task), delay);
}

impl PerfettoTracedProcess {
    /// `PerfettoTracedProcess(bool will_trace_thread_restart)`: starts the
    /// trace thread and makes the instance of this thread.
    fn with_trace_thread(
        env: Rc<dyn PerfettoEnvironment>,
        will_trace_thread_restart: bool,
    ) -> Rc<Self> {
        let tracing_backend = env.new_tracing_backend();
        let trace_process_thread = env.new_trace_thread();
        let mut task_runner = None;
        if trace_process_thread.start_io() {
            task_runner = trace_process_thread.task_runner();
        }

        let real_pid = env.real_process_id();
        if real_pid != env.current_process_id() {
            env.set_current_process_id(real_pid);
        }
        env.platform_maybe_create_instance(
            task_runner.clone(),
            PlatformOptions {
                defer_delayed_tasks: will_trace_thread_restart,
                real_process_id: real_pid,
            },
        );

        let process = Rc::new(Self {
            env,
            task_runner: RefCell::new(task_runner),
            tracing_backend,
            trace_process_thread: Some(trace_process_thread),
            will_trace_thread_restart: Cell::new(will_trace_thread_restart),
            allow_system_consumer: RefCell::new(AllowSystemConsumer::default()),
            system_tracing_producer_socket_cb: RefCell::new(None),
        });
        Self::register(&process, true);
        process
    }

    /// `PerfettoTracedProcess(scoped_refptr<base::SequencedTaskRunner>)`: an
    /// instance on the task runner that the caller gives, with no trace thread.
    ///
    /// # Panics
    ///
    /// Panics if `task_runner` is `None`, as the C++ CHECKs it.
    pub fn with_task_runner(
        env: Rc<dyn PerfettoEnvironment>,
        task_runner: Option<Rc<dyn SequencedTaskRunner>>,
    ) -> Rc<Self> {
        assert!(task_runner.is_some(), "the task runner must be set");
        let tracing_backend = env.new_tracing_backend();
        let real_pid = env.real_process_id();
        if real_pid != env.current_process_id() {
            env.set_current_process_id(real_pid);
        }
        env.platform_maybe_create_instance(
            task_runner.clone(),
            PlatformOptions {
                defer_delayed_tasks: false,
                real_process_id: real_pid,
            },
        );

        let process = Rc::new(Self {
            env,
            task_runner: RefCell::new(task_runner),
            tracing_backend,
            trace_process_thread: None,
            will_trace_thread_restart: Cell::new(false),
            allow_system_consumer: RefCell::new(AllowSystemConsumer::default()),
            system_tracing_producer_socket_cb: RefCell::new(None),
        });
        Self::register(&process, false);
        process
    }

    /// The `g_instance` part of the constructors: CHECK that there is no
    /// instance, CHECK the task runner when the constructor needs it, and
    /// store this one.
    fn register(process: &Rc<Self>, check_task_runner: bool) {
        G_INSTANCE.with(|instance| {
            assert!(
                instance.borrow().is_none(),
                "a PerfettoTracedProcess already exists"
            );
        });
        if check_task_runner {
            assert!(
                process.task_runner.borrow().is_some(),
                "the Perfetto task runner must be set"
            );
        }
        G_INSTANCE.with(|instance| *instance.borrow_mut() = Some(Rc::downgrade(process)));
    }

    /// `MaybeCreateInstance(will_trace_thread_restart)`: creates the process-wide
    /// instance on the first call, and returns it on later calls. The C++ returns
    /// a reference; this returns a shared handle.
    pub fn maybe_create_instance(
        env: Rc<dyn PerfettoEnvironment>,
        will_trace_thread_restart: bool,
    ) -> Rc<Self> {
        G_MAYBE_CREATED.with(|created| {
            Rc::clone(
                created.get_or_init(|| Self::with_trace_thread(env, will_trace_thread_restart)),
            )
        })
    }

    /// `Get()`: the instance of this thread.
    ///
    /// # Panics
    ///
    /// Panics if there is no instance, as the C++ CHECKs it.
    pub fn get() -> Rc<Self> {
        G_INSTANCE.with(
            |instance| match instance.borrow().as_ref().and_then(Weak::upgrade) {
                Some(process) => process,
                None => panic!("PerfettoTracedProcess has no instance"),
            },
        )
    }

    /// `HasInstance()`.
    pub fn has_instance() -> bool {
        G_INSTANCE.with(|instance| {
            instance
                .borrow()
                .as_ref()
                .is_some_and(|process| process.strong_count() > 0)
        })
    }

    /// `GetTraceThread()`: the trace thread, or `None` if the task runner is
    /// not from a trace thread of this instance.
    pub fn get_trace_thread() -> Option<Rc<dyn TraceThread>> {
        Self::get().trace_process_thread.clone()
    }

    /// `GetTaskRunner()`: the task runner of the instance, `None` if it is null.
    pub fn get_task_runner() -> Option<Rc<dyn SequencedTaskRunner>> {
        Self::get().task_runner.borrow().clone()
    }

    /// The environment, for the functions of this module.
    fn env(&self) -> Rc<dyn PerfettoEnvironment> {
        Rc::clone(&self.env)
    }

    /// `RestartThreadInSandbox()`: starts the trace thread again and replaces
    /// the task runner for tracing.
    ///
    /// # Panics
    ///
    /// Panics if the thread does not start, as the C++ CHECKs it, or if there is
    /// no trace thread.
    pub fn restart_thread_in_sandbox(&self) {
        let Some(thread) = self.trace_process_thread.as_ref() else {
            panic!("there is no trace thread to restart");
        };
        assert!(thread.start_io(), "the trace thread did not restart");
        let Some(task_runner) = thread.task_runner() else {
            panic!("the restarted trace thread has no task runner");
        };
        *self.task_runner.borrow_mut() = Some(Rc::clone(&task_runner));
        self.env.platform_reset_task_runner(Rc::clone(&task_runner));
        self.tracing_backend.detach_from_muxer_sequence();
        self.will_trace_thread_restart.set(false);

        let pending = self.system_tracing_producer_socket_cb.borrow_mut().take();
        if let Some(callback) = pending {
            task_runner.post_task(callback);
        }
    }

    /// `SetConsumerConnectionFactory(factory, task_runner)`.
    pub fn set_consumer_connection_factory(
        &self,
        factory: ConsumerConnectionFactory,
        task_runner: Rc<dyn SequencedTaskRunner>,
    ) {
        self.tracing_backend
            .set_consumer_connection_factory(factory, task_runner);
    }

    /// `ConnectProducer(perfetto_service)`: hands the mojo remote to the backend.
    pub fn connect_producer(&self, perfetto_service: PendingRemote<dyn PerfettoService>) {
        self.tracing_backend.on_producer_connected(perfetto_service);
    }

    /// `DeferOrConnectProducerSocket(cb)`: connects now, or after the thread is
    /// restarted if the thread will restart.
    ///
    /// # Panics
    ///
    /// Panics if a deferred connection is already waiting, as the C++ CHECKs it.
    pub fn defer_or_connect_producer_socket(&self, cb: CreateSocketCallback) {
        assert!(
            self.system_tracing_producer_socket_cb.borrow().is_none(),
            "a producer socket is already deferred"
        );
        let env = self.env();
        if self.will_trace_thread_restart.get() {
            *self.system_tracing_producer_socket_cb.borrow_mut() = Some(Box::new(move || {
                connect_producer_socket_via_mojo(env, cb, TimeDelta::from_millis(100));
            }));
        } else {
            connect_producer_socket_via_mojo(env, cb, TimeDelta::from_millis(100));
        }
    }

    /// `SetupClientLibrary(enable_consumer, enable_system_backend, defer_thread_pool_data_sources)`:
    /// initializes the Perfetto client library for this process.
    ///
    /// # Panics
    ///
    /// Panics if the trace startup config is not initialized, as its
    /// `GetInstance()` CHECKs it.
    pub fn setup_client_library(
        &self,
        enable_consumer: bool,
        enable_system_backend: bool,
        defer_thread_pool_data_sources: bool,
    ) {
        let startup_config = trace_startup_config::get_instance();
        let mut args = TracingInitArgs {
            custom_backend: true,
            system_backend: false,
            tracing_policy: false,
            create_socket_async: false,
            shmem_batch_commits_duration_ms: 1000,
            shmem_size_hint_kb: (self.env.perfetto_shared_memory_size_bytes(enable_consumer) / 1024)
                as u32,
            shmem_direct_patching_enabled: true,
            use_monotonic_clock: true,
            disallow_merging_with_system_tracks: true,
            process_uuid: startup_config.get_process_track_uuid(),
        };
        if enable_system_backend {
            args.system_backend = true;
            args.tracing_policy = true;
            if !startup_config.get_process_type().is_empty() {
                args.create_socket_async = true;
            }
        }

        let initialize_start = self.env.time_ticks_now();
        self.env
            .tracing_initialize(&args, self.tracing_backend.as_ref());
        self.env
            .uma_histogram_times_since("Tracing.Init.Perfetto.Initialize", initialize_start);
        self.env
            .register_common_perfetto_data_sources(enable_consumer, defer_thread_pool_data_sources);
    }

    /// `SetAllowSystemTracingConsumerCallback(callback)`. The callback runs on
    /// the sequence that sets it.
    ///
    /// # Panics
    ///
    /// Panics if there is no current sequenced task runner, as the C++
    /// `SequencedTaskRunner::GetCurrentDefault()` CHECKs. Panics in debug builds
    /// if a callback is set and a new one is not null (DCHECK).
    pub fn set_allow_system_tracing_consumer_callback(
        &self,
        callback: Option<Rc<dyn Fn() -> bool>>,
    ) {
        let Some(runner) = self.env.current_sequence_task_runner() else {
            panic!("there is no current sequenced task runner");
        };
        let mut state = self.allow_system_consumer.borrow_mut();
        debug_assert!(state.callback.is_none() || callback.is_none());
        state.callback = callback;
        state.callback_runner = Some(runner);
    }

    /// `SetAllowSystemTracingConsumerForTesting(enabled)`.
    pub fn set_allow_system_tracing_consumer_for_testing(enabled: bool) {
        G_SYSTEM_CONSUMER_ENABLED_FOR_TESTING.with(|flag| flag.set(enabled));
    }

    /// `ShouldAllowConsumerSession(args)`: the `TracingPolicy` callback.
    ///
    /// # Panics
    ///
    /// Panics if the process is a child process, as the C++ CHECKs it.
    pub fn should_allow_consumer_session(
        self: &Rc<Self>,
        backend_type: BackendType,
        result_callback: Rc<dyn Fn(bool)>,
    ) {
        assert!(
            trace_startup_config::get_instance()
                .get_process_type()
                .is_empty(),
            "a child process cannot allow consumer sessions"
        );
        if backend_type != BackendType::SystemBackend {
            result_callback(true);
            return;
        }
        self.should_allow_system_consumer_session(result_callback);
    }

    /// `ShouldAllowSystemConsumerSession(result_callback)`. The callback runs on
    /// the sequence that set it. The C++ holds the lock while the callback runs;
    /// here the state is copied out first, so a callback may call back in.
    fn should_allow_system_consumer_session(self: &Rc<Self>, result_callback: Rc<dyn Fn(bool)>) {
        if G_SYSTEM_CONSUMER_ENABLED_FOR_TESTING.with(Cell::get) {
            result_callback(true);
            return;
        }
        let (callback, runner) = {
            let state = self.allow_system_consumer.borrow();
            (state.callback.clone(), state.callback_runner.clone())
        };
        let Some(callback) = callback else {
            result_callback(false);
            return;
        };
        let Some(runner) = runner else {
            panic!("the system consumer callback has no runner");
        };
        if !runner.runs_tasks_in_current_sequence() {
            let this = Rc::clone(self);
            runner.post_task(Box::new(move || {
                this.should_allow_system_consumer_session(result_callback);
            }));
            return;
        }
        let result = callback();
        result_callback(result);
    }

    /// `base::TrackEvent::Flush()`, through the instance's environment.
    fn track_event_flush() {
        Self::get().env.track_event_flush();
    }
}

impl Drop for PerfettoTracedProcess {
    /// `~PerfettoTracedProcess()`: clears `g_instance` if it is this instance.
    ///
    /// The C++ CHECKs that it is this instance. Here an instance that was never
    /// registered is dropped when its constructor CHECKs (during unwinding), and
    /// then there is nothing to clear, so no check is made. The thread-local may
    /// already be gone when the thread ends; then there is nothing to clear
    /// either.
    fn drop(&mut self) {
        let this: *const Self = self;
        let _ = G_INSTANCE.try_with(|instance| {
            let mut instance = instance.borrow_mut();
            let is_this = instance
                .as_ref()
                .is_some_and(|weak| std::ptr::eq(Weak::as_ptr(weak), this));
            if is_this {
                *instance = None;
            }
        });
    }
}

/// The record that `OnPerfettoLogMessage` gives to `::logging::LogMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerfettoLogRecord {
    pub severity: i32,
    pub filename: String,
    pub line: i32,
    pub message: String,
}

/// `OnPerfettoLogMessage(args)`: the severity of a Perfetto log message is its
/// level minus one. The `LOG` that the C++ then streams the message to is left
/// out.
pub fn on_perfetto_log_message(
    level: i32,
    filename: &str,
    line: i32,
    message: &str,
) -> PerfettoLogRecord {
    PerfettoLogRecord {
        severity: level.wrapping_sub(1),
        filename: filename.to_owned(),
        line,
        message: message.to_owned(),
    }
}

/// `ConnectProducerSocketAsync(cb)`: connects through the process instance,
/// which defers the connection while the thread restarts.
pub fn connect_producer_socket_async(cb: CreateSocketCallback) {
    PerfettoTracedProcess::get().defer_or_connect_producer_socket(cb);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome_trace_config::{ChromeTraceConfig, TracingServices};
    use crate::perfetto_model::{ChromiumHistogramSamplesConfig, TraceConfig, TrackEventConfig};
    use chromium_base::command_line::CommandLine;
    use chromium_base::task::TaskQueue;
    use chromium_base::value::Dict;
    use chromium_mojom::bindings::{pipe, Handle};

    /// Services for tests that do not start tracing: no config is parsed.
    struct NoServices;

    impl TracingServices for NoServices {
        fn new_trace_config(&self, _: &str, _: &str) -> Box<dyn ChromeTraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn new_trace_config_from_dict(&self, _: &Dict) -> Box<dyn ChromeTraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn serialize_track_event_config(&self, _: &TrackEventConfig) -> Vec<u8> {
            unreachable!("tracing is not enabled in this test")
        }
        fn parse_track_event_config(&self, _: &[u8]) -> Option<TrackEventConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn serialize_histogram_samples_config(
            &self,
            _: &ChromiumHistogramSamplesConfig,
        ) -> Vec<u8> {
            unreachable!("tracing is not enabled in this test")
        }
        fn parse_histogram_samples_config(
            &self,
            _: &[u8],
        ) -> Option<ChromiumHistogramSamplesConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn parse_trace_config(&self, _: &[u8]) -> Option<TraceConfig> {
            unreachable!("tracing is not enabled in this test")
        }
        fn snappy_uncompress(&self, _: &[u8]) -> Option<Vec<u8>> {
            unreachable!("tracing is not enabled in this test")
        }
        fn read_trace_config_handle(&self, _: &str) -> Option<Vec<u8>> {
            unreachable!("tracing is not enabled in this test")
        }
    }

    /// A task runner that keeps the posted tasks until the test runs them.
    #[derive(Default)]
    struct FakeRunner {
        posted: RefCell<Vec<OnceClosure>>,
        delayed: RefCell<Vec<(i64, OnceClosure)>>,
        in_sequence: Cell<bool>,
    }

    impl SequencedTaskRunner for FakeRunner {
        fn post_task(&self, task: OnceClosure) {
            self.posted.borrow_mut().push(task);
        }
        fn post_delayed_task(&self, task: OnceClosure, delay: TimeDelta) {
            self.delayed.borrow_mut().push((delay.in_millis(), task));
        }
        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.in_sequence.get()
        }
    }

    impl FakeRunner {
        fn new(in_sequence: bool) -> Rc<Self> {
            Rc::new(Self {
                in_sequence: Cell::new(in_sequence),
                ..Default::default()
            })
        }

        /// Runs the tasks that are posted now, and returns how many.
        fn run_posted(&self) -> usize {
            let tasks: Vec<OnceClosure> = self.posted.borrow_mut().drain(..).collect();
            let count = tasks.len();
            for task in tasks {
                task();
            }
            count
        }

        /// The delays of the delayed tasks, in milliseconds.
        fn delays(&self) -> Vec<i64> {
            self.delayed
                .borrow()
                .iter()
                .map(|(delay, _)| *delay)
                .collect()
        }

        /// Runs the first delayed task, and returns its delay in milliseconds.
        fn run_first_delayed(&self) -> Option<i64> {
            let (delay, task) = {
                let mut delayed = self.delayed.borrow_mut();
                if delayed.is_empty() {
                    return None;
                }
                delayed.remove(0)
            };
            task();
            Some(delay)
        }
    }

    fn as_runner(runner: &Rc<FakeRunner>) -> Rc<dyn SequencedTaskRunner> {
        Rc::clone(runner) as Rc<dyn SequencedTaskRunner>
    }

    /// A trace thread that starts once for each runner it has, the second start
    /// being the restart.
    struct FakeThread {
        runners: Vec<Rc<FakeRunner>>,
        starts: Cell<usize>,
    }

    impl TraceThread for FakeThread {
        fn start_io(&self) -> bool {
            let started = self.starts.get();
            if started >= self.runners.len() {
                return false;
            }
            self.starts.set(started + 1);
            true
        }
        fn task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
            let started = self.starts.get();
            let runner = self.runners.get(started.checked_sub(1)?)?;
            Some(as_runner(runner))
        }
    }

    #[derive(Default)]
    struct FakeBackend {
        factory_set: Cell<usize>,
        producers_connected: Cell<usize>,
        detached: Cell<usize>,
    }

    impl PerfettoTracingBackend for FakeBackend {
        fn set_consumer_connection_factory(
            &self,
            _factory: ConsumerConnectionFactory,
            _task_runner: Rc<dyn SequencedTaskRunner>,
        ) {
            self.factory_set.set(self.factory_set.get() + 1);
        }
        fn on_producer_connected(&self, _perfetto_service: PendingRemote<dyn PerfettoService>) {
            self.producers_connected
                .set(self.producers_connected.get() + 1);
        }
        fn detach_from_muxer_sequence(&self) {
            self.detached.set(self.detached.get() + 1);
        }
    }

    /// The mojo remote of the system tracing service. It keeps the callback of
    /// `OpenProducerSocket` until the test answers it.
    #[derive(Default)]
    struct FakeSocketService {
        pending: RefCell<Option<MojoCallback>>,
        requests: Cell<usize>,
    }

    impl SystemTracingService for FakeSocketService {
        fn open_producer_socket(&self, callback: Box<dyn FnOnce(Option<MojoFile>)>) {
            self.requests.set(self.requests.get() + 1);
            *self.pending.borrow_mut() = Some(callback);
        }
    }

    impl FakeSocketService {
        /// Answers the pending request with `file`.
        fn answer(&self, file: Option<MojoFile>) {
            let callback = self.pending.borrow_mut().take();
            match callback {
                Some(callback) => callback(file),
                None => panic!("no request is pending"),
            }
        }
    }

    /// `PerfettoEnvironment` for the tests. Every call is recorded.
    struct FakeEnv {
        thread_runners: Vec<Rc<FakeRunner>>,
        backend: Rc<FakeBackend>,
        current_runner: RefCell<Option<Rc<FakeRunner>>>,
        real_pid: i32,
        current_pid: i32,
        set_pids: RefCell<Vec<i32>>,
        platform_creates: RefCell<Vec<(bool, PlatformOptions)>>,
        platform_resets: Cell<usize>,
        init_args: RefCell<Vec<TracingInitArgs>>,
        registered: RefCell<Vec<(bool, bool)>>,
        uma_names: RefCell<Vec<String>>,
        flushes: Cell<usize>,
        equivalent: Cell<bool>,
        adopt_default: Cell<bool>,
        adopt_args: RefCell<Vec<(DataSourceConfig, DataSourceConfig)>>,
        socket_service: RefCell<Option<Rc<FakeSocketService>>>,
        browser_shmem_bytes: i32,
        shmem_bytes: i32,
    }

    impl FakeEnv {
        fn new(thread_runners: Vec<Rc<FakeRunner>>) -> Rc<Self> {
            Self::with_pids(thread_runners, 42, 42)
        }

        fn with_pids(
            thread_runners: Vec<Rc<FakeRunner>>,
            real_pid: i32,
            current_pid: i32,
        ) -> Rc<Self> {
            Rc::new(Self {
                thread_runners,
                backend: Rc::new(FakeBackend::default()),
                current_runner: RefCell::new(None),
                real_pid,
                current_pid,
                set_pids: RefCell::new(Vec::new()),
                platform_creates: RefCell::new(Vec::new()),
                platform_resets: Cell::new(0),
                init_args: RefCell::new(Vec::new()),
                registered: RefCell::new(Vec::new()),
                uma_names: RefCell::new(Vec::new()),
                flushes: Cell::new(0),
                equivalent: Cell::new(true),
                adopt_default: Cell::new(true),
                adopt_args: RefCell::new(Vec::new()),
                socket_service: RefCell::new(None),
                browser_shmem_bytes: 32 * 1024 * 1024,
                shmem_bytes: 4 * 1024 * 1024,
            })
        }
    }

    impl PerfettoEnvironment for FakeEnv {
        fn new_trace_thread(&self) -> Rc<dyn TraceThread> {
            Rc::new(FakeThread {
                runners: self.thread_runners.clone(),
                starts: Cell::new(0),
            })
        }
        fn new_tracing_backend(&self) -> Rc<dyn PerfettoTracingBackend> {
            Rc::clone(&self.backend) as Rc<dyn PerfettoTracingBackend>
        }
        fn real_process_id(&self) -> i32 {
            self.real_pid
        }
        fn current_process_id(&self) -> i32 {
            self.current_pid
        }
        fn set_current_process_id(&self, pid: i32) {
            self.set_pids.borrow_mut().push(pid);
        }
        fn current_sequence_task_runner(&self) -> Option<Rc<dyn SequencedTaskRunner>> {
            self.current_runner.borrow().as_ref().map(as_runner)
        }
        fn time_ticks_now(&self) -> TimeTicks {
            TimeTicks::default()
        }
        fn uma_histogram_times_since(&self, name: &str, _start: TimeTicks) {
            self.uma_names.borrow_mut().push(name.to_owned());
        }
        fn platform_maybe_create_instance(
            &self,
            task_runner: Option<Rc<dyn SequencedTaskRunner>>,
            options: PlatformOptions,
        ) {
            self.platform_creates
                .borrow_mut()
                .push((task_runner.is_some(), options));
        }
        fn platform_reset_task_runner(&self, _task_runner: Rc<dyn SequencedTaskRunner>) {
            self.platform_resets.set(self.platform_resets.get() + 1);
        }
        fn perfetto_shared_memory_size_bytes(&self, browser: bool) -> i32 {
            if browser {
                self.browser_shmem_bytes
            } else {
                self.shmem_bytes
            }
        }
        fn tracing_initialize(
            &self,
            args: &TracingInitArgs,
            _custom_backend: &dyn PerfettoTracingBackend,
        ) {
            self.init_args.borrow_mut().push(args.clone());
        }
        fn register_common_perfetto_data_sources(
            &self,
            enable_consumer: bool,
            defer_thread_pool_data_sources: bool,
        ) {
            self.registered
                .borrow_mut()
                .push((enable_consumer, defer_thread_pool_data_sources));
        }
        fn track_event_flush(&self) {
            self.flushes.set(self.flushes.get() + 1);
        }
        fn is_equivalent_trace_config(&self, startup_json: &str, service_json: &str) -> bool {
            // The fake compares the strings, and the equivalence of the test
            // configs is set by `equivalent`.
            let _ = (startup_json, service_json);
            self.equivalent.get()
        }
        fn perfetto_can_adopt_startup_session(
            &self,
            startup_config: &DataSourceConfig,
            service_config: &DataSourceConfig,
        ) -> bool {
            self.adopt_args
                .borrow_mut()
                .push((startup_config.clone(), service_config.clone()));
            self.adopt_default.get()
        }
        fn system_tracing_service(&self) -> Option<Rc<dyn SystemTracingService>> {
            self.socket_service
                .borrow()
                .as_ref()
                .map(|service| Rc::clone(service) as Rc<dyn SystemTracingService>)
        }
        fn take_platform_file(&self, file: MojoFile) -> Option<OwnedFd> {
            if file.fd == Handle(0) {
                return None;
            }
            std::fs::File::open("/dev/null").ok().map(OwnedFd::from)
        }
    }

    fn env_of(fake: &Rc<FakeEnv>) -> Rc<dyn PerfettoEnvironment> {
        Rc::clone(fake) as Rc<dyn PerfettoEnvironment>
    }

    fn valid_file() -> MojoFile {
        MojoFile {
            fd: Handle(1),
            r#async: false,
        }
    }

    fn invalid_file() -> MojoFile {
        MojoFile {
            fd: Handle(0),
            r#async: false,
        }
    }

    /// Makes the trace startup config of this thread from `args`.
    fn init_startup_config(args: &[&str]) {
        let command_line = CommandLine::from_argv(args.iter().copied());
        trace_startup_config::initialize_from_command_line(&command_line, &NoServices);
    }

    /// A data source that records what the C++ subclass would record.
    #[derive(Default)]
    struct TestSource {
        state: Option<DataSourceState>,
        started: Vec<String>,
        stop_callbacks: Vec<bool>,
        cleared: usize,
    }

    impl DataSourceBase for TestSource {
        fn state(&self) -> &DataSourceState {
            match &self.state {
                Some(state) => state,
                None => panic!("the state is set by the test"),
            }
        }
        fn state_mut(&mut self) -> &mut DataSourceState {
            match &mut self.state {
                Some(state) => state,
                None => panic!("the state is set by the test"),
            }
        }
        fn start_tracing_impl(&mut self, data_source_config: &DataSourceConfig) {
            self.started.push(data_source_config.name.clone());
        }
        fn stop_tracing_impl(&mut self, stop_complete_callback: Option<OnceClosure>) {
            self.stop_callbacks.push(stop_complete_callback.is_some());
            if let Some(callback) = stop_complete_callback {
                callback();
            }
        }
        fn clear_incremental_state(&mut self) {
            self.cleared += 1;
        }
    }

    fn test_source(name: &str) -> TestSource {
        TestSource {
            state: Some(DataSourceState::new(name)),
            ..Default::default()
        }
    }

    #[test]
    #[should_panic]
    fn data_source_name_must_not_be_empty() {
        let _ = DataSourceState::new("");
    }

    #[test]
    fn start_tracing_stores_the_id_and_starts_the_impl() {
        let mut source = test_source("track_event");
        let config = DataSourceConfig {
            name: "track_event".to_owned(),
            ..Default::default()
        };
        assert_eq!(source.name(), "track_event");
        source.start_tracing(7, &config);
        assert_eq!(source.data_source_id(), 7);
        assert_eq!(source.started, vec!["track_event".to_owned()]);
    }

    #[test]
    fn stop_tracing_always_passes_a_callback_to_the_impl() {
        let mut source = test_source("track_event");
        source.stop_tracing(None);
        assert_eq!(source.stop_callbacks, vec![true]);
    }

    #[test]
    fn stop_tracing_runs_the_original_callback() {
        let mut source = test_source("track_event");
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = Rc::clone(&ran);
        source.stop_tracing(Some(Box::new(move || ran_in_callback.set(true))));
        assert!(ran.get());
        assert_eq!(source.stop_callbacks, vec![true]);
    }

    #[test]
    fn default_stop_impl_runs_the_callback() {
        struct DefaultSource(DataSourceState);
        impl DataSourceBase for DefaultSource {
            fn state(&self) -> &DataSourceState {
                &self.0
            }
            fn state_mut(&mut self) -> &mut DataSourceState {
                &mut self.0
            }
        }
        let mut source = DefaultSource(DataSourceState::new("default"));
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = Rc::clone(&ran);
        source.stop_tracing(Some(Box::new(move || ran_in_callback.set(true))));
        assert!(ran.get());
    }

    #[test]
    fn default_flush_flushes_track_events_and_runs_the_callback() {
        let fake = FakeEnv::new(Vec::new());
        let _process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        struct DefaultSource(DataSourceState);
        impl DataSourceBase for DefaultSource {
            fn state(&self) -> &DataSourceState {
                &self.0
            }
            fn state_mut(&mut self) -> &mut DataSourceState {
                &mut self.0
            }
        }
        let mut source = DefaultSource(DataSourceState::new("default"));
        let ran = Rc::new(Cell::new(0));
        let ran_in_callback = Rc::clone(&ran);
        source.flush(Some(Rc::new(move || {
            ran_in_callback.set(ran_in_callback.get() + 1)
        })));
        assert_eq!(fake.flushes.get(), 1);
        assert_eq!(ran.get(), 1);
    }

    #[test]
    fn default_clear_and_startup_hooks_do_nothing() {
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(Vec::new());
        let _process =
            PerfettoTracedProcess::with_task_runner(env_of(&fake), Some(as_runner(&runner)));
        struct DefaultSource(DataSourceState);
        impl DataSourceBase for DefaultSource {
            fn state(&self) -> &DataSourceState {
                &self.0
            }
            fn state_mut(&mut self) -> &mut DataSourceState {
                &mut self.0
            }
        }
        let mut source = DefaultSource(DataSourceState::new("default"));
        source.clear_incremental_state();
        source.abort_startup_tracing();
        // The default task runner is the process's.
        assert!(source.get_task_runner().is_some());
        assert_eq!(fake.flushes.get(), 0);
    }

    #[test]
    fn instance_is_unique_per_thread_and_gets_the_task_runner() {
        assert!(!PerfettoTracedProcess::has_instance());
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(Vec::new());
        let _process =
            PerfettoTracedProcess::with_task_runner(env_of(&fake), Some(as_runner(&runner)));
        assert!(PerfettoTracedProcess::has_instance());
        assert!(PerfettoTracedProcess::get_trace_thread().is_none());
        assert!(PerfettoTracedProcess::get_task_runner().is_some());
        assert_eq!(fake.platform_creates.borrow().len(), 1);
        assert!(!fake.platform_creates.borrow()[0].1.defer_delayed_tasks);
        assert_eq!(fake.platform_creates.borrow()[0].1.real_process_id, 42);
        assert!(fake.set_pids.borrow().is_empty());
    }

    #[test]
    #[should_panic(expected = "already exists")]
    fn second_instance_on_the_same_thread_is_refused() {
        let fake = FakeEnv::new(Vec::new());
        let _first = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        let _second = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
    }

    #[test]
    fn process_id_is_set_when_it_differs() {
        let fake = FakeEnv::with_pids(Vec::new(), 99, 42);
        let _process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        assert_eq!(*fake.set_pids.borrow(), vec![99]);
        assert_eq!(fake.platform_creates.borrow()[0].1.real_process_id, 99);
    }

    #[test]
    fn maybe_create_instance_starts_the_trace_thread_and_defers_restart() {
        let first = FakeRunner::new(true);
        let second = FakeRunner::new(true);
        let fake = FakeEnv::new(vec![Rc::clone(&first), Rc::clone(&second)]);
        let process = PerfettoTracedProcess::maybe_create_instance(env_of(&fake), true);
        assert!(PerfettoTracedProcess::get_trace_thread().is_some());
        assert_eq!(
            fake.platform_creates.borrow()[0].1,
            PlatformOptions {
                defer_delayed_tasks: true,
                real_process_id: 42
            }
        );
        assert!(fake.platform_creates.borrow()[0].0);
        // The second call returns the instance that the first one created.
        let again = PerfettoTracedProcess::maybe_create_instance(env_of(&fake), false);
        assert!(Rc::ptr_eq(&process, &again));
        assert_eq!(fake.platform_creates.borrow().len(), 1);
    }

    #[test]
    fn restart_replaces_the_runner_and_runs_the_deferred_socket_connection() {
        let first = FakeRunner::new(true);
        let second = FakeRunner::new(true);
        let fake = FakeEnv::new(vec![Rc::clone(&first), Rc::clone(&second)]);
        let process = PerfettoTracedProcess::maybe_create_instance(env_of(&fake), true);

        let connected = Rc::new(Cell::new(0));
        let connected_in_cb = Rc::clone(&connected);
        let cb: CreateSocketCallback =
            Rc::new(move |_fd| connected_in_cb.set(connected_in_cb.get() + 1));
        process.defer_or_connect_producer_socket(cb);
        // Nothing is connected before the restart, and the socket is not asked.
        assert_eq!(connected.get(), 0);
        assert_eq!(first.posted.borrow().len(), 0);

        process.restart_thread_in_sandbox();
        assert_eq!(fake.platform_resets.get(), 1);
        assert_eq!(fake.backend.detached.get(), 1);
        // The deferred connection is posted to the new runner, and only there.
        assert_eq!(first.run_posted(), 0);
        assert_eq!(second.run_posted(), 1);
        // No service is bound, so the connection is retried after 200 ms.
        assert_eq!(second.delays(), vec![200]);
    }

    #[test]
    fn restart_without_a_thread_is_refused() {
        let fake = FakeEnv::new(Vec::new());
        let process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            process.restart_thread_in_sandbox();
        }));
        assert!(result.is_err());
    }

    #[test]
    fn connect_producer_and_consumer_factory_reach_the_backend() {
        let fake = FakeEnv::new(Vec::new());
        let process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        let queue = TaskQueue::default();
        let (remote, _receiver) = pipe::<dyn PerfettoService>(&queue);
        process.connect_producer(remote);
        assert_eq!(fake.backend.producers_connected.get(), 1);

        fn factory() -> Rc<dyn TracingService> {
            unreachable!("the factory is not called by this test")
        }
        process.set_consumer_connection_factory(factory, as_runner(&FakeRunner::new(true)));
        assert_eq!(fake.backend.factory_set.get(), 1);
    }

    #[test]
    fn socket_connection_is_retried_with_doubling_delays_while_unbound() {
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(vec![Rc::clone(&runner)]);
        let process = PerfettoTracedProcess::maybe_create_instance(env_of(&fake), false);
        let cb: CreateSocketCallback = Rc::new(|_fd| {});
        process.defer_or_connect_producer_socket(cb);
        // ConnectProducerSocketViaMojo(cb, 100 ms) doubles the delay to 200 ms.
        assert_eq!(runner.delays(), vec![200]);
        assert_eq!(runner.run_first_delayed(), Some(200));
        // The retry doubles again, to 400 ms.
        assert_eq!(runner.delays(), vec![400]);
        assert_eq!(runner.run_first_delayed(), Some(400));
        assert_eq!(runner.delays(), vec![800]);
    }

    #[test]
    fn socket_connection_is_capped_at_thirty_seconds() {
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(vec![Rc::clone(&runner)]);
        let _process = PerfettoTracedProcess::maybe_create_instance(env_of(&fake), false);
        let cb: CreateSocketCallback = Rc::new(|_fd| {});
        connect_producer_socket_via_mojo(env_of(&fake), cb, TimeDelta::from_millis(20_000));
        assert_eq!(runner.delays(), vec![30_000]);
    }

    #[test]
    fn bound_socket_connection_passes_the_platform_file_or_retries_at_the_same_delay() {
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(vec![Rc::clone(&runner)]);
        let service = Rc::new(FakeSocketService::default());
        *fake.socket_service.borrow_mut() = Some(Rc::clone(&service));
        let _process = PerfettoTracedProcess::maybe_create_instance(env_of(&fake), false);

        let connected = Rc::new(Cell::new(0));
        let connected_in_cb = Rc::clone(&connected);
        let cb: CreateSocketCallback =
            Rc::new(move |_fd| connected_in_cb.set(connected_in_cb.get() + 1));
        connect_producer_socket_via_mojo(env_of(&fake), cb, TimeDelta::from_millis(100));
        assert_eq!(service.requests.get(), 1);

        // An invalid file retries after the delay that was used for this request.
        service.answer(Some(invalid_file()));
        assert_eq!(runner.delays(), vec![100]);
        assert_eq!(connected.get(), 0);

        // A valid file is handed to the callback.
        let cb: CreateSocketCallback = Rc::new({
            let connected = Rc::clone(&connected);
            move |_fd| connected.set(connected.get() + 1)
        });
        connect_producer_socket_via_mojo(env_of(&fake), cb, TimeDelta::from_millis(100));
        service.answer(Some(valid_file()));
        assert_eq!(connected.get(), 1);
    }

    #[test]
    fn setup_client_library_builds_the_init_args() {
        init_startup_config(&["chrome", "--type=renderer", "--trace-process-track-uuid=12"]);
        let fake = FakeEnv::new(Vec::new());
        let process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        process.setup_client_library(true, true, false);

        let args = fake.init_args.borrow();
        assert_eq!(args.len(), 1);
        let args = &args[0];
        assert!(args.custom_backend);
        assert!(args.system_backend);
        assert!(args.tracing_policy);
        // The process type is set, so the socket is created asynchronously.
        assert!(args.create_socket_async);
        assert_eq!(args.shmem_size_hint_kb, 32 * 1024);
        assert_eq!(args.shmem_batch_commits_duration_ms, 1000);
        assert!(args.shmem_direct_patching_enabled);
        assert!(args.use_monotonic_clock);
        assert!(args.disallow_merging_with_system_tracks);
        assert_eq!(args.process_uuid, Some(12));
        assert_eq!(*fake.registered.borrow(), vec![(true, false)],);
        assert_eq!(
            *fake.uma_names.borrow(),
            vec!["Tracing.Init.Perfetto.Initialize".to_owned()],
        );
    }

    #[test]
    fn setup_client_library_without_consumer_uses_the_smaller_buffer() {
        init_startup_config(&["chrome"]);
        let fake = FakeEnv::new(Vec::new());
        let process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        process.setup_client_library(false, false, true);

        let args = fake.init_args.borrow();
        let args = &args[0];
        assert!(!args.system_backend);
        assert!(!args.tracing_policy);
        assert!(!args.create_socket_async);
        assert_eq!(args.shmem_size_hint_kb, 4 * 1024);
        assert_eq!(args.process_uuid, None);
        assert_eq!(*fake.registered.borrow(), vec![(false, true)]);
    }

    #[test]
    fn system_consumer_is_allowed_only_by_the_callback_or_for_testing() {
        init_startup_config(&["chrome"]);
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(Vec::new());
        *fake.current_runner.borrow_mut() = Some(Rc::clone(&runner));
        let process =
            PerfettoTracedProcess::with_task_runner(env_of(&fake), Some(as_runner(&runner)));

        let results = Rc::new(RefCell::new(Vec::new()));
        let record = {
            let results = Rc::clone(&results);
            Rc::new(move |allowed: bool| results.borrow_mut().push(allowed)) as Rc<dyn Fn(bool)>
        };

        // No callback is set: all system consumers are denied.
        process.should_allow_consumer_session(BackendType::SystemBackend, Rc::clone(&record));
        // Other backends are always allowed.
        process.should_allow_consumer_session(BackendType::Other, Rc::clone(&record));

        process.set_allow_system_tracing_consumer_callback(Some(Rc::new(|| true)));
        process.should_allow_consumer_session(BackendType::SystemBackend, Rc::clone(&record));

        process.set_allow_system_tracing_consumer_callback(None);
        PerfettoTracedProcess::set_allow_system_tracing_consumer_for_testing(true);
        process.should_allow_consumer_session(BackendType::SystemBackend, Rc::clone(&record));
        PerfettoTracedProcess::set_allow_system_tracing_consumer_for_testing(false);

        assert_eq!(*results.borrow(), vec![false, true, true, true]);
    }

    #[test]
    fn system_consumer_callback_is_asked_on_its_own_sequence() {
        init_startup_config(&["chrome"]);
        let owner = FakeRunner::new(true);
        let fake = FakeEnv::new(Vec::new());
        *fake.current_runner.borrow_mut() = Some(Rc::clone(&owner));
        let process =
            PerfettoTracedProcess::with_task_runner(env_of(&fake), Some(as_runner(&owner)));
        process.set_allow_system_tracing_consumer_callback(Some(Rc::new(|| false)));

        // The request comes from another sequence, so it is posted back.
        owner.in_sequence.set(false);
        let results = Rc::new(RefCell::new(Vec::new()));
        let results_in_cb = Rc::clone(&results);
        process.should_allow_consumer_session(
            BackendType::SystemBackend,
            Rc::new(move |allowed| results_in_cb.borrow_mut().push(allowed)),
        );
        assert!(results.borrow().is_empty());
        // The posted task runs on the owner's sequence.
        owner.in_sequence.set(true);
        assert_eq!(owner.run_posted(), 1);
        assert_eq!(*results.borrow(), vec![false]);
    }

    #[test]
    fn can_adopt_startup_session_compares_chrome_configs_then_asks_perfetto() {
        let fake = FakeEnv::new(Vec::new());
        let _process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        let startup = DataSourceConfig {
            chrome_config: Some(ChromeConfig {
                trace_config: Some("startup".to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let service = DataSourceConfig {
            name: "track_event".to_owned(),
            chrome_config: Some(ChromeConfig {
                trace_config: Some("service".to_owned()),
                privacy_filtering_enabled: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };

        // Different trace configs cannot be adopted, and perfetto is not asked.
        fake.equivalent.set(false);
        assert!(!DataSourceProxy::<()>::can_adopt_startup_session(
            &*env_of(&fake),
            &startup,
            &service
        ));
        assert!(fake.adopt_args.borrow().is_empty());

        // Equivalent trace configs: the Chrome configs are cleared before perfetto
        // compares the rest, and the names are kept.
        fake.equivalent.set(true);
        assert!(DataSourceProxy::<()>::can_adopt_startup_session(
            &*env_of(&fake),
            &startup,
            &service
        ));
        let adopt_args = fake.adopt_args.borrow();
        assert_eq!(adopt_args.len(), 1);
        let (startup_seen, service_seen) = &adopt_args[0];
        assert_eq!(startup_seen.chrome_config, Some(ChromeConfig::default()));
        assert_eq!(service_seen.chrome_config, Some(ChromeConfig::default()));
        assert_eq!(service_seen.name, "track_event");
    }

    #[test]
    fn can_adopt_startup_session_needs_no_instance() {
        // The C++ method reads no process state, so it works without an instance.
        assert!(!PerfettoTracedProcess::has_instance());
        let fake = FakeEnv::new(Vec::new());
        let startup = DataSourceConfig::default();
        let service = DataSourceConfig::default();
        assert!(DataSourceProxy::<()>::can_adopt_startup_session(
            &*env_of(&fake),
            &startup,
            &service
        ));
        assert_eq!(fake.adopt_args.borrow().len(), 1);
    }

    #[test]
    #[should_panic(expected = "no current sequenced task runner")]
    fn system_consumer_callback_needs_a_current_task_runner() {
        let fake = FakeEnv::new(Vec::new());
        let process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        // No current default sequence is set in the fake, as the C++ CHECKs.
        process.set_allow_system_tracing_consumer_callback(Some(Rc::new(|| true)));
    }

    #[test]
    fn can_adopt_startup_session_without_chrome_configs_asks_perfetto_as_is() {
        let fake = FakeEnv::new(Vec::new());
        let _process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        fake.adopt_default.set(false);
        let startup = DataSourceConfig {
            name: "a".to_owned(),
            ..Default::default()
        };
        let service = DataSourceConfig {
            name: "b".to_owned(),
            ..Default::default()
        };
        assert!(!DataSourceProxy::<()>::can_adopt_startup_session(
            &*env_of(&fake),
            &startup,
            &service
        ));
        assert_eq!(fake.adopt_args.borrow()[0].0, startup);
        assert_eq!(fake.adopt_args.borrow()[0].1, service);
    }

    #[test]
    fn proxy_posts_start_and_stop_to_the_data_source_runner() {
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(Vec::new());
        let _process =
            PerfettoTracedProcess::with_task_runner(env_of(&fake), Some(as_runner(&runner)));
        let source: Rc<RefCell<dyn DataSourceBase>> =
            Rc::new(RefCell::new(test_source("track_event")));
        let mut proxy = DataSourceProxy::<()>::new(Rc::clone(&source));
        const { assert!(!DataSourceProxy::<()>::SUPPORTS_MULTIPLE_INSTANCES) };

        proxy.on_setup(&DataSourceConfig {
            name: "track_event".to_owned(),
            ..Default::default()
        });
        proxy.on_start();
        // Nothing starts until the runner runs the posted task.
        assert_eq!(runner.run_posted(), 1);

        let finished = Rc::new(Cell::new(false));
        let finished_in_stop = Rc::clone(&finished);
        proxy.on_stop(move || Box::new(move || finished_in_stop.set(true)) as OnceClosure);
        assert_eq!(runner.run_posted(), 1);
        assert!(finished.get());
        proxy.will_clear_incremental_state();
    }

    #[test]
    fn changing_proxy_follows_the_current_data_source() {
        let runner = FakeRunner::new(true);
        let fake = FakeEnv::new(Vec::new());
        let _process =
            PerfettoTracedProcess::with_task_runner(env_of(&fake), Some(as_runner(&runner)));
        let slot: DataSourceSlotRef = Rc::new(RefCell::new(None));
        let mut proxy = DataSourceProxy::<()>::new_changing(Rc::clone(&slot));

        let first: Rc<RefCell<dyn DataSourceBase>> = Rc::new(RefCell::new(test_source("first")));
        *slot.borrow_mut() = Some(Rc::clone(&first));
        proxy.on_setup(&DataSourceConfig {
            name: "first".to_owned(),
            ..Default::default()
        });
        proxy.on_start();
        assert_eq!(runner.run_posted(), 1);
        proxy.will_clear_incremental_state();
        assert_eq!(first.borrow().name(), "first");
    }

    #[test]
    fn dropping_the_instance_clears_it() {
        let fake = FakeEnv::new(Vec::new());
        let process = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        assert!(PerfettoTracedProcess::has_instance());
        drop(process);
        assert!(!PerfettoTracedProcess::has_instance());
        // A new instance can be made on the same thread.
        let _again = PerfettoTracedProcess::with_task_runner(
            env_of(&fake),
            Some(as_runner(&FakeRunner::new(true))),
        );
        assert!(PerfettoTracedProcess::has_instance());
    }

    #[test]
    fn log_messages_take_the_severity_of_their_level() {
        let record = on_perfetto_log_message(3, "file.cc", 12, "text");
        assert_eq!(
            record,
            PerfettoLogRecord {
                severity: 2,
                filename: "file.cc".to_owned(),
                line: 12,
                message: "text".to_owned(),
            }
        );
    }

    #[test]
    fn get_panics_without_an_instance() {
        let result = std::panic::catch_unwind(PerfettoTracedProcess::get);
        assert!(result.is_err());
    }
}

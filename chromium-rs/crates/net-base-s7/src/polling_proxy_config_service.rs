// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/polling_proxy_config_service.{h,cc}`: a proxy
//! config service that polls for the system settings in the background, and
//! notifies its observers when they change.
//!
//! The C++ `Core` is reference-counted, because it is used from a worker
//! thread. Here the `Core` is in an `Rc<RefCell<_>>`, and the poll result
//! comes back through the [`PollTaskRunner`], which is the seam of the worker
//! thread. The reply holds the core, so the core lives until the poll
//! completes, as in the C++. Dropping the service sets `orphaned`, which is the
//! C++ `Orphan()`: then no observer is called.
//!
//! The worker thread is not in this crate. `ProxyConfigWithAnnotation` is not
//! `Send`, because `net_base_s4::scheme_host_port_matcher_rule::
//! SchemeHostPortMatcherRule` has no `Send` bound, so a poll result cannot
//! cross to the origin thread. A runner must therefore call `task` and `reply`
//! on one thread. The tests use a runner that keeps them in a queue.
//!
//! The C++ `ProxyConfigService` implementation is not here. Its
//! `GetLatestProxyConfig` copies the config into the caller's object, and
//! `ProxyConfigWithAnnotation` has no `Clone`. [`PollingProxyConfigService::
//! get_latest_proxy_config`] gives a shared reference to the last config.
//!
//! The `base::TimeTicks::Now()` of the C++ is [`now`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use chromium_base::observers::ObserverList;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_proxy_resolution_s1::proxy_config_service::{
    ConfigAvailability, ProxyConfigServiceObserver,
};
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;

/// `PollingProxyConfigService::GetConfigFunction`: returns the current proxy
/// configuration. It is called from the worker, so it must be thread-safe.
pub type GetConfigFunction =
    Arc<dyn Fn(NetworkTrafficAnnotationTag, &mut ProxyConfigWithAnnotation) + Send + Sync>;

/// `base::ThreadPool::PostTask` with `MayBlock`: the seam of the worker thread.
/// `task` is the `PollAsync` work, and `reply` is the `GetConfigCompleted`
/// step, which the C++ posts back to the origin thread.
pub trait PollTaskRunner {
    /// Runs `task` in the background, then calls `reply` with its result.
    fn post_blocking(
        &self,
        task: Box<dyn FnOnce() -> ProxyConfigWithAnnotation>,
        reply: Box<dyn FnOnce(ProxyConfigWithAnnotation)>,
    );
}

/// `base::TimeTicks::Now()`: the time since the first call in this process.
pub fn now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// `PollingProxyConfigService::Core`.
struct Core {
    get_config_func: GetConfigFunction,
    poll_interval: TimeDelta,
    traffic_annotation: NetworkTrafficAnnotationTag,
    runner: Rc<dyn PollTaskRunner>,
    /// Shared, so that the observers are called without a borrow of the core.
    observers: Rc<ObserverList<dyn ProxyConfigServiceObserver>>,
    /// The last configuration that was seen, or `None` before the first one.
    /// It is shared, so that the observers get it without a borrow.
    last_config: Option<Rc<ProxyConfigWithAnnotation>>,
    /// When the last poll started, or `None` if none did.
    last_poll_time: Option<TimeTicks>,
    poll_task_outstanding: bool,
    poll_task_queued: bool,
    /// Set when the service is dropped, so that a reply does not call the
    /// observers.
    orphaned: bool,
}

/// `PollingProxyConfigService`: a polling config service.
pub struct PollingProxyConfigService {
    core: Rc<RefCell<Core>>,
}

impl PollingProxyConfigService {
    /// `PollingProxyConfigService(poll_interval, get_config_func,
    /// traffic_annotation)`, with the runner of the worker thread.
    pub fn new(
        poll_interval: TimeDelta,
        get_config_func: GetConfigFunction,
        traffic_annotation: NetworkTrafficAnnotationTag,
        runner: Rc<dyn PollTaskRunner>,
    ) -> Self {
        Self {
            core: Rc::new(RefCell::new(Core {
                get_config_func,
                poll_interval,
                traffic_annotation,
                runner,
                observers: Rc::new(ObserverList::default()),
                last_config: None,
                last_poll_time: None,
                poll_task_outstanding: false,
                poll_task_queued: false,
                orphaned: false,
            })),
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn ProxyConfigServiceObserver>) {
        let observers = self.core.borrow().observers.clone();
        observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn ProxyConfigServiceObserver>) {
        let observers = self.core.borrow().observers.clone();
        observers.remove(observer);
    }

    /// `GetLatestProxyConfig`, without the copy of the C++: the last config
    /// that was seen, or `None` if there is none yet. It first runs
    /// `OnLazyPoll`. The availability is `Valid` for `Some`, and `Pending` for
    /// `None`.
    pub fn get_latest_proxy_config(
        &self,
    ) -> (ConfigAvailability, Option<Rc<ProxyConfigWithAnnotation>>) {
        self.on_lazy_poll();
        let config = self.core.borrow().last_config.clone();
        let availability = match config {
            Some(_) => ConfigAvailability::Valid,
            None => ConfigAvailability::Pending,
        };
        (availability, config)
    }

    /// `OnLazyPoll`: checks for a new configuration if enough time has passed
    /// since the last poll.
    pub fn on_lazy_poll(&self) {
        let (last_poll_time, poll_interval) = {
            let core = self.core.borrow();
            (core.last_poll_time, core.poll_interval)
        };
        let due = match last_poll_time {
            None => true,
            Some(last) => now() - last > poll_interval,
        };
        if due {
            self.check_for_changes_now();
        }
    }

    /// `UsesPolling`: always true.
    pub fn uses_polling(&self) -> bool {
        true
    }

    /// `CheckForChangesNow`: starts a poll, or queues one if a poll is
    /// outstanding.
    pub fn check_for_changes_now(&self) {
        check_for_changes_now(&self.core);
    }
}

impl Drop for PollingProxyConfigService {
    /// `~PollingProxyConfigService()`: `core_->Orphan()`. The core lives until
    /// its poll completes, and then it calls no observer.
    fn drop(&mut self) {
        self.core.borrow_mut().orphaned = true;
    }
}

/// `Core::CheckForChangesNow`.
fn check_for_changes_now(core: &Rc<RefCell<Core>>) {
    let (get_config, annotation, runner) = {
        let mut state = core.borrow_mut();
        if state.poll_task_outstanding {
            // Only one poll is outstanding at a time. A request that comes in
            // meanwhile waits until the current poll completes.
            state.poll_task_queued = true;
            return;
        }
        state.last_poll_time = Some(now());
        state.poll_task_outstanding = true;
        state.poll_task_queued = false;
        (
            state.get_config_func.clone(),
            state.traffic_annotation,
            state.runner.clone(),
        )
    };
    let task = Box::new(move || {
        // `PollAsync`: calls the function, which reads the settings.
        let mut config = ProxyConfigWithAnnotation::default();
        get_config(annotation, &mut config);
        config
    });
    let core_for_reply = core.clone();
    let reply = Box::new(move |config: ProxyConfigWithAnnotation| {
        // `PollAsync` posts `GetConfigCompleted` to the origin.
        get_config_completed(&core_for_reply, config);
    });
    runner.post_blocking(task, reply);
}

/// `Core::GetConfigCompleted`: notifies the observers if the config changed,
/// then polls again if a poll was queued.
fn get_config_completed(core: &Rc<RefCell<Core>>, config: ProxyConfigWithAnnotation) {
    let (observers, changed, queued) = {
        let mut state = core.borrow_mut();
        state.poll_task_outstanding = false;
        if state.orphaned {
            // The service was dropped: there are no observers to call.
            return;
        }
        let changed = match &state.last_config {
            None => true,
            Some(last) => !last.value().equals(config.value()),
        };
        let changed = if changed {
            let config = Rc::new(config);
            state.last_config = Some(config.clone());
            Some(config)
        } else {
            None
        };
        (state.observers.clone(), changed, state.poll_task_queued)
    };
    if let Some(config) = changed {
        // The observers are called without a borrow of the core, so that they
        // may call back into the service.
        observers.notify(|observer| {
            observer.on_proxy_config_changed(&config, ConfigAvailability::Valid);
        });
    }
    if queued {
        check_for_changes_now(core);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use net_proxy_resolution_s1::proxy_config::ProxyConfig;
    use net_proxy_resolution_s1::proxy_config_with_annotation::DIRECT_PROXY_TRAFFIC_ANNOTATION;

    use super::*;

    /// A runner that keeps the polls in a queue, until the test runs them.
    type QueuedPoll = (
        Box<dyn FnOnce() -> ProxyConfigWithAnnotation>,
        Box<dyn FnOnce(ProxyConfigWithAnnotation)>,
    );

    #[derive(Default)]
    struct QueueRunner {
        tasks: RefCell<VecDeque<QueuedPoll>>,
    }

    impl QueueRunner {
        /// Runs the next poll and its reply. Returns false if there is none.
        fn run_one(&self) -> bool {
            let next = self.tasks.borrow_mut().pop_front();
            match next {
                Some((task, reply)) => {
                    reply(task());
                    true
                }
                None => false,
            }
        }

        fn pending(&self) -> usize {
            self.tasks.borrow().len()
        }
    }

    impl PollTaskRunner for QueueRunner {
        fn post_blocking(
            &self,
            task: Box<dyn FnOnce() -> ProxyConfigWithAnnotation>,
            reply: Box<dyn FnOnce(ProxyConfigWithAnnotation)>,
        ) {
            self.tasks.borrow_mut().push_back((task, reply));
        }
    }

    /// An observer that records the availability of each call.
    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<ConfigAvailability>>,
    }

    impl ProxyConfigServiceObserver for Recorder {
        fn on_proxy_config_changed(
            &self,
            _config: &ProxyConfigWithAnnotation,
            availability: ConfigAvailability,
        ) {
            self.calls.borrow_mut().push(availability);
        }
    }

    /// A config that has the PAC URL `http://pac<n>/`.
    fn config_number(n: usize) -> ProxyConfigWithAnnotation {
        let mut proxy_config = ProxyConfig::create_direct();
        proxy_config.set_pac_url(url_parse_s1::gurl(&format!("http://pac{n}/")));
        ProxyConfigWithAnnotation::new(proxy_config, DIRECT_PROXY_TRAFFIC_ANNOTATION)
    }

    /// A getter that returns `config_number` of the counter, which the test
    /// changes.
    fn getter(counter: Arc<std::sync::atomic::AtomicUsize>) -> GetConfigFunction {
        Arc::new(move |_annotation, config| {
            let n = counter.load(std::sync::atomic::Ordering::SeqCst);
            *config = config_number(n);
        })
    }

    fn service_with(
        counter: Arc<std::sync::atomic::AtomicUsize>,
        runner: Rc<QueueRunner>,
    ) -> PollingProxyConfigService {
        PollingProxyConfigService::new(
            TimeDelta::from_minutes(1),
            getter(counter),
            DIRECT_PROXY_TRAFFIC_ANNOTATION,
            runner,
        )
    }

    #[test]
    fn first_lazy_poll_starts_a_poll_and_the_result_is_seen() {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let runner = Rc::new(QueueRunner::default());
        let service = service_with(counter, runner.clone());
        let recorder: Rc<dyn ProxyConfigServiceObserver> = Rc::new(Recorder::default());
        service.add_observer(&recorder);

        let (availability, config) = service.get_latest_proxy_config();
        assert_eq!(availability, ConfigAvailability::Pending);
        assert!(config.is_none());
        assert_eq!(runner.pending(), 1);

        assert!(runner.run_one());
        let (availability, config) = service.get_latest_proxy_config();
        assert_eq!(availability, ConfigAvailability::Valid);
        assert!(config.is_some());
    }

    #[test]
    fn observers_are_called_only_when_the_config_changes() {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let runner = Rc::new(QueueRunner::default());
        let service = service_with(counter.clone(), runner.clone());
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn ProxyConfigServiceObserver> = recorder.clone();
        service.add_observer(&observer);

        service.check_for_changes_now();
        assert!(runner.run_one());
        assert_eq!(
            recorder.calls.borrow().as_slice(),
            [ConfigAvailability::Valid]
        );

        // The same config again: no call.
        service.check_for_changes_now();
        assert!(runner.run_one());
        assert_eq!(recorder.calls.borrow().len(), 1);

        // A new config: a call.
        counter.store(2, std::sync::atomic::Ordering::SeqCst);
        service.check_for_changes_now();
        assert!(runner.run_one());
        assert_eq!(recorder.calls.borrow().len(), 2);
    }

    #[test]
    fn removed_observers_are_not_called() {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let runner = Rc::new(QueueRunner::default());
        let service = service_with(counter, runner.clone());
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn ProxyConfigServiceObserver> = recorder.clone();
        service.add_observer(&observer);
        service.remove_observer(&observer);

        service.check_for_changes_now();
        assert!(runner.run_one());
        assert!(recorder.calls.borrow().is_empty());
    }

    #[test]
    fn a_poll_requested_while_one_is_outstanding_runs_after_it() {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let runner = Rc::new(QueueRunner::default());
        let service = service_with(counter, runner.clone());

        service.check_for_changes_now();
        service.check_for_changes_now();
        assert_eq!(runner.pending(), 1, "only one poll is started");

        assert!(runner.run_one());
        assert_eq!(
            runner.pending(),
            1,
            "the queued poll is started at completion"
        );
        assert!(runner.run_one());
        assert_eq!(runner.pending(), 0);
    }

    #[test]
    fn a_dropped_service_ignores_its_poll_result() {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let runner = Rc::new(QueueRunner::default());
        let recorder = Rc::new(Recorder::default());
        {
            let service = service_with(counter, runner.clone());
            let observer: Rc<dyn ProxyConfigServiceObserver> = recorder.clone();
            service.add_observer(&observer);
            service.check_for_changes_now();
        }
        // The reply finds no service, and no observer is called.
        assert!(runner.run_one());
        assert!(recorder.calls.borrow().is_empty());
    }

    #[test]
    fn polling_is_reported() {
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let runner = Rc::new(QueueRunner::default());
        let service = service_with(counter, runner);
        assert!(service.uses_polling());
    }
}

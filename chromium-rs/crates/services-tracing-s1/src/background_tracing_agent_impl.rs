// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::BackgroundTracingAgentImpl`: the agent that a process gives to the
//! browser for background tracing. It reports named triggers and histogram
//! changes that match a rule.
//!
//! The C++ code uses classes that no crate has: `base::trace_event::
//! NamedTriggerManager`, `base::StatisticsRecorder`, the task runner of the
//! current sequence, `base::trace_event::GetNextGlobalTraceId`, and
//! `MemoryDumpManager`. They are the calls of [`BackgroundTracingHost`] and
//! [`SequencedTaskRunner`], which the caller implements. The trace instant
//! events (`TRACE_EVENT_INSTANT`) are not ported, as tracing is left out.
//!
//! Known differences from the C++:
//! - Histogram callbacks run on the thread that records the sample. Here there
//!   is only one thread, so they never need to be posted to another one.
//! - `Rc` and `Weak` take the place of `WeakPtr`, and the mojo `Remote` is a
//!   `bindings::Remote`.

use std::any::Any;
use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::tracing::public::mojom::background_tracing_agent::{
    BackgroundTracingAgent, BackgroundTracingAgentClient, BackgroundTracingRule,
};

/// `base::Histogram::Sample32`.
pub type Sample32 = i32;

/// The callback of a histogram observer: the event ID if the sample has one, the
/// histogram name, its hash, and the sample.
pub type HistogramSampleCallback = Box<dyn Fn(Option<u64>, &str, u64, Sample32)>;

/// A task runner of one sequence: the `base::SequencedTaskRunner` that the agent
/// uses.
pub trait SequencedTaskRunner {
    /// `RunsTasksInCurrentSequence`.
    fn runs_tasks_in_current_sequence(&self) -> bool;
    /// `PostTask`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// `base::trace_event::NamedTriggerManager`, which the agent is a subclass of.
/// Only the virtual method is here.
pub trait NamedTriggerManager {
    /// `DoEmitNamedTrigger`. Returns whether the trigger was handled.
    fn do_emit_named_trigger(&self, trigger_name: &str, value: Option<i32>, flow_id: u64) -> bool;
}

/// The process-wide services that the agent uses.
pub trait BackgroundTracingHost {
    /// `SequencedTaskRunner::GetCurrentDefault()`.
    fn current_task_runner(&self) -> Rc<dyn SequencedTaskRunner>;
    /// `NamedTriggerManager::SetInstance`. `None` removes the instance.
    fn set_named_trigger_manager(&self, manager: Option<Weak<dyn NamedTriggerManager>>);
    /// `base::trace_event::GetNextGlobalTraceId()`.
    fn next_global_trace_id(&self) -> u64;
    /// `StatisticsRecorder::ScopedHistogramSampleObserver`. The observer is
    /// removed when the returned handle is dropped.
    fn observe_histogram(
        &self,
        histogram_name: &str,
        callback: HistogramSampleCallback,
    ) -> Box<dyn Any>;
    /// `MemoryDumpManager::set_tracing_process_id`.
    fn set_tracing_process_id(&self, tracing_process_id: u64);
}

/// `tracing::BackgroundTracingAgentImpl`.
pub struct BackgroundTracingAgentImpl {
    host: Rc<dyn BackgroundTracingHost>,
    client: Remote<dyn BackgroundTracingAgentClient>,
    /// The observers, by rule ID. The handle removes its observer when dropped.
    histogram_callback_map: RefCell<BTreeMap<String, Box<dyn Any>>>,
    task_runner: Rc<dyn SequencedTaskRunner>,
    weak_self: Weak<Self>,
}

impl BackgroundTracingAgentImpl {
    /// `BackgroundTracingAgentImpl::BackgroundTracingAgentImpl`: tells the client
    /// that the agent is initialized, and registers as the named trigger manager.
    pub fn new(
        host: Rc<dyn BackgroundTracingHost>,
        client: PendingRemote<dyn BackgroundTracingAgentClient>,
    ) -> Rc<Self> {
        let client = client.bind();
        client.call(|client| client.on_initialized());
        let task_runner = host.current_task_runner();
        let this = Rc::new_cyclic(|weak_self| Self {
            host,
            client,
            histogram_callback_map: RefCell::new(BTreeMap::new()),
            task_runner,
            weak_self: weak_self.clone(),
        });
        let manager: Weak<dyn NamedTriggerManager> =
            Rc::downgrade(&this) as Weak<dyn NamedTriggerManager>;
        this.host.set_named_trigger_manager(Some(manager));
        this
    }

    /// `BackgroundTracingAgentImpl::DoEmitNamedTriggerImpl`: sends the trigger to
    /// the client, on the sequence of the agent.
    fn do_emit_named_trigger_impl(&self, trigger_name: String, value: Option<i32>, flow_id: u64) {
        if !self.task_runner.runs_tasks_in_current_sequence() {
            let weak_self = self.weak_self.clone();
            self.task_runner.post_task(Box::new(move || {
                if let Some(agent) = weak_self.upgrade() {
                    agent.do_emit_named_trigger_impl(trigger_name, value, flow_id);
                }
            }));
            return;
        }
        self.client.call(move |client| {
            client.on_trigger_background_trace(
                BackgroundTracingRule {
                    rule_id: trigger_name,
                },
                value,
                flow_id,
            )
        });
    }

    /// `BackgroundTracingAgentImpl::OnHistogramChanged`: reports a sample of a
    /// histogram that is in the range of the rule. The trace instant event is not
    /// ported.
    fn on_histogram_changed(
        &self,
        rule_id: String,
        (histogram_lower_value, histogram_upper_value): (Sample32, Sample32),
        event_id: Option<u64>,
        _histogram_name: &str,
        _name_hash: u64,
        actual_value: Sample32,
    ) {
        if actual_value < histogram_lower_value || actual_value > histogram_upper_value {
            return;
        }
        // The C++ code takes the next trace ID even when there is an event ID.
        let next_trace_id = self.host.next_global_trace_id();
        let flow_id = event_id.unwrap_or(next_trace_id);
        self.client.call(move |client| {
            client.on_trigger_background_trace(
                BackgroundTracingRule { rule_id },
                Some(actual_value),
                flow_id,
            )
        });
    }
}

impl Drop for BackgroundTracingAgentImpl {
    /// `~BackgroundTracingAgentImpl`: removes this agent as the named trigger
    /// manager. The observers are dropped after this, as in C++.
    fn drop(&mut self) {
        self.host.set_named_trigger_manager(None);
    }
}

impl BackgroundTracingAgent for BackgroundTracingAgentImpl {
    /// `SetUMACallback`: observes the histogram. The observer of a rule that
    /// already has one is not kept, as `std::map::insert` does not replace.
    fn set_uma_callback(
        &self,
        rule: BackgroundTracingRule,
        histogram_name: String,
        histogram_lower_value: i32,
        histogram_upper_value: i32,
    ) {
        let weak_self = self.weak_self.clone();
        let rule_id = rule.rule_id;
        let callback_rule_id = rule_id.clone();
        let observer = self.host.observe_histogram(
            &histogram_name,
            Box::new(move |event_id, name, name_hash, actual_value| {
                if let Some(agent) = weak_self.upgrade() {
                    agent.on_histogram_changed(
                        callback_rule_id.clone(),
                        (histogram_lower_value, histogram_upper_value),
                        event_id,
                        name,
                        name_hash,
                        actual_value,
                    );
                }
            }),
        );
        // The observer is dropped outside the borrow, as dropping it can run code.
        let replaced = {
            let mut map = self.histogram_callback_map.borrow_mut();
            match map.entry(rule_id) {
                Entry::Vacant(entry) => {
                    entry.insert(observer);
                    None
                }
                Entry::Occupied(_) => Some(observer),
            }
        };
        drop(replaced);
    }

    /// `ClearUMACallback`: removes the observer of the rule.
    fn clear_uma_callback(&self, rule: BackgroundTracingRule) {
        let removed = self
            .histogram_callback_map
            .borrow_mut()
            .remove(&rule.rule_id);
        drop(removed);
    }
}

impl NamedTriggerManager for BackgroundTracingAgentImpl {
    /// `DoEmitNamedTrigger`: the trace event is not ported.
    fn do_emit_named_trigger(&self, trigger_name: &str, value: Option<i32>, flow_id: u64) -> bool {
        self.do_emit_named_trigger_impl(trigger_name.to_string(), value, flow_id);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use chromium_mojom::services::tracing::public::mojom::background_tracing_agent::BackgroundTracingAgentProvider;

    use crate::background_tracing_agent_provider_impl::BackgroundTracingAgentProviderImpl;

    /// The one sequence of the test. Posted tasks run on the queue.
    struct TestTaskRunner {
        queue: TaskQueue,
    }

    impl SequencedTaskRunner for TestTaskRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.queue.post(task);
        }
    }

    /// The histogram observers of the test, which stand in for
    /// `StatisticsRecorder`.
    #[derive(Default)]
    struct Observers {
        list: RefCell<Vec<(u64, String, HistogramSampleCallback)>>,
        next_id: Cell<u64>,
    }

    impl Observers {
        /// Records a sample, as `LOCAL_HISTOGRAM_COUNTS` does. The name hash is 0
        /// here, as no hash function is ported.
        fn record(&self, name: &str, sample: Sample32) {
            for (_, observed, callback) in self.list.borrow().iter() {
                if observed == name {
                    callback(None, name, 0, sample);
                }
            }
        }
    }

    /// Removes its observer when dropped.
    struct ObserverHandle {
        observers: Rc<Observers>,
        id: u64,
    }

    impl Drop for ObserverHandle {
        fn drop(&mut self) {
            self.observers
                .list
                .borrow_mut()
                .retain(|(id, _, _)| *id != self.id);
        }
    }

    struct TestHost {
        task_runner: Rc<dyn SequencedTaskRunner>,
        manager: RefCell<Option<Weak<dyn NamedTriggerManager>>>,
        observers: Rc<Observers>,
        next_trace_id: Cell<u64>,
        tracing_process_id: Cell<u64>,
    }

    impl TestHost {
        /// Calls the registered named trigger manager. The C++ test calls the
        /// free function `EmitNamedTrigger`, which is not ported.
        fn emit_named_trigger(&self, name: &str) {
            let manager = self
                .manager
                .borrow()
                .as_ref()
                .and_then(|weak| weak.upgrade());
            if let Some(manager) = manager {
                manager.do_emit_named_trigger(name, None, 0);
            }
        }
    }

    impl BackgroundTracingHost for TestHost {
        fn current_task_runner(&self) -> Rc<dyn SequencedTaskRunner> {
            self.task_runner.clone()
        }
        fn set_named_trigger_manager(&self, manager: Option<Weak<dyn NamedTriggerManager>>) {
            *self.manager.borrow_mut() = manager;
        }
        fn next_global_trace_id(&self) -> u64 {
            let id = self.next_trace_id.get() + 1;
            self.next_trace_id.set(id);
            id
        }
        fn observe_histogram(
            &self,
            histogram_name: &str,
            callback: HistogramSampleCallback,
        ) -> Box<dyn Any> {
            let id = self.observers.next_id.get();
            self.observers.next_id.set(id + 1);
            self.observers
                .list
                .borrow_mut()
                .push((id, histogram_name.to_string(), callback));
            Box::new(ObserverHandle {
                observers: self.observers.clone(),
                id,
            })
        }
        fn set_tracing_process_id(&self, tracing_process_id: u64) {
            self.tracing_process_id.set(tracing_process_id);
        }
    }

    /// The client of the agent: counts the calls it gets.
    #[derive(Default)]
    struct ClientRecorder {
        on_initialized_count: Cell<usize>,
        on_trigger_background_trace_count: Cell<usize>,
        on_trigger_background_trace_rule_id: RefCell<String>,
    }

    impl BackgroundTracingAgentClient for ClientRecorder {
        fn on_initialized(&self) {
            self.on_initialized_count
                .set(self.on_initialized_count.get() + 1);
        }
        fn on_trigger_background_trace(
            &self,
            rule: BackgroundTracingRule,
            _histogram_value: Option<i32>,
            _flow_id: u64,
        ) {
            self.on_trigger_background_trace_count
                .set(self.on_trigger_background_trace_count.get() + 1);
            *self.on_trigger_background_trace_rule_id.borrow_mut() = rule.rule_id;
        }
    }

    /// The test fixture of the C++ `BackgroundTracingAgentImplTest`: a provider
    /// that has created one agent for one client.
    struct Fixture {
        queue: TaskQueue,
        host: Rc<TestHost>,
        _provider: Remote<dyn BackgroundTracingAgentProvider>,
        _provider_receiver: Rc<BackgroundTracingAgentProviderImpl>,
        agent: Remote<dyn BackgroundTracingAgent>,
        client: Rc<ClientRecorder>,
        _client_receiver: Receiver<dyn BackgroundTracingAgentClient>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let host = Rc::new(TestHost {
                task_runner: Rc::new(TestTaskRunner {
                    queue: queue.clone(),
                }),
                manager: RefCell::new(None),
                observers: Rc::new(Observers::default()),
                next_trace_id: Cell::new(0),
                tracing_process_id: Cell::new(0),
            });
            let provider = Rc::new(BackgroundTracingAgentProviderImpl::new(host.clone()));
            let (provider_pending, provider_receiver_pending) =
                pipe::<dyn BackgroundTracingAgentProvider>(&queue);
            provider.add_binding(provider_receiver_pending);
            let provider_remote = provider_pending.bind();

            let client = Rc::new(ClientRecorder::default());
            let (client_pending, client_receiver_pending) =
                pipe::<dyn BackgroundTracingAgentClient>(&queue);
            let client_receiver = client_receiver_pending.bind(client.clone());

            let (agent_pending, agent_receiver_pending) =
                pipe::<dyn BackgroundTracingAgent>(&queue);
            provider_remote
                .call(move |provider| provider.create(0, client_pending, agent_receiver_pending));

            Self {
                queue,
                host,
                _provider: provider_remote,
                _provider_receiver: provider,
                agent: agent_pending.bind(),
                client,
                _client_receiver: client_receiver,
            }
        }

        fn run_until_idle(&self) {
            self.queue.run_until_idle();
        }

        fn set_uma_callback(&self, rule_id: &str, histogram_name: &str, lower: i32, upper: i32) {
            let rule_id = rule_id.to_string();
            let histogram_name = histogram_name.to_string();
            self.agent.call(move |agent| {
                agent.set_uma_callback(
                    BackgroundTracingRule { rule_id },
                    histogram_name,
                    lower,
                    upper,
                )
            });
        }
    }

    #[test]
    fn test_initialize() {
        let fixture = Fixture::new();
        fixture.run_until_idle();
        assert_eq!(1, fixture.client.on_initialized_count.get());
    }

    #[test]
    fn test_emit_named_trigger() {
        let fixture = Fixture::new();
        fixture.run_until_idle();
        fixture.host.emit_named_trigger("foo1");
        // The run ensures that the OnTriggerBackgroundTrace call is processed.
        fixture.run_until_idle();
        assert_eq!(1, fixture.client.on_initialized_count.get());
        assert_eq!(1, fixture.client.on_trigger_background_trace_count.get());
        assert_eq!(
            "foo1",
            *fixture.client.on_trigger_background_trace_rule_id.borrow()
        );
    }

    #[test]
    fn test_histogram_does_not_trigger() {
        let fixture = Fixture::new();
        fixture.host.observers.record("foo1", 10);
        fixture.set_uma_callback("rule1", "foo1", 20000, 25000);
        fixture.run_until_idle();
        assert_eq!(1, fixture.client.on_initialized_count.get());
        assert_eq!(0, fixture.client.on_trigger_background_trace_count.get());
    }

    #[test]
    fn test_histogram_triggers_existing_sample() {
        let fixture = Fixture::new();
        // The sample exists before SetUMACallback is processed.
        fixture.host.observers.record("foo2", 2);
        fixture.set_uma_callback("rule2", "foo2", 1, 3);
        fixture.run_until_idle();
        assert_eq!(1, fixture.client.on_initialized_count.get());
        assert_eq!(0, fixture.client.on_trigger_background_trace_count.get());
    }

    #[test]
    fn test_histogram_triggers_same_thread() {
        let fixture = Fixture::new();
        fixture.set_uma_callback("rule2", "foo2", 1, 3);
        fixture.run_until_idle();
        fixture.host.observers.record("foo2", 2);
        fixture.run_until_idle();
        assert_eq!(1, fixture.client.on_initialized_count.get());
        assert_eq!(1, fixture.client.on_trigger_background_trace_count.get());
        assert_eq!(
            "rule2",
            *fixture.client.on_trigger_background_trace_rule_id.borrow()
        );
    }

    #[test]
    fn test_histogram_triggers_cross_thread() {
        let fixture = Fixture::new();
        fixture.set_uma_callback("rule2", "foo2", 1, 3);
        fixture.run_until_idle();
        // The C++ test records from a thread pool task. Here the sample is
        // recorded by a task on the same queue.
        let observers = fixture.host.observers.clone();
        fixture.queue.post(move || observers.record("foo2", 2));
        fixture.run_until_idle();
        assert_eq!(1, fixture.client.on_initialized_count.get());
        assert_eq!(1, fixture.client.on_trigger_background_trace_count.get());
        assert_eq!(
            "rule2",
            *fixture.client.on_trigger_background_trace_rule_id.borrow()
        );
    }
}

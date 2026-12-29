// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/background_tracing/background_tracing_rule.{h,cc}`.
//!
//! A `BackgroundTracingRule` says when a background trace starts. There are four
//! kinds: a named trigger, a histogram sample in a range, a timer, and a
//! repeating interval. Each rule is shared through `Rc`, as the C++ rules are
//! owned by `unique_ptr`. The timers and observers hold `Weak` pointers to the
//! rule, so a dropped rule never runs.
//!
//! The C++ class uses singletons and the current sequence. Here they come from a
//! [`RuleHost`], which the caller passes to [`BackgroundTracingRule::create`].
//! The host supplies the clock and timers, the named triggers, the histogram
//! sample observers, the random numbers and the hash functions.
//!
//! The protocol buffers of perfetto (`TriggerRule`, and the metadata message of
//! the background tracing trace) are not ported. The structs in this file hold
//! the fields that the C++ code reads and writes, and each `has_*` check becomes
//! an `Option`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::services::tracing::public::mojom::background_tracing_agent::{
    BackgroundTracingAgent, BackgroundTracingRule as MojomBackgroundTracingRule,
};
use services_tracing_s1::tracing_agent_observer_manager::{self, AgentObserver};

/// `base::trace_event::kStartupTracingTriggerName`.
pub const STARTUP_TRACING_TRIGGER_NAME: &str = "startup";

/// Identifies a timer that a [`RuleHost`] started, so that it can be cancelled.
pub type TimerId = u64;

/// Identifies a histogram sample observer that a [`RuleHost`] added.
pub type HistogramObserverId = u64;

/// The callback of a histogram sample observer. It gets the event id, the
/// histogram name, its name hash and the sample.
pub type HistogramSampleCallback = Rc<dyn Fn(Option<u64>, &str, u64, i32)>;

/// The callback that a rule calls when it triggers. It gets the rule, and returns
/// true if the trigger started a scenario, or finalized the trace.
pub type RuleTriggeredCallback = Rc<dyn Fn(&BackgroundTracingRule) -> bool>;

/// Stand-in for `perfetto::protos::gen::TriggerRule`, the generated message of
/// the scenario config. Each `Option` is a field with `has_*`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriggerRule {
    pub name: Option<String>,
    /// The probability that a trigger is allowed to happen.
    pub trigger_chance: Option<f64>,
    pub delay_ms: Option<u32>,
    pub activation_delay_ms: Option<u32>,
    pub manual_trigger_name: Option<String>,
    pub histogram: Option<HistogramTrigger>,
    pub repeating_interval: Option<RepeatingIntervalTrigger>,
}

/// Stand-in for the `histogram` message of `TriggerRule`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistogramTrigger {
    pub histogram_name: Option<String>,
    pub min_value: Option<i32>,
    pub max_value: Option<i32>,
}

/// Stand-in for the `repeating_interval` message of `TriggerRule`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepeatingIntervalTrigger {
    pub period_ms: Option<u32>,
    /// A proto2 bool with a default of false, so it has no `has_*`.
    pub randomized: bool,
}

/// `BackgroundTracingRule::MetadataProto::TriggerType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerType {
    #[default]
    TriggerUnspecified,
    MonitorAndDumpWhenTriggerNamed,
    MonitorAndDumpWhenSpecificHistogramAndValue,
}

/// Stand-in for the `histogram_rule` message of the metadata.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistogramRuleMetadata {
    pub histogram_name_hash: Option<u64>,
    pub histogram_min_trigger: Option<i32>,
    pub histogram_max_trigger: Option<i32>,
}

/// Stand-in for `BackgroundTracingMetadata::TriggerRule`, the pbzero message that
/// `GenerateMetadataProto` writes into.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TriggerRuleMetadata {
    pub name_hash: Option<u32>,
    pub trigger_type: Option<TriggerType>,
    pub histogram_rule: Option<HistogramRuleMetadata>,
}

/// `base::trace_event::NamedTriggerManager::Observer`.
pub trait NamedTriggerObserver {
    /// Returns true if the trigger was used by this observer.
    fn on_named_trigger(&self, value: Option<i32>, flow_id: u64) -> bool;
}

/// The services that a rule needs from its process, with the singletons and the
/// sequence of the C++ code.
pub trait RuleHost {
    /// `base::TimeTicks::Now()`.
    fn now(&self) -> TimeTicks;

    /// Runs `task` after `delay` on the current sequence, as a `OneShotTimer`
    /// does. Returns an id for `cancel_timer`.
    fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> TimerId;

    /// Stops a timer that has not run yet. Returns true if it was stopped.
    fn cancel_timer(&self, timer: TimerId) -> bool;

    /// `base::trace_event::GetNextGlobalTraceId()`.
    fn next_global_trace_id(&self) -> u64;

    /// `base::UnguessableToken::Create().ToString()`.
    fn new_unguessable_token_string(&self) -> String;

    /// `base::RandDouble()`, in [0, 1).
    fn rand_double(&self) -> f64;

    /// `base::RandGenerator(range)`, in [0, range). The host returns 0 when
    /// `range` is 0.
    fn rand_generator(&self, range: u64) -> u64;

    /// `base::HashFieldTrialName(name)`. The hash is not ported, as it is a
    /// cryptographic digest, so the host supplies it.
    fn hash_field_trial_name(&self, name: &str) -> u32;

    /// `base::HashMetricName(name)`. The host supplies it, as above.
    fn hash_metric_name(&self, name: &str) -> u64;

    /// `NamedTriggerManager::AddObserver`.
    fn add_named_trigger_observer(&self, name: &str, observer: Weak<dyn NamedTriggerObserver>);

    /// `NamedTriggerManager::RemoveObserver`.
    fn remove_named_trigger_observer(&self, name: &str, observer: &Weak<dyn NamedTriggerObserver>);

    /// `StatisticsRecorder::ScopedHistogramSampleObserver`. The callback gets the
    /// event id, the histogram name, its name hash and the sample. It is removed
    /// with `remove_histogram_sample_observer`.
    fn add_histogram_sample_observer(
        &self,
        histogram_name: &str,
        callback: HistogramSampleCallback,
    ) -> HistogramObserverId;

    /// Ends an observer that `add_histogram_sample_observer` returned.
    fn remove_histogram_sample_observer(&self, observer: HistogramObserverId);
}

/// The kind-specific state of a rule. The C++ subclasses are these variants.
enum RuleKind {
    NamedTrigger { named_event: String },
    Histogram(HistogramKind),
    Timer,
    RepeatingInterval(RepeatingIntervalKind),
}

struct HistogramKind {
    histogram_name: String,
    rule_id: String,
    lower_value: i32,
    upper_value: i32,
    sample_observer: Cell<Option<HistogramObserverId>>,
    agent_observer: RefCell<Option<Rc<dyn AgentObserver>>>,
}

struct RepeatingIntervalKind {
    period: TimeDelta,
    randomized: bool,
    interval_phase: TimeTicks,
    scheduled_fire_time: Cell<TimeTicks>,
    timer: Cell<Option<TimerId>>,
}

/// A rule that starts a background trace when it triggers.
pub struct BackgroundTracingRule {
    host: Rc<dyn RuleHost>,
    self_weak: Weak<BackgroundTracingRule>,
    kind: RuleKind,
    trigger_callback: RefCell<Option<RuleTriggeredCallback>>,
    installed: Cell<bool>,
    trigger_chance: f64,
    delay: Option<TimeDelta>,
    activation_delay: Option<TimeDelta>,
    trigger_timer: Cell<Option<TimerId>>,
    activation_timer: Cell<Option<TimerId>>,
    rule_name: String,
    triggered_value: Cell<Option<i32>>,
    flow_id: Cell<u64>,
    is_startup: bool,
}

/// The fields that `Setup` sets, from the config.
struct Setup {
    trigger_chance: f64,
    delay: Option<TimeDelta>,
    activation_delay: Option<TimeDelta>,
    is_startup: bool,
    rule_name: String,
}

impl BackgroundTracingRule {
    /// The default name of each kind, from the C++ `GetDefaultRuleName`.
    fn default_rule_name(kind: &RuleKind) -> String {
        match kind {
            RuleKind::NamedTrigger { named_event } => named_event.clone(),
            RuleKind::Histogram(histogram) => histogram.histogram_name.clone(),
            RuleKind::Timer => "timer".to_string(),
            RuleKind::RepeatingInterval(_) => "repeating_interval".to_string(),
        }
    }

    /// `BackgroundTracingRule::Setup`.
    fn setup(config: &TriggerRule, kind: &RuleKind) -> Setup {
        let trigger_chance = config.trigger_chance.unwrap_or(1.0);
        let delay = config
            .delay_ms
            .map(|ms| TimeDelta::from_millis(i64::from(ms)));
        let activation_delay = config
            .activation_delay_ms
            .map(|ms| TimeDelta::from_millis(i64::from(ms)));
        let is_startup = config.manual_trigger_name.as_deref()
            == Some(STARTUP_TRACING_TRIGGER_NAME)
            && config.delay_ms.is_none()
            && config.activation_delay_ms.is_none();
        let rule_name = match &config.name {
            Some(name) => name.clone(),
            None => format!(
                "org.chromium.background_tracing.{}",
                Self::default_rule_name(kind)
            ),
        };
        Setup {
            trigger_chance,
            delay,
            activation_delay,
            is_startup,
            rule_name,
        }
    }

    /// The C++ `BackgroundTracingRule::Create`. Returns `None` if the config does
    /// not describe a rule.
    pub fn create(config: &TriggerRule, host: &Rc<dyn RuleHost>) -> Option<Rc<Self>> {
        let kind = if let Some(named_event) = &config.manual_trigger_name {
            RuleKind::NamedTrigger {
                named_event: named_event.clone(),
            }
        } else if let Some(histogram) = &config.histogram {
            Self::histogram_kind(histogram, host.as_ref())?
        } else if let Some(interval) = &config.repeating_interval {
            let period_ms = interval.period_ms?;
            RuleKind::RepeatingInterval(RepeatingIntervalKind {
                period: TimeDelta::from_millis(i64::from(period_ms)),
                randomized: interval.randomized,
                interval_phase: host.now(),
                scheduled_fire_time: Cell::new(TimeTicks::from_origin(TimeDelta::ZERO)),
                timer: Cell::new(None),
            })
        } else if config.delay_ms.is_some() {
            RuleKind::Timer
        } else {
            return None;
        };
        Some(Rc::new_cyclic(|weak| {
            let setup = Self::setup(config, &kind);
            Self {
                host: Rc::clone(host),
                self_weak: weak.clone(),
                kind,
                trigger_callback: RefCell::new(None),
                installed: Cell::new(false),
                trigger_chance: setup.trigger_chance,
                delay: setup.delay,
                activation_delay: setup.activation_delay,
                trigger_timer: Cell::new(None),
                activation_timer: Cell::new(None),
                rule_name: setup.rule_name,
                triggered_value: Cell::new(None),
                flow_id: Cell::new(0),
                is_startup: setup.is_startup,
            }
        }))
    }

    /// The `HistogramRule::Create` checks: a name, and a lower value no larger
    /// than the upper value. The lower value defaults to 0 and the upper to
    /// `i32::MAX`.
    fn histogram_kind(config: &HistogramTrigger, host: &dyn RuleHost) -> Option<RuleKind> {
        let histogram_name = config.histogram_name.as_ref()?;
        let lower_value = config.min_value.unwrap_or(0);
        let upper_value = config.max_value.unwrap_or(i32::MAX);
        if lower_value > upper_value {
            return None;
        }
        Some(RuleKind::Histogram(HistogramKind {
            histogram_name: histogram_name.clone(),
            rule_id: host.new_unguessable_token_string(),
            lower_value,
            upper_value,
            sample_observer: Cell::new(None),
            agent_observer: RefCell::new(None),
        }))
    }

    /// `BackgroundTracingRule::Append`. Creates a rule for each config, in order.
    /// Returns false at the first config that is not a rule. The rules before it
    /// stay in `rules`.
    pub fn append(
        configs: &[TriggerRule],
        host: &Rc<dyn RuleHost>,
        rules: &mut Vec<Rc<Self>>,
    ) -> bool {
        for config in configs {
            let Some(rule) = Self::create(config, host) else {
                return false;
            };
            rules.push(rule);
        }
        true
    }

    /// Starts listening for the trigger. `trigger_callback` runs when the rule
    /// triggers, and the rule is installed until `uninstall`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the rule is already installed.
    pub fn install(self: &Rc<Self>, trigger_callback: RuleTriggeredCallback) {
        debug_assert!(!self.installed());
        self.installed.set(true);
        *self.trigger_callback.borrow_mut() = Some(trigger_callback);

        if let Some(activation_delay) = self.activation_delay {
            let weak = self.self_weak.clone();
            let timer = self.host.post_delayed(
                activation_delay,
                Box::new(move || {
                    if let Some(rule) = weak.upgrade() {
                        rule.do_install();
                    }
                }),
            );
            self.replace_timer(&self.activation_timer, timer);
        } else {
            self.do_install();
        }
    }

    /// Stops listening. The callback is dropped, and no more triggers run it.
    pub fn uninstall(&self) {
        if !self.installed() {
            return;
        }
        self.installed.set(false);
        self.stop_timer(&self.trigger_timer);
        self.stop_timer(&self.activation_timer);
        // Take the callback out, and drop it after the borrow ends, since dropping
        // a callback can run code.
        let callback = self.trigger_callback.borrow_mut().take();
        drop(callback);
        self.do_uninstall();
    }

    /// The C++ `ToProtoForTesting`. The config that gives back this rule.
    pub fn to_proto_for_testing(&self) -> TriggerRule {
        let mut config = TriggerRule::default();
        if self.trigger_chance < 1.0 {
            config.trigger_chance = Some(self.trigger_chance);
        }
        if let Some(delay) = self.delay {
            // C++ narrows the int64 milliseconds to uint32.
            config.delay_ms = Some(delay.in_millis() as u32);
        }
        config.name = Some(self.rule_name.clone());
        match &self.kind {
            RuleKind::NamedTrigger { named_event } => {
                config.manual_trigger_name = Some(named_event.clone());
            }
            RuleKind::Histogram(histogram) => {
                config.histogram = Some(HistogramTrigger {
                    histogram_name: Some(histogram.histogram_name.clone()),
                    min_value: Some(histogram.lower_value),
                    max_value: Some(histogram.upper_value),
                });
            }
            RuleKind::RepeatingInterval(interval) => {
                config.repeating_interval = Some(RepeatingIntervalTrigger {
                    period_ms: Some(interval.period.in_millis() as u32),
                    randomized: interval.randomized,
                });
            }
            RuleKind::Timer => {}
        }
        config
    }

    /// `GenerateMetadataProto`. Writes the trigger type and the hashes into `out`.
    pub fn generate_metadata_proto(&self, out: &mut TriggerRuleMetadata) {
        out.name_hash = Some(self.field_trial_name_hash());
        match &self.kind {
            RuleKind::NamedTrigger { .. } => {
                out.trigger_type = Some(TriggerType::MonitorAndDumpWhenTriggerNamed);
            }
            RuleKind::Histogram(histogram) => {
                out.trigger_type = Some(TriggerType::MonitorAndDumpWhenSpecificHistogramAndValue);
                out.histogram_rule = Some(HistogramRuleMetadata {
                    histogram_name_hash: Some(
                        self.host.hash_metric_name(&histogram.histogram_name),
                    ),
                    histogram_min_trigger: Some(histogram.lower_value),
                    histogram_max_trigger: Some(histogram.upper_value),
                });
            }
            RuleKind::Timer | RuleKind::RepeatingInterval(_) => {
                out.trigger_type = Some(TriggerType::TriggerUnspecified);
            }
        }
    }

    /// The probability that a trigger is allowed to happen.
    pub fn trigger_chance(&self) -> f64 {
        self.trigger_chance
    }

    /// The delay between the trigger and the callback, if any.
    pub fn delay(&self) -> Option<TimeDelta> {
        self.delay
    }

    /// The name of the rule.
    pub fn rule_name(&self) -> &str {
        &self.rule_name
    }

    /// The value that triggered the rule, for a histogram sample.
    pub fn triggered_value(&self) -> Option<i32> {
        self.triggered_value.get()
    }

    /// The flow id of the last trigger.
    pub fn flow_id(&self) -> u64 {
        self.flow_id.get()
    }

    /// Always false. The C++ `is_crash_` is never set in this file.
    pub fn is_crash(&self) -> bool {
        false
    }

    /// True if this is an immediate `kStartupTracingTriggerName` manual trigger
    /// rule. It has no `delay_ms` or `activation_delay_ms`, which would fire later
    /// on the live UI thread rather than during early startup.
    pub fn is_startup(&self) -> bool {
        self.is_startup
    }

    /// The hash of the rule name, `base::HashFieldTrialName(rule_name())`.
    pub fn field_trial_name_hash(&self) -> u32 {
        self.host.hash_field_trial_name(&self.rule_name)
    }

    /// True if the rule is installed.
    pub fn installed(&self) -> bool {
        self.installed.get()
    }

    /// `OnRuleTriggered`. Returns true if the trigger started a scenario or
    /// finalized the trace, as the callback reported. A delayed trigger returns
    /// true at once, and the callback runs later.
    pub fn on_rule_triggered(&self, value: Option<i32>, flow_id: u64) -> bool {
        if !self.installed() {
            return false;
        }
        if self.trigger_chance < 1.0 && self.host.rand_double() > self.trigger_chance {
            return false;
        }

        self.triggered_value.set(value);
        self.flow_id.set(flow_id);

        if let Some(delay) = self.delay {
            let weak = self.self_weak.clone();
            let timer = self.host.post_delayed(
                delay,
                Box::new(move || {
                    if let Some(rule) = weak.upgrade() {
                        // `IgnoreResult`: the result of the callback is dropped.
                        let _ = rule.run_trigger_callback();
                    }
                }),
            );
            self.replace_timer(&self.trigger_timer, timer);
            true
        } else {
            self.run_trigger_callback()
        }
    }

    /// Runs the trigger callback. Takes a clone of it first, so the callback may
    /// uninstall the rule. Returns false when there is no callback.
    fn run_trigger_callback(&self) -> bool {
        let callback = self.trigger_callback.borrow().clone();
        match callback {
            Some(callback) => callback(self),
            None => false,
        }
    }

    /// The `DoInstall` of each kind.
    fn do_install(&self) {
        match &self.kind {
            RuleKind::NamedTrigger { named_event } => {
                self.host
                    .add_named_trigger_observer(named_event, self.observer_weak());
            }
            RuleKind::Histogram(histogram) => {
                let weak = self.self_weak.clone();
                let lower = histogram.lower_value;
                let upper = histogram.upper_value;
                let callback: HistogramSampleCallback =
                    Rc::new(move |event_id, name, name_hash, actual| {
                        if let Some(rule) = weak.upgrade() {
                            rule.on_histogram_changed(
                                lower, upper, event_id, name, name_hash, actual,
                            );
                        }
                    });
                let observer = self
                    .host
                    .add_histogram_sample_observer(&histogram.histogram_name, callback);
                histogram.sample_observer.set(Some(observer));

                self.host
                    .add_named_trigger_observer(&histogram.rule_id, self.observer_weak());

                if let Some(manager) = tracing_agent_observer_manager::get_instance() {
                    if let Some(me) = self.self_weak.upgrade() {
                        let agent: Rc<dyn AgentObserver> = me;
                        *histogram.agent_observer.borrow_mut() = Some(Rc::clone(&agent));
                        manager.add_agent_observer(agent);
                    }
                }
            }
            RuleKind::Timer => {
                self.on_rule_triggered(None, self.host.next_global_trace_id());
            }
            RuleKind::RepeatingInterval(interval) => {
                self.schedule_next_tick(interval);
            }
        }
    }

    /// The `DoUninstall` of each kind.
    fn do_uninstall(&self) {
        match &self.kind {
            RuleKind::NamedTrigger { named_event } => {
                self.host
                    .remove_named_trigger_observer(named_event, &self.observer_weak());
            }
            RuleKind::Histogram(histogram) => {
                if let Some(observer) = histogram.sample_observer.take() {
                    self.host.remove_histogram_sample_observer(observer);
                }
                let agent = histogram.agent_observer.borrow_mut().take();
                if let Some(agent) = agent {
                    if let Some(manager) = tracing_agent_observer_manager::get_instance() {
                        manager.remove_agent_observer(&agent);
                    }
                }
                self.host
                    .remove_named_trigger_observer(&histogram.rule_id, &self.observer_weak());
            }
            RuleKind::Timer => {}
            RuleKind::RepeatingInterval(interval) => {
                self.stop_timer(&interval.timer);
            }
        }
    }

    /// A `Weak` pointer to this rule as a named trigger observer.
    fn observer_weak(&self) -> Weak<dyn NamedTriggerObserver> {
        self.self_weak.clone()
    }

    /// Replaces the timer in `slot`. Stops the old timer first, as `OneShotTimer`
    /// does on `Start`.
    fn replace_timer(&self, slot: &Cell<Option<TimerId>>, timer: TimerId) {
        self.stop_timer(slot);
        slot.set(Some(timer));
    }

    /// Stops the timer in `slot`, if there is one.
    fn stop_timer(&self, slot: &Cell<Option<TimerId>>) {
        if let Some(timer) = slot.take() {
            self.host.cancel_timer(timer);
        }
    }

    /// `HistogramRule::OnHistogramChangedCallback`. A sample outside the range is
    /// ignored. Otherwise the rule triggers with the sample as its value.
    fn on_histogram_changed(
        &self,
        reference_lower_value: i32,
        reference_upper_value: i32,
        event_id: Option<u64>,
        histogram_name: &str,
        _name_hash: u64,
        actual_value: i32,
    ) {
        if let RuleKind::Histogram(histogram) = &self.kind {
            debug_assert_eq!(histogram_name, histogram.histogram_name);
        }
        if reference_lower_value > actual_value || reference_upper_value < actual_value {
            return;
        }
        // `value_or` in C++ evaluates its argument first, so the trace id is taken
        // even when the event has one. The trace event that records the sample is
        // tracing, and it is not written here.
        let fallback_id = self.host.next_global_trace_id();
        let flow_id = event_id.unwrap_or(fallback_id);
        self.on_rule_triggered(Some(actual_value), flow_id);
    }

    /// `RepeatingIntervalRule::ScheduleNextTick`.
    fn schedule_next_tick(&self, interval: &RepeatingIntervalKind) {
        let now = self.host.now();
        // Update the next fire time only if it is in the past.
        if interval.scheduled_fire_time.get() <= now {
            self.update_next_fire_time(interval, now);
        }
        // The timer fires at the scheduled time, or at once if that has passed.
        let delay_us = interval
            .scheduled_fire_time
            .get()
            .since_origin()
            .in_micros()
            .saturating_sub(now.since_origin().in_micros())
            .max(0);
        let delay = TimeDelta::from_micros(delay_us);
        let weak = self.self_weak.clone();
        let timer = self.host.post_delayed(
            delay,
            Box::new(move || {
                if let Some(rule) = weak.upgrade() {
                    rule.on_tick();
                }
            }),
        );
        self.replace_timer(&interval.timer, timer);
    }

    /// `RepeatingIntervalRule::OnTick`.
    fn on_tick(&self) {
        if let RuleKind::RepeatingInterval(interval) = &self.kind {
            self.on_rule_triggered(None, self.host.next_global_trace_id());
            self.schedule_next_tick(interval);
        }
    }

    /// `RepeatingIntervalRule::UpdateNextFireTime`.
    fn update_next_fire_time(&self, interval: &RepeatingIntervalKind, now: TimeTicks) {
        let next_interval_start = self.get_next_interval_start(interval, now);
        let prev_interval_start = ticks_minus(next_interval_start, interval.period);

        // If the previously scheduled fire time is in a past interval, the current
        // interval can still fire. Compute a new fire time for the current interval
        // and keep it if it has not passed. Otherwise move on to the next interval.
        if interval.randomized && interval.scheduled_fire_time.get() < prev_interval_start {
            interval
                .scheduled_fire_time
                .set(self.get_fire_time_for_interval(interval, prev_interval_start));
            if interval.scheduled_fire_time.get() >= now {
                return;
            }
        }
        interval
            .scheduled_fire_time
            .set(self.get_fire_time_for_interval(interval, next_interval_start));
    }

    /// The first interval start after `now`, or the one at `now`, moved on by one
    /// period when it is exactly `now`.
    fn get_next_interval_start(
        &self,
        interval: &RepeatingIntervalKind,
        now: TimeTicks,
    ) -> TimeTicks {
        let next_interval_start =
            snapped_to_next_tick(now, interval.interval_phase, interval.period);
        if next_interval_start == now {
            ticks_plus(next_interval_start, interval.period)
        } else {
            next_interval_start
        }
    }

    /// The fire time in an interval, which is random when the rule is randomized.
    fn get_fire_time_for_interval(
        &self,
        interval: &RepeatingIntervalKind,
        interval_start: TimeTicks,
    ) -> TimeTicks {
        if interval.randomized {
            let range = u64::try_from(interval.period.in_micros()).unwrap_or(0);
            let offset = self.host.rand_generator(range);
            let offset = i64::try_from(offset).unwrap_or(i64::MAX);
            ticks_plus(interval_start, TimeDelta::from_micros(offset))
        } else {
            interval_start
        }
    }
}

/// `TimeTicks + TimeDelta`, on the microsecond count.
fn ticks_plus(ticks: TimeTicks, delta: TimeDelta) -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_micros(
        ticks
            .since_origin()
            .in_micros()
            .saturating_add(delta.in_micros()),
    ))
}

/// `TimeTicks - TimeDelta`, on the microsecond count.
fn ticks_minus(ticks: TimeTicks, delta: TimeDelta) -> TimeTicks {
    TimeTicks::from_origin(TimeDelta::from_micros(
        ticks
            .since_origin()
            .in_micros()
            .saturating_sub(delta.in_micros()),
    ))
}

/// `TimeTicks::SnappedToNextTick(tick_phase, tick_interval)`. The C++ `%` keeps
/// the sign of the dividend, and so does `%` here. A zero interval gives `now`,
/// where C++ would divide by zero.
fn snapped_to_next_tick(
    now: TimeTicks,
    tick_phase: TimeTicks,
    tick_interval: TimeDelta,
) -> TimeTicks {
    let now_us = now.since_origin().in_micros();
    let phase_us = tick_phase.since_origin().in_micros();
    let interval_us = tick_interval.in_micros();
    // |interval_offset| is the offset from |now| to the next multiple of
    // |tick_interval| after |tick_phase|, possibly negative if in the past.
    let mut interval_offset = phase_us
        .saturating_sub(now_us)
        .checked_rem(interval_us)
        .unwrap_or(0);
    // If |now| is exactly on the interval, do not adjust. Otherwise, if
    // |tick_phase| was in the past, adjust forward to the next tick after |now|.
    if interval_offset != 0 && phase_us < now_us {
        interval_offset = interval_offset.saturating_add(interval_us);
    }
    ticks_plus(now, TimeDelta::from_micros(interval_offset))
}

impl Drop for BackgroundTracingRule {
    /// The C++ destructor: `DCHECK(!installed())`.
    fn drop(&mut self) {
        debug_assert!(!self.installed());
    }
}

impl NamedTriggerObserver for BackgroundTracingRule {
    /// `BackgroundTracingRule::OnNamedTrigger`.
    fn on_named_trigger(&self, value: Option<i32>, flow_id: u64) -> bool {
        self.on_rule_triggered(value, flow_id)
    }
}

impl AgentObserver for BackgroundTracingRule {
    /// `HistogramRule::OnAgentAdded`. Other kinds are never added as observers,
    /// so this does nothing for them.
    fn on_agent_added(&self, agent: &dyn BackgroundTracingAgent) {
        if let RuleKind::Histogram(histogram) = &self.kind {
            agent.set_uma_callback(
                MojomBackgroundTracingRule {
                    rule_id: histogram.rule_id.clone(),
                },
                histogram.histogram_name.clone(),
                histogram.lower_value,
                histogram.upper_value,
            );
        }
    }

    /// `HistogramRule::OnAgentRemoved`.
    fn on_agent_removed(&self, agent: &dyn BackgroundTracingAgent) {
        if let RuleKind::Histogram(histogram) = &self.kind {
            agent.clear_uma_callback(MojomBackgroundTracingRule {
                rule_id: histogram.rule_id.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::{TaskId, TaskQueue};
    use chromium_base::time::Clock;
    use chromium_base::token::{Random, TestRandom};
    use std::collections::HashMap;

    /// The test host of the C++ `BackgroundTracingRuleTest`. The clock and the
    /// timers are a mock-time task queue, and the observers are kept here.
    /// The hashes are simple test functions, and the tests do not check them.
    struct TestHost {
        queue: TaskQueue,
        timers: RefCell<HashMap<TimerId, TaskId>>,
        next_timer: Cell<u64>,
        named: RefCell<Vec<(String, Weak<dyn NamedTriggerObserver>)>>,
        histograms: RefCell<Vec<(HistogramObserverId, String, HistogramSampleCallback)>>,
        next_observer: Cell<u64>,
        trace_id: Cell<u64>,
        token: Cell<u64>,
        random: TestRandom,
    }

    impl TestHost {
        fn new() -> Rc<Self> {
            Rc::new(Self {
                queue: TaskQueue::default(),
                timers: RefCell::new(HashMap::new()),
                next_timer: Cell::new(1),
                named: RefCell::new(Vec::new()),
                histograms: RefCell::new(Vec::new()),
                next_observer: Cell::new(1),
                trace_id: Cell::new(0),
                token: Cell::new(0),
                random: TestRandom(Cell::new(0x2545_f491_4f6c_dd1d)),
            })
        }

        /// `EmitNamedTrigger`: the first observer, in registration order, that
        /// uses the trigger ends the search.
        fn emit_named_trigger(&self, name: &str) -> bool {
            let observers: Vec<Weak<dyn NamedTriggerObserver>> = self
                .named
                .borrow()
                .iter()
                .filter(|(registered, _)| registered == name)
                .map(|(_, observer)| observer.clone())
                .collect();
            let flow_id = self.next_global_trace_id();
            observers.into_iter().any(|observer| {
                observer
                    .upgrade()
                    .is_some_and(|observer| observer.on_named_trigger(None, flow_id))
            })
        }

        /// A histogram sample, as `LOCAL_HISTOGRAM_COUNTS` would record it.
        fn record_histogram(&self, name: &str, sample: i32) {
            let callbacks: Vec<_> = self
                .histograms
                .borrow()
                .iter()
                .filter(|(_, observed, _)| observed == name)
                .map(|(_, _, callback)| Rc::clone(callback))
                .collect();
            let hash = self.hash_metric_name(name);
            for callback in callbacks {
                callback(None, name, hash, sample);
            }
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }
    }

    fn fnv1a_32(bytes: &[u8]) -> u32 {
        bytes.iter().fold(0x811c_9dc5u32, |hash, &byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        })
    }

    fn fnv1a_64(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    impl RuleHost for TestHost {
        fn now(&self) -> TimeTicks {
            self.queue.now_ticks()
        }

        fn post_delayed(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> TimerId {
            let id = self.next_timer.get();
            self.next_timer.set(id + 1);
            let task_id = self.queue.post_delayed(delay, task);
            self.timers.borrow_mut().insert(id, task_id);
            id
        }

        fn cancel_timer(&self, timer: TimerId) -> bool {
            let task = self.timers.borrow_mut().remove(&timer);
            task.is_some_and(|task| self.queue.cancel(task))
        }

        fn next_global_trace_id(&self) -> u64 {
            let id = self.trace_id.get() + 1;
            self.trace_id.set(id);
            id
        }

        fn new_unguessable_token_string(&self) -> String {
            let token = self.token.get() + 1;
            self.token.set(token);
            format!("token-{token}")
        }

        fn rand_double(&self) -> f64 {
            self.random.double()
        }

        fn rand_generator(&self, range: u64) -> u64 {
            if range == 0 {
                0
            } else {
                self.random.next_u64() % range
            }
        }

        fn hash_field_trial_name(&self, name: &str) -> u32 {
            fnv1a_32(name.as_bytes())
        }

        fn hash_metric_name(&self, name: &str) -> u64 {
            fnv1a_64(name.as_bytes())
        }

        fn add_named_trigger_observer(&self, name: &str, observer: Weak<dyn NamedTriggerObserver>) {
            self.named.borrow_mut().push((name.to_string(), observer));
        }

        fn remove_named_trigger_observer(
            &self,
            name: &str,
            observer: &Weak<dyn NamedTriggerObserver>,
        ) {
            self.named.borrow_mut().retain(|(registered, existing)| {
                !(registered == name && Weak::ptr_eq(existing, observer))
            });
        }

        fn add_histogram_sample_observer(
            &self,
            histogram_name: &str,
            callback: HistogramSampleCallback,
        ) -> HistogramObserverId {
            let id = self.next_observer.get();
            self.next_observer.set(id + 1);
            self.histograms
                .borrow_mut()
                .push((id, histogram_name.to_string(), callback));
            id
        }

        fn remove_histogram_sample_observer(&self, observer: HistogramObserverId) {
            self.histograms
                .borrow_mut()
                .retain(|(id, _, _)| *id != observer);
        }
    }

    fn host() -> (Rc<TestHost>, Rc<dyn RuleHost>) {
        let test_host = TestHost::new();
        let dyn_host: Rc<dyn RuleHost> = test_host.clone();
        (test_host, dyn_host)
    }

    fn histogram(name: &str, min: Option<i32>, max: Option<i32>) -> HistogramTrigger {
        HistogramTrigger {
            histogram_name: Some(name.to_string()),
            min_value: min,
            max_value: max,
        }
    }

    /// Installs a rule whose callback counts its triggers and returns `result`.
    fn install_counting(rule: &Rc<BackgroundTracingRule>, result: bool) -> Rc<Cell<u32>> {
        let count = Rc::new(Cell::new(0u32));
        let counter = Rc::clone(&count);
        rule.install(Rc::new(move |_rule: &BackgroundTracingRule| {
            counter.set(counter.get() + 1);
            result
        }));
        count
    }

    #[test]
    fn histogram_rule_from_valid_proto() {
        let (_test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            trigger_chance: Some(0.5),
            delay_ms: Some(500),
            histogram: Some(histogram("foo", Some(1), Some(2))),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let result = rule.to_proto_for_testing();
        assert_eq!(result.name.as_deref(), Some("test_rule"));
        assert_eq!(result.trigger_chance, Some(0.5));
        assert_eq!(result.delay_ms, Some(500));
        let histogram = result.histogram.expect("histogram");
        assert_eq!(histogram.histogram_name.as_deref(), Some("foo"));
        assert_eq!(histogram.min_value, Some(1));
        assert_eq!(histogram.max_value, Some(2));
    }

    #[test]
    fn histogram_rule_succeeds_on_lower_reference_value() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            histogram: Some(histogram("foo", Some(1), Some(2))),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let count = install_counting(&rule, true);
        test_host.record_histogram("foo", 1);
        assert_eq!(count.get(), 1);
        rule.uninstall();
    }

    #[test]
    fn histogram_rule_succeeds_on_upper_reference_value() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            histogram: Some(histogram("foo", Some(1), Some(2))),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let count = install_counting(&rule, true);
        test_host.record_histogram("foo", 2);
        assert_eq!(count.get(), 1);
        rule.uninstall();
    }

    #[test]
    fn histogram_rule_succeeds_on_single_enum_value() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            histogram: Some(histogram("foo", Some(1), Some(1))),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let count = install_counting(&rule, true);
        test_host.record_histogram("foo", 1);
        assert_eq!(count.get(), 1);
        rule.uninstall();
    }

    #[test]
    fn histogram_rule_fails_on_lower_histogram_sample() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            histogram: Some(histogram("foo", Some(1), Some(2))),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let count = install_counting(&rule, true);
        test_host.record_histogram("foo", 0);
        // `TestTimeouts::tiny_timeout()` is 100 ms in the C++ test.
        test_host.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(count.get(), 0);
        rule.uninstall();
    }

    #[test]
    fn histogram_rule_fails_on_higher_histogram_sample() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            histogram: Some(histogram("foo", Some(1), Some(2))),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let count = install_counting(&rule, true);
        test_host.record_histogram("foo", 3);
        test_host.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(count.get(), 0);
        rule.uninstall();
    }

    #[test]
    fn named_rule_from_valid_proto() {
        let (_test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            trigger_chance: Some(0.5),
            delay_ms: Some(500),
            manual_trigger_name: Some("test_trigger".into()),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let result = rule.to_proto_for_testing();
        assert_eq!(result.name.as_deref(), Some("test_rule"));
        assert_eq!(result.trigger_chance, Some(0.5));
        assert_eq!(result.delay_ms, Some(500));
        assert_eq!(result.manual_trigger_name.as_deref(), Some("test_trigger"));
    }

    #[test]
    fn rule_from_empty_proto() {
        let (_test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            ..Default::default()
        };
        assert!(BackgroundTracingRule::create(&config, &host).is_none());
    }

    #[test]
    fn timer_rule_from_valid_proto() {
        let (_test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            trigger_chance: Some(0.5),
            delay_ms: Some(500),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let result = rule.to_proto_for_testing();
        assert_eq!(result.name.as_deref(), Some("test_rule"));
        assert_eq!(result.trigger_chance, Some(0.5));
        assert_eq!(result.delay_ms, Some(500));
    }

    #[test]
    fn timer_rule_triggers_after_delay() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            delay_ms: Some(10_000),
            ..Default::default()
        };
        let start = test_host.now();
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let triggered_at = Rc::new(Cell::new(None));
        let clock = Rc::clone(&test_host);
        let recorder = Rc::clone(&triggered_at);
        rule.install(Rc::new(move |_rule: &BackgroundTracingRule| {
            recorder.set(Some(clock.now()));
            true
        }));
        test_host.fast_forward_by(TimeDelta::from_millis(10_000));
        let at = triggered_at.get().expect("the rule triggered");
        assert!(at >= ticks_plus(start, TimeDelta::from_millis(10_000)));
        rule.uninstall();
    }

    #[test]
    fn rule_activates_after_delay() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            manual_trigger_name: Some("test_rule".into()),
            activation_delay_ms: Some(10_000),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let count = install_counting(&rule, true);
        // The rule is not activated yet.
        assert!(!test_host.emit_named_trigger("test_rule"));
        test_host.fast_forward_by(TimeDelta::from_secs(10));
        assert!(test_host.emit_named_trigger("test_rule"));
        assert_eq!(count.get(), 1);
        rule.uninstall();
    }

    fn named_config(name: &str, trigger: &str) -> TriggerRule {
        TriggerRule {
            name: Some(name.into()),
            manual_trigger_name: Some(trigger.into()),
            ..Default::default()
        }
    }

    #[test]
    fn multiple_rules_for_same_trigger_only_first_triggers() {
        let (test_host, host) = host();
        let rule1 = BackgroundTracingRule::create(&named_config("rule1", "test_trigger"), &host)
            .expect("a rule");
        let rule2 = BackgroundTracingRule::create(&named_config("rule2", "test_trigger"), &host)
            .expect("a rule");
        let trigger_count1 = install_counting(&rule1, true);
        let trigger_count2 = install_counting(&rule2, true);
        assert!(test_host.emit_named_trigger("test_trigger"));
        assert_eq!(trigger_count1.get(), 1);
        assert_eq!(trigger_count2.get(), 0);
        rule1.uninstall();
        rule2.uninstall();
    }

    #[test]
    fn multiple_rules_for_same_trigger_first_reject_second_accept() {
        let (test_host, host) = host();
        let rule1 = BackgroundTracingRule::create(&named_config("rule1", "test_trigger"), &host)
            .expect("a rule");
        let rule2 = BackgroundTracingRule::create(&named_config("rule2", "test_trigger"), &host)
            .expect("a rule");
        let trigger_count1 = install_counting(&rule1, false);
        let trigger_count2 = install_counting(&rule2, true);
        assert!(test_host.emit_named_trigger("test_trigger"));
        assert_eq!(trigger_count1.get(), 1);
        assert_eq!(trigger_count2.get(), 1);
        rule1.uninstall();
        rule2.uninstall();
    }

    #[test]
    fn repeating_interval_rule_from_valid_proto() {
        let (_test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            trigger_chance: Some(0.5),
            delay_ms: Some(500),
            repeating_interval: Some(RepeatingIntervalTrigger {
                period_ms: Some(1000),
                randomized: true,
            }),
            ..Default::default()
        };
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let result = rule.to_proto_for_testing();
        assert_eq!(result.name.as_deref(), Some("test_rule"));
        assert_eq!(result.trigger_chance, Some(0.5));
        assert_eq!(result.delay_ms, Some(500));
        let interval = result.repeating_interval.expect("repeating interval");
        assert_eq!(interval.period_ms, Some(1000));
        assert!(interval.randomized);
    }

    #[test]
    fn repeating_interval_rule_triggers_after_delay() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            repeating_interval: Some(RepeatingIntervalTrigger {
                period_ms: Some(2000),
                randomized: false,
            }),
            ..Default::default()
        };
        let start = test_host.now();
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let trigger_times = Rc::new(RefCell::new(Vec::new()));
        let make_callback = |times: Rc<RefCell<Vec<TimeTicks>>>, clock: Rc<TestHost>| {
            Rc::new(move |_rule: &BackgroundTracingRule| {
                times.borrow_mut().push(clock.now());
                true
            }) as RuleTriggeredCallback
        };

        rule.install(make_callback(
            Rc::clone(&trigger_times),
            Rc::clone(&test_host),
        ));
        test_host.fast_forward_by(TimeDelta::from_secs(2)); // Triggers at 2s.
        rule.uninstall();
        test_host.fast_forward_by(TimeDelta::from_secs(1));
        rule.install(make_callback(
            Rc::clone(&trigger_times),
            Rc::clone(&test_host),
        ));
        test_host.fast_forward_by(TimeDelta::from_secs(2)); // Triggers at 4s.
        rule.uninstall();
        test_host.fast_forward_by(TimeDelta::from_secs(2)); // Skips 6s.
        rule.install(make_callback(
            Rc::clone(&trigger_times),
            Rc::clone(&test_host),
        ));
        test_host.fast_forward_by(TimeDelta::from_secs(1)); // Triggers at 8s.

        let expected = vec![
            ticks_plus(start, TimeDelta::from_secs(2)),
            ticks_plus(start, TimeDelta::from_secs(4)),
            ticks_plus(start, TimeDelta::from_secs(8)),
        ];
        assert_eq!(*trigger_times.borrow(), expected);
        rule.uninstall();
    }

    #[test]
    fn repeating_interval_rule_triggers_randomized() {
        let (test_host, host) = host();
        let config = TriggerRule {
            name: Some("test_rule".into()),
            repeating_interval: Some(RepeatingIntervalTrigger {
                period_ms: Some(2000),
                randomized: true,
            }),
            ..Default::default()
        };
        let start = test_host.now();
        let rule = BackgroundTracingRule::create(&config, &host).expect("a rule");
        let trigger_times = Rc::new(RefCell::new(Vec::new()));
        let times = Rc::clone(&trigger_times);
        let clock = Rc::clone(&test_host);
        rule.install(Rc::new(move |_rule: &BackgroundTracingRule| {
            times.borrow_mut().push(clock.now());
            true
        }));
        test_host.fast_forward_by(TimeDelta::from_secs(4)); // Triggers twice.
        let times = trigger_times.borrow();
        assert_eq!(times.len(), 2);
        assert!(times[0] >= start);
        assert!(times[0] < times[1]);
        assert!(times[1] >= ticks_plus(start, TimeDelta::from_secs(2)));
        rule.uninstall();
    }

    #[test]
    fn startup_rule_flag() {
        let (_test_host, host) = host();
        let startup_config = named_config("startup_rule", STARTUP_TRACING_TRIGGER_NAME);
        let startup_rule = BackgroundTracingRule::create(&startup_config, &host);
        let startup_rule = startup_rule.expect("a rule");
        assert!(startup_rule.is_startup());

        let delayed_config = TriggerRule {
            name: Some("delayed_startup_rule".into()),
            manual_trigger_name: Some(STARTUP_TRACING_TRIGGER_NAME.into()),
            delay_ms: Some(1000),
            ..Default::default()
        };
        let delayed_rule = BackgroundTracingRule::create(&delayed_config, &host).expect("a rule");
        assert!(!delayed_rule.is_startup());

        let activation_delayed_config = TriggerRule {
            name: Some("activation_delayed_startup_rule".into()),
            manual_trigger_name: Some(STARTUP_TRACING_TRIGGER_NAME.into()),
            activation_delay_ms: Some(1000),
            ..Default::default()
        };
        let activation_delayed_rule =
            BackgroundTracingRule::create(&activation_delayed_config, &host).expect("a rule");
        assert!(!activation_delayed_rule.is_startup());

        let other_rule = BackgroundTracingRule::create(&named_config("other_rule", "other"), &host)
            .expect("a rule");
        assert!(!other_rule.is_startup());
    }

    #[test]
    fn snapped_to_next_tick_saturates_the_phase_difference() {
        // `TimeDelta` arithmetic saturates in C++. The phase minus now clamps to
        // i64::MIN, which is -808 modulo 1000. The phase is in the past, so the
        // offset moves forward by one interval: 10 + (-808 + 1000) = 202.
        let now = TimeTicks::from_origin(TimeDelta::from_micros(10));
        let phase = TimeTicks::from_origin(TimeDelta::from_micros(i64::MIN + 5));
        let snapped = snapped_to_next_tick(now, phase, TimeDelta::from_micros(1000));
        assert_eq!(snapped, TimeTicks::from_origin(TimeDelta::from_micros(202)));
    }
}

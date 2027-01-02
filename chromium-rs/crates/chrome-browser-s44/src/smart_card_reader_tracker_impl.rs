// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/smart_card/smart_card_reader_tracker_impl.{h,cc}`.
//!
//! The tracker is a state machine: Uninitialized, WaitContext,
//! WaitReadersList, WaitInitialReaderStatus and Tracking. Each state sends
//! one request to the smart card context and moves on when the reply arrives.
//!
//! The `device::mojom` types of the C++ are not in the tree. The types and the
//! two traits below are the calls that this class makes, and they are defined
//! here. A reply of the context reaches the tracker through a callback, as a
//! mojo reply does. The callback is dropped with the state that made the request:
//! each state holds its own callbacks through a `Weak` reference.
//!
//! The C++ `SequencedTaskRunner::DeleteSoon` is a task on the [`TaskQueue`]
//! that the tracker is given. The clock of that queue is the C++
//! `base::Time::Now()`.
//!
//! The `SmartCardContext` is shared through `Rc`: when the last `Rc` goes away
//! the context is released, which is the C++ disconnect of the mojo pipe.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chrome_browser_s27::smart_card_reader_tracker::{
    Observer, ReaderInfo, ReaderObserverList, SmartCardError, SmartCardReaderTracker, StartCallback,
};
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};

/// `device::mojom::SmartCardReaderStateFlags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReaderStateFlags {
    pub unaware: bool,
    pub ignore: bool,
    pub changed: bool,
    pub unknown: bool,
    pub unavailable: bool,
    pub empty: bool,
    pub present: bool,
    pub exclusive: bool,
    pub inuse: bool,
    pub mute: bool,
    pub unpowered: bool,
}

/// `device::mojom::SmartCardReaderStateIn`: a reader the client asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderStateIn {
    pub reader: String,
    pub current_state: ReaderStateFlags,
    pub current_count: u16,
}

/// `device::mojom::SmartCardReaderStateOut`: the state of a reader that the
/// context reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReaderStateOut {
    pub reader: String,
    pub event_state: ReaderStateFlags,
    pub event_count: u16,
    pub answer_to_reset: Vec<u8>,
}

/// `device::mojom::SmartCardStatusChangeResult`.
#[derive(Debug, PartialEq, Eq)]
pub enum StatusChangeResult {
    Error(SmartCardError),
    ReaderStates(Vec<ReaderStateOut>),
}

/// `device::mojom::SmartCardListReadersResult`.
#[derive(Debug, PartialEq, Eq)]
pub enum ListReadersResult {
    Error(SmartCardError),
    Readers(Vec<String>),
}

/// `device::mojom::SmartCardCreateContextResult`.
pub enum CreateContextResult {
    Error(SmartCardError),
    Context(Rc<dyn SmartCardContext>),
}

/// `device::mojom::SmartCardResult`.
#[derive(Debug, PartialEq, Eq)]
pub enum ContextResult {
    Success,
    Error(SmartCardError),
}

/// `device::mojom::SmartCardContext`: the calls that the tracker makes.
pub trait SmartCardContext {
    fn list_readers(&self, callback: Box<dyn FnOnce(ListReadersResult)>);
    fn get_status_change(
        &self,
        timeout: TimeDelta,
        reader_states: Vec<ReaderStateIn>,
        callback: Box<dyn FnOnce(StatusChangeResult)>,
    );
    fn cancel(&self, callback: Box<dyn FnOnce(ContextResult)>);
}

/// `device::mojom::SmartCardContextFactory`: the call that the tracker makes.
pub trait SmartCardContextFactory {
    fn create_context(&self, callback: Box<dyn FnOnce(CreateContextResult)>);
}

/// `SmartCardReaderTrackerImpl`.
pub struct SmartCardReaderTrackerImpl {
    core: Rc<Core>,
}

impl SmartCardReaderTrackerImpl {
    /// `kMinRefreshInterval`: the minimum time between two `Start()` calls that
    /// restart the tracking.
    pub const MIN_REFRESH_INTERVAL: TimeDelta = TimeDelta::from_secs(3);

    /// The constructor. The tracker starts in the Uninitialized state.
    pub fn new(context_factory: Box<dyn SmartCardContextFactory>, queue: TaskQueue) -> Self {
        let core = Rc::new(Core {
            queue,
            observer_list: ReaderObserverList::default(),
            context_factory,
            pending_get_readers_requests: RefCell::new(VecDeque::new()),
            readers: RefCell::new(BTreeMap::new()),
            state: RefCell::new(None),
        });
        let uninitialized = Rc::new(Uninitialized {
            core: Rc::downgrade(&core),
        });
        *core.state.borrow_mut() = Some(uninitialized);
        Self { core }
    }
}

impl SmartCardReaderTracker for SmartCardReaderTrackerImpl {
    fn start(&self, observer: &Rc<dyn Observer>, callback: StartCallback) {
        self.core.observer_list.add_observer_if_missing(observer);
        self.core
            .pending_get_readers_requests
            .borrow_mut()
            .push_back(callback);
        let state = self.core.state.borrow().clone();
        if let Some(state) = state {
            state.start();
        }
    }

    fn stop(&self, observer: &Rc<dyn Observer>) {
        self.core.observer_list.remove_observer(observer);
        if self.core.observer_list.empty() {
            let state = self.core.state.borrow().clone();
            if let Some(state) = state {
                state.stop();
            }
        }
    }
}

/// The tracker's data. The states hold a `Weak` reference to it.
struct Core {
    queue: TaskQueue,
    observer_list: ReaderObserverList,
    context_factory: Box<dyn SmartCardContextFactory>,
    pending_get_readers_requests: RefCell<VecDeque<StartCallback>>,
    /// The known state of smart card readers.
    readers: RefCell<BTreeMap<String, ReaderInfo>>,
    /// The current state.
    state: RefCell<Option<Rc<dyn State>>>,
}

/// `SmartCardReaderTrackerImpl::State`.
trait State {
    /// The name of the state, as the C++ `ToString()` gives it. Only the tests
    /// read it.
    #[cfg(test)]
    fn name_for_test(&self) -> &'static str;
    /// Called when the tracker enters this state.
    fn enter(&self) {}
    /// Called when `Start()` is called while the tracker is in this state.
    fn start(&self) {}
    /// Called when `Stop()` is called while the tracker is in this state.
    fn stop(&self) {}
}

/// `ChangeState`: makes `next` the current state and enters it. The previous
/// state is released later, on the task queue, since it may be the state that
/// called this function.
fn change_state(core: &Rc<Core>, next: Rc<dyn State>) {
    let current = core.state.borrow_mut().replace(Rc::clone(&next));
    next.enter();
    if let Some(current) = current {
        // `DeleteSoon`.
        core.queue.post(move || drop(current));
    }
}

impl Core {
    /// `CanTrack()`.
    fn can_track(&self) -> bool {
        !self.observer_list.empty() && !self.readers.borrow().is_empty()
    }

    /// `AddReader()`. Does not notify the observers, as there is no
    /// `OnReaderAdded`.
    fn add_reader(&self, state_out: &ReaderStateOut) {
        self.readers
            .borrow_mut()
            .entry(state_out.reader.clone())
            .or_insert_with(|| reader_info_from_state_out(state_out));
    }

    /// `AddOrUpdateReader()`.
    fn add_or_update_reader(&self, state_out: &ReaderStateOut) {
        let changed = {
            let mut readers = self.readers.borrow_mut();
            match readers.get_mut(&state_out.reader) {
                None => {
                    drop(readers);
                    self.add_reader(state_out);
                    None
                }
                Some(info) => {
                    if update_info_if_changed(info, state_out) {
                        Some(info.clone())
                    } else {
                        None
                    }
                }
            }
        };
        if let Some(info) = changed {
            self.observer_list.notify_reader_changed(&info);
        }
    }

    /// `RemoveReader()`.
    fn remove_reader(&self, state_out: &ReaderStateOut) {
        let removed = self
            .readers
            .borrow_mut()
            .remove(&state_out.reader)
            .is_some();
        if removed {
            self.observer_list.notify_reader_removed(&state_out.reader);
        }
    }

    /// `GetReadersFromCache()`: the callback gets the readers in name order.
    fn get_readers_from_cache(&self, callback: StartCallback) {
        let reader_list: Vec<ReaderInfo> = self.readers.borrow().values().cloned().collect();
        callback(Some(reader_list));
    }

    /// `UpdateCache()`.
    fn update_cache(&self, reader_states: &[ReaderStateOut]) {
        for reader_state in reader_states {
            if reader_state.event_state.unknown
                || reader_state.event_state.ignore
                || reader_state.event_state.unaware
            {
                self.remove_reader(reader_state);
            } else {
                self.add_or_update_reader(reader_state);
            }
        }
    }

    /// `FulfillRequests()`: answers every pending request from the cache.
    fn fulfill_requests(&self) {
        loop {
            let next = self.pending_get_readers_requests.borrow_mut().pop_front();
            match next {
                Some(callback) => self.get_readers_from_cache(callback),
                None => break,
            }
        }
    }

    /// `FailRequests()`: answers every pending request with no value. The
    /// callbacks run on the task queue. The C++ does not use `error`.
    fn fail_requests(&self, _error: SmartCardError) {
        loop {
            let next = self.pending_get_readers_requests.borrow_mut().pop_front();
            match next {
                Some(callback) => {
                    self.queue.post(move || callback(None));
                }
                None => break,
            }
        }
    }

    /// `WaitReadersList::RemoveAbsentReadersFromTracker()`.
    fn remove_absent_readers_from_tracker(&self, current_readers: &[String]) {
        let current: BTreeSet<&str> = current_readers.iter().map(String::as_str).collect();
        let absent: Vec<String> = self
            .readers
            .borrow()
            .keys()
            .filter(|name| !current.contains(name.as_str()))
            .cloned()
            .collect();
        for reader_name in absent {
            self.readers.borrow_mut().remove(&reader_name);
            self.observer_list.notify_reader_removed(&reader_name);
        }
    }

    /// `WaitReadersList::IdentifyNewReaders()`.
    fn identify_new_readers(&self, current_readers: &[String]) -> Vec<String> {
        let readers = self.readers.borrow();
        current_readers
            .iter()
            .filter(|name| !readers.contains_key(name.as_str()))
            .cloned()
            .collect()
    }
}

/// `CopyIfChanged`.
fn copy_if_changed<T: PartialEq + Clone>(target: &mut T, source: &T) -> bool {
    if target != source {
        *target = source.clone();
        true
    } else {
        false
    }
}

/// `CopyStateFlagsIfChanged`: the flags that a `ReaderInfo` keeps.
fn copy_state_flags_if_changed(info: &mut ReaderInfo, state_flags: &ReaderStateFlags) -> bool {
    let mut changed = false;
    changed |= copy_if_changed(&mut info.unavailable, &state_flags.unavailable);
    changed |= copy_if_changed(&mut info.empty, &state_flags.empty);
    changed |= copy_if_changed(&mut info.present, &state_flags.present);
    changed |= copy_if_changed(&mut info.exclusive, &state_flags.exclusive);
    changed |= copy_if_changed(&mut info.inuse, &state_flags.inuse);
    changed |= copy_if_changed(&mut info.mute, &state_flags.mute);
    changed |= copy_if_changed(&mut info.unpowered, &state_flags.unpowered);
    changed
}

/// `ReaderInfoFromMojoStateOut()`.
fn reader_info_from_state_out(state_out: &ReaderStateOut) -> ReaderInfo {
    let mut info = ReaderInfo {
        name: state_out.reader.clone(),
        ..ReaderInfo::default()
    };
    copy_state_flags_if_changed(&mut info, &state_out.event_state);
    info.event_count = state_out.event_count;
    info.answer_to_reset = state_out.answer_to_reset.clone();
    info
}

/// `UpdateInfoIfChanged()`. Returns whether any field changed.
fn update_info_if_changed(info: &mut ReaderInfo, state_out: &ReaderStateOut) -> bool {
    let mut changed = false;
    changed |= copy_state_flags_if_changed(info, &state_out.event_state);
    changed |= copy_if_changed(&mut info.event_count, &state_out.event_count);
    changed |= copy_if_changed(&mut info.answer_to_reset, &state_out.answer_to_reset);
    changed
}

/// `CurrentStateFlagsFromInfo()`.
fn current_state_flags_from_info(info: &ReaderInfo) -> ReaderStateFlags {
    ReaderStateFlags {
        unavailable: info.unavailable,
        empty: info.empty,
        present: info.present,
        exclusive: info.exclusive,
        inuse: info.inuse,
        mute: info.mute,
        unpowered: info.unpowered,
        ..ReaderStateFlags::default()
    }
}

/// `Uninitialized`.
struct Uninitialized {
    core: Weak<Core>,
}

impl State for Uninitialized {
    #[cfg(test)]
    fn name_for_test(&self) -> &'static str {
        "Uninitialized"
    }

    fn start(&self) {
        if let Some(core) = self.core.upgrade() {
            change_state(&core, WaitContext::new(Rc::downgrade(&core)));
        }
    }
}

/// `WaitContext`: waits for the context factory to create a context.
struct WaitContext {
    me: Weak<WaitContext>,
    core: Weak<Core>,
}

impl WaitContext {
    fn new(core: Weak<Core>) -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            me: me.clone(),
            core,
        })
    }

    fn on_establish_context_done(&self, result: CreateContextResult) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        match result {
            CreateContextResult::Error(error) => {
                core.fail_requests(error);
                core.observer_list.notify_error(error);
                change_state(
                    &core,
                    Rc::new(Uninitialized {
                        core: self.core.clone(),
                    }),
                );
            }
            CreateContextResult::Context(context) => {
                change_state(&core, WaitReadersList::new(self.core.clone(), context));
            }
        }
    }
}

impl State for WaitContext {
    #[cfg(test)]
    fn name_for_test(&self) -> &'static str {
        "WaitContext"
    }

    fn enter(&self) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let me = self.me.clone();
        core.context_factory.create_context(Box::new(move |result| {
            if let Some(me) = me.upgrade() {
                me.on_establish_context_done(result);
            }
        }));
    }
}

/// `WaitReadersList`: asks the context which readers there are.
struct WaitReadersList {
    me: Weak<WaitReadersList>,
    core: Weak<Core>,
    context: Rc<dyn SmartCardContext>,
}

impl WaitReadersList {
    fn new(core: Weak<Core>, context: Rc<dyn SmartCardContext>) -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            me: me.clone(),
            core,
            context,
        })
    }

    fn on_list_readers_done(&self, result: ListReadersResult) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let current_readers = match result {
            ListReadersResult::Error(SmartCardError::NoReadersAvailable) => Vec::new(),
            ListReadersResult::Error(error) => {
                core.fail_requests(error);
                core.observer_list.notify_error(error);
                change_state(
                    &core,
                    Rc::new(Uninitialized {
                        core: self.core.clone(),
                    }),
                );
                return;
            }
            ListReadersResult::Readers(readers) => readers,
        };

        core.remove_absent_readers_from_tracker(&current_readers);
        if current_readers.is_empty() {
            // There are no readers to be tracked.
            core.fulfill_requests();
            change_state(
                &core,
                Rc::new(Uninitialized {
                    core: self.core.clone(),
                }),
            );
            return;
        }

        let new_readers = core.identify_new_readers(&current_readers);
        if new_readers.is_empty() {
            // The known readers and their states are still up to date, so the
            // cache can answer. Go straight to Tracking.
            core.fulfill_requests();
            change_state(
                &core,
                Tracking::new(
                    self.core.clone(),
                    Rc::clone(&self.context),
                    core.queue.now(),
                ),
            );
            return;
        }

        change_state(
            &core,
            WaitInitialReaderStatus::new(self.core.clone(), Rc::clone(&self.context), new_readers),
        );
    }
}

impl State for WaitReadersList {
    #[cfg(test)]
    fn name_for_test(&self) -> &'static str {
        "WaitReadersList"
    }

    fn enter(&self) {
        let me = self.me.clone();
        self.context.list_readers(Box::new(move |result| {
            if let Some(me) = me.upgrade() {
                me.on_list_readers_done(result);
            }
        }));
    }
}

/// `WaitInitialReaderStatus`: asks for the state of the readers that are new.
struct WaitInitialReaderStatus {
    me: Weak<WaitInitialReaderStatus>,
    core: Weak<Core>,
    context: Rc<dyn SmartCardContext>,
    new_readers: Vec<String>,
}

impl WaitInitialReaderStatus {
    fn new(
        core: Weak<Core>,
        context: Rc<dyn SmartCardContext>,
        new_readers: Vec<String>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            me: me.clone(),
            core,
            context,
            new_readers,
        })
    }

    fn on_get_status_change_done(&self, result: StatusChangeResult) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        match result {
            StatusChangeResult::Error(error) => {
                core.fail_requests(SmartCardError::NoService);
                core.observer_list.notify_error(error);
                change_state(
                    &core,
                    Rc::new(Uninitialized {
                        core: self.core.clone(),
                    }),
                );
            }
            StatusChangeResult::ReaderStates(reader_states) => {
                core.update_cache(&reader_states);
                // The cache is now up to date, so it can answer all pending
                // requests.
                core.fulfill_requests();
                if core.can_track() {
                    change_state(
                        &core,
                        Tracking::new(
                            self.core.clone(),
                            Rc::clone(&self.context),
                            core.queue.now(),
                        ),
                    );
                } else {
                    change_state(
                        &core,
                        Rc::new(Uninitialized {
                            core: self.core.clone(),
                        }),
                    );
                }
            }
        }
    }
}

impl State for WaitInitialReaderStatus {
    #[cfg(test)]
    fn name_for_test(&self) -> &'static str {
        "WaitInitialReaderStatus"
    }

    fn enter(&self) {
        if self.core.upgrade().is_none() {
            return;
        }
        let mut reader_states = Vec::new();
        for reader_name in &self.new_readers {
            reader_states.push(ReaderStateIn {
                reader: reader_name.clone(),
                current_state: ReaderStateFlags {
                    unaware: true,
                    ..ReaderStateFlags::default()
                },
                current_count: 0,
            });
        }
        let me = self.me.clone();
        self.context.get_status_change(
            TimeDelta::MAX,
            reader_states,
            Box::new(move |result| {
                if let Some(me) = me.upgrade() {
                    me.on_get_status_change_done(result);
                }
            }),
        );
    }
}

/// `Tracking`: waits for changes of the known readers.
struct Tracking {
    me: Weak<Tracking>,
    core: Weak<Core>,
    context: Rc<dyn SmartCardContext>,
    last_start_time: Time,
    cancelled: Cell<bool>,
}

impl Tracking {
    fn new(core: Weak<Core>, context: Rc<dyn SmartCardContext>, now: Time) -> Rc<Self> {
        Rc::new_cyclic(|me| Self {
            me: me.clone(),
            core,
            context,
            last_start_time: now,
            cancelled: Cell::new(false),
        })
    }

    /// `CancelGetStatusChange()`.
    fn cancel_get_status_change(&self) {
        if !self.cancelled.get() {
            let me = self.me.clone();
            self.context.cancel(Box::new(move |result| {
                if let Some(me) = me.upgrade() {
                    me.on_cancel_done(result);
                }
            }));
            self.cancelled.set(true);
        }
    }

    fn on_get_status_change_done(&self, result: StatusChangeResult) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        match result {
            StatusChangeResult::Error(error) => {
                if error == SmartCardError::Cancelled || error == SmartCardError::Timeout {
                    self.track_changes_or_give_up(&core);
                } else {
                    core.observer_list.notify_error(error);
                    change_state(
                        &core,
                        Rc::new(Uninitialized {
                            core: self.core.clone(),
                        }),
                    );
                }
            }
            StatusChangeResult::ReaderStates(reader_states) => {
                core.update_cache(&reader_states);
                self.track_changes_or_give_up(&core);
            }
        }
    }

    fn on_cancel_done(&self, result: ContextResult) {
        match result {
            // Nothing to do here. `on_get_status_change_done` gets
            // `SmartCardError::Cancelled`.
            ContextResult::Success => {}
            // The cancel has failed, so the cache is the only option.
            ContextResult::Error(_) => {
                if let Some(core) = self.core.upgrade() {
                    core.fulfill_requests();
                }
            }
        }
    }

    fn track_changes_or_give_up(&self, core: &Rc<Core>) {
        if core.can_track() {
            change_state(
                core,
                WaitReadersList::new(self.core.clone(), Rc::clone(&self.context)),
            );
        } else {
            change_state(
                core,
                Rc::new(Uninitialized {
                    core: self.core.clone(),
                }),
            );
        }
    }
}

impl State for Tracking {
    #[cfg(test)]
    fn name_for_test(&self) -> &'static str {
        "Tracking"
    }

    fn enter(&self) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let reader_states: Vec<ReaderStateIn> = core
            .readers
            .borrow()
            .iter()
            .map(|(name, info)| ReaderStateIn {
                reader: name.clone(),
                current_state: current_state_flags_from_info(info),
                current_count: info.event_count,
            })
            .collect();
        // Wait for some time and then expect a timeout from PC/SC. This tells
        // whether the PC/SC backend is still alive.
        let me = self.me.clone();
        self.context.get_status_change(
            TimeDelta::from_minutes(5),
            reader_states,
            Box::new(move |result| {
                if let Some(me) = me.upgrade() {
                    me.on_get_status_change_done(result);
                }
            }),
        );
    }

    fn start(&self) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        let elapsed = core.queue.now() - self.last_start_time;
        if elapsed < SmartCardReaderTrackerImpl::MIN_REFRESH_INTERVAL {
            core.fulfill_requests();
            return;
        }
        self.cancel_get_status_change();
    }

    fn stop(&self) {
        self.cancel_get_status_change();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The results of the `Start()` calls of a test, in order.
    type StartResults = Rc<RefCell<Vec<Option<Vec<ReaderInfo>>>>>;

    /// A `GetStatusChange()` call that has not been answered yet.
    struct StatusChangeCall {
        timeout: TimeDelta,
        reader_states: Vec<ReaderStateIn>,
        callback: Box<dyn FnOnce(StatusChangeResult)>,
    }

    /// The calls to the fake that wait for an answer, and the number of
    /// contexts that were disconnected (`ContextDisconnected()` in C++).
    #[derive(Default)]
    struct Script {
        create_context: VecDeque<Box<dyn FnOnce(CreateContextResult)>>,
        list_readers: VecDeque<Box<dyn FnOnce(ListReadersResult)>>,
        get_status_change: VecDeque<StatusChangeCall>,
        cancel: VecDeque<Box<dyn FnOnce(ContextResult)>>,
        contexts_disconnected: u32,
    }

    /// `MockSmartCardContextFactory`: the calls are kept until a test answers
    /// them.
    struct FakeFactory(Rc<RefCell<Script>>);

    impl SmartCardContextFactory for FakeFactory {
        fn create_context(&self, callback: Box<dyn FnOnce(CreateContextResult)>) {
            self.0.borrow_mut().create_context.push_back(callback);
        }
    }

    /// `device::mojom::SmartCardContext` of the fake.
    struct FakeContext(Rc<RefCell<Script>>);

    impl SmartCardContext for FakeContext {
        fn list_readers(&self, callback: Box<dyn FnOnce(ListReadersResult)>) {
            self.0.borrow_mut().list_readers.push_back(callback);
        }

        fn get_status_change(
            &self,
            timeout: TimeDelta,
            reader_states: Vec<ReaderStateIn>,
            callback: Box<dyn FnOnce(StatusChangeResult)>,
        ) {
            self.0
                .borrow_mut()
                .get_status_change
                .push_back(StatusChangeCall {
                    timeout,
                    reader_states,
                    callback,
                });
        }

        fn cancel(&self, callback: Box<dyn FnOnce(ContextResult)>) {
            self.0.borrow_mut().cancel.push_back(callback);
        }
    }

    impl Drop for FakeContext {
        fn drop(&mut self) {
            self.0.borrow_mut().contexts_disconnected += 1;
        }
    }

    /// `MockTrackerObserver`: records the calls in order.
    #[derive(Default)]
    struct MockObserver {
        events: RefCell<Vec<Event>>,
    }

    #[derive(Debug, PartialEq)]
    enum Event {
        Removed(String),
        Changed(ReaderInfo),
        Error(SmartCardError),
    }

    impl Observer for MockObserver {
        fn on_reader_removed(&self, reader_name: &str) {
            self.events
                .borrow_mut()
                .push(Event::Removed(reader_name.to_string()));
        }

        fn on_reader_changed(&self, reader_info: &ReaderInfo) {
            self.events
                .borrow_mut()
                .push(Event::Changed(reader_info.clone()));
        }

        fn on_error(&self, error: SmartCardError) {
            self.events.borrow_mut().push(Event::Error(error));
        }
    }

    #[derive(Clone, Copy)]
    enum ReaderState {
        Empty,
        InUse,
        Unknown,
    }

    #[derive(Clone, Copy)]
    enum ReaderInfoState {
        Empty,
        InUse,
    }

    fn unaware_flags() -> ReaderStateFlags {
        ReaderStateFlags {
            unaware: true,
            ..ReaderStateFlags::default()
        }
    }

    fn empty_flags() -> ReaderStateFlags {
        ReaderStateFlags {
            empty: true,
            ..ReaderStateFlags::default()
        }
    }

    fn in_use_flags() -> ReaderStateFlags {
        ReaderStateFlags {
            present: true,
            inuse: true,
            ..ReaderStateFlags::default()
        }
    }

    fn create_state_out(
        name: &str,
        state: ReaderState,
        changed: bool,
        event_count: u16,
        atr: Vec<u8>,
    ) -> ReaderStateOut {
        let mut event_state = match state {
            ReaderState::Empty => empty_flags(),
            ReaderState::InUse => in_use_flags(),
            ReaderState::Unknown => ReaderStateFlags {
                unknown: true,
                ..ReaderStateFlags::default()
            },
        };
        event_state.changed = changed;
        ReaderStateOut {
            reader: name.to_string(),
            event_state,
            event_count,
            answer_to_reset: atr,
        }
    }

    fn create_reader_info(
        name: &str,
        state: ReaderInfoState,
        event_count: u16,
        atr: Vec<u8>,
    ) -> ReaderInfo {
        let mut info = ReaderInfo {
            name: name.to_string(),
            event_count,
            answer_to_reset: atr,
            ..ReaderInfo::default()
        };
        match state {
            ReaderInfoState::Empty => info.empty = true,
            ReaderInfoState::InUse => {
                info.present = true;
                info.inuse = true;
            }
        }
        info
    }

    fn unaware_state_in(name: &str) -> ReaderStateIn {
        ReaderStateIn {
            reader: name.to_string(),
            current_state: unaware_flags(),
            current_count: 0,
        }
    }

    fn state_in(name: &str, flags: ReaderStateFlags, count: u16) -> ReaderStateIn {
        ReaderStateIn {
            reader: name.to_string(),
            current_state: flags,
            current_count: count,
        }
    }

    fn reader_a_and_b_initial() -> Vec<ReaderStateOut> {
        vec![
            create_state_out("Reader A", ReaderState::Empty, false, 0, vec![]),
            create_state_out("Reader B", ReaderState::InUse, false, 1, vec![1, 2, 3, 4]),
        ]
    }

    /// The fixture: a tracker with a fake context factory and a mock clock.
    struct Fixture {
        queue: TaskQueue,
        script: Rc<RefCell<Script>>,
        tracker: SmartCardReaderTrackerImpl,
        observer: Rc<MockObserver>,
        dyn_observer: Rc<dyn Observer>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let script = Rc::new(RefCell::new(Script::default()));
            let tracker = SmartCardReaderTrackerImpl::new(
                Box::new(FakeFactory(Rc::clone(&script))),
                queue.clone(),
            );
            let observer = Rc::new(MockObserver::default());
            let dyn_observer: Rc<dyn Observer> = observer.clone();
            Self {
                queue,
                script,
                tracker,
                observer,
                dyn_observer,
            }
        }

        /// `tracker_.Start(&observer_, ...)`.
        fn start(&self) -> StartResults {
            let results: StartResults = Rc::new(RefCell::new(Vec::new()));
            let sink = Rc::clone(&results);
            self.tracker.start(
                &self.dyn_observer,
                Box::new(move |readers| sink.borrow_mut().push(readers)),
            );
            results
        }

        /// `tracker_.Stop(&observer_)`.
        fn stop(&self) {
            self.tracker.stop(&self.dyn_observer);
        }

        /// Runs the pending tasks, such as the `DeleteSoon` of the old states.
        fn run(&self) {
            self.queue.run_until_idle();
        }

        fn fake_context(&self) -> Rc<dyn SmartCardContext> {
            Rc::new(FakeContext(Rc::clone(&self.script)))
        }

        fn pending_create_context(&self) -> Box<dyn FnOnce(CreateContextResult)> {
            let mut script = self.script.borrow_mut();
            assert_eq!(script.create_context.len(), 1);
            script.create_context.pop_front().expect("create_context")
        }

        fn pending_list_readers(&self) -> Box<dyn FnOnce(ListReadersResult)> {
            let mut script = self.script.borrow_mut();
            assert_eq!(script.list_readers.len(), 1);
            script.list_readers.pop_front().expect("list_readers")
        }

        fn pending_get_status_change(&self) -> StatusChangeCall {
            let mut script = self.script.borrow_mut();
            assert_eq!(script.get_status_change.len(), 1);
            script
                .get_status_change
                .pop_front()
                .expect("get_status_change")
        }

        fn pending_cancel(&self) -> Box<dyn FnOnce(ContextResult)> {
            let mut script = self.script.borrow_mut();
            assert_eq!(script.cancel.len(), 1);
            script.cancel.pop_front().expect("cancel")
        }

        fn no_pending_get_status_change(&self) {
            assert!(self.script.borrow().get_status_change.is_empty());
        }

        fn contexts_disconnected(&self) -> u32 {
            self.script.borrow().contexts_disconnected
        }

        /// The name of the current state.
        fn state_name(&self) -> &'static str {
            self.tracker
                .core
                .state
                .borrow()
                .as_ref()
                .map_or("", |state| state.name_for_test())
        }

        fn events(&self) -> Vec<Event> {
            std::mem::take(&mut *self.observer.events.borrow_mut())
        }

        /// Answers `CreateContext()` with a context and `ListReaders()` with
        /// `readers`, and then the first `GetStatusChange()` (in the
        /// initialization) with `reader_states`.
        fn answer_initialization(&self, readers: &[&str], reader_states: Vec<ReaderStateOut>) {
            (self.pending_create_context())(CreateContextResult::Context(self.fake_context()));
            (self.pending_list_readers())(ListReadersResult::Readers(
                readers.iter().map(|r| r.to_string()).collect(),
            ));
            let call = self.pending_get_status_change();
            assert_eq!(call.timeout, TimeDelta::MAX);
            (call.callback)(StatusChangeResult::ReaderStates(reader_states));
        }
    }

    /// `MockSmartCardContextFactory` is a `StrictMock`: a call that the test
    /// did not expect fails it. Here a call that is still waiting for its
    /// answer at the end of a test is such a call.
    impl Drop for Fixture {
        fn drop(&mut self) {
            if std::thread::panicking() {
                return;
            }
            let script = self.script.borrow();
            assert!(script.create_context.is_empty(), "unanswered CreateContext");
            assert!(script.list_readers.is_empty(), "unanswered ListReaders");
            assert!(
                script.get_status_change.is_empty(),
                "unanswered GetStatusChange"
            );
            assert!(script.cancel.is_empty(), "unanswered Cancel");
        }
    }

    fn info_list(results: &StartResults, index: usize) -> Option<Vec<ReaderInfo>> {
        results.borrow()[index].clone()
    }

    #[test]
    fn states_follow_the_flow() {
        let f = Fixture::new();
        assert_eq!(f.state_name(), "Uninitialized");
        let results = f.start();
        assert_eq!(f.state_name(), "WaitContext");
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        assert_eq!(f.state_name(), "WaitReadersList");
        (f.pending_list_readers())(ListReadersResult::Readers(vec!["Reader A".to_string()]));
        assert_eq!(f.state_name(), "WaitInitialReaderStatus");
        let call = f.pending_get_status_change();
        (call.callback)(StatusChangeResult::ReaderStates(vec![create_state_out(
            "Reader A",
            ReaderState::Empty,
            false,
            0,
            vec![],
        )]));
        f.run();
        assert_eq!(f.state_name(), "Tracking");
        assert_eq!(info_list(&results, 0).map(|v| v.len()), Some(1));
        // Stopping the last observer cancels the request and drops the state.
        let tracking = f.pending_get_status_change();
        f.stop();
        (f.pending_cancel())(ContextResult::Success);
        (tracking.callback)(StatusChangeResult::Error(SmartCardError::Cancelled));
        f.run();
        assert_eq!(f.state_name(), "Uninitialized");
    }

    #[test]
    fn create_context_error() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Error(SmartCardError::NoService));
        f.run();
        // This is treated as an error, no value should appear.
        assert_eq!(*results.borrow(), vec![None]);
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
    }

    #[test]
    fn list_readers_error() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        (f.pending_list_readers())(ListReadersResult::Error(SmartCardError::InternalError));
        f.run();
        // This is treated as an error, no value should appear.
        assert_eq!(*results.borrow(), vec![None]);
        assert_eq!(
            f.events(),
            vec![Event::Error(SmartCardError::InternalError)]
        );
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn get_status_change_error_in_wait_initial_reader_status() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        (f.pending_list_readers())(ListReadersResult::Readers(vec!["Reader A".to_string()]));
        let call = f.pending_get_status_change();
        assert_eq!(call.timeout, TimeDelta::MAX);
        assert_eq!(call.reader_states, vec![unaware_state_in("Reader A")]);
        (call.callback)(StatusChangeResult::Error(SmartCardError::NoService));
        f.run();
        // This is treated as an error, no value should appear.
        assert_eq!(*results.borrow(), vec![None]);
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn no_readers() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        (f.pending_list_readers())(ListReadersResult::Error(SmartCardError::NoReadersAvailable));
        f.run();
        // This is not treated as an error, should yield empty list.
        assert_eq!(info_list(&results, 0), Some(vec![]));
        assert!(f.events().is_empty());
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn reader_changed() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        // Request what readers are currently available.
        (f.pending_list_readers())(ListReadersResult::Readers(vec![
            "Reader A".to_string(),
            "Reader B".to_string(),
        ]));
        // Request the state of each of those readers.
        let call = f.pending_get_status_change();
        assert_eq!(call.timeout, TimeDelta::MAX);
        assert_eq!(
            call.reader_states,
            vec![unaware_state_in("Reader A"), unaware_state_in("Reader B")]
        );
        (call.callback)(StatusChangeResult::ReaderStates(reader_a_and_b_initial()));
        f.run();
        assert_eq!(
            info_list(&results, 0),
            Some(vec![
                create_reader_info("Reader A", ReaderInfoState::Empty, 0, vec![]),
                create_reader_info("Reader B", ReaderInfoState::InUse, 1, vec![1, 2, 3, 4]),
            ])
        );

        // Request to be notified of state changes on those readers.
        // The context reports that "Reader B" has changed (card was removed,
        // thus it's now empty).
        let call = f.pending_get_status_change();
        assert_eq!(call.timeout, TimeDelta::from_minutes(5));
        assert_eq!(
            call.reader_states,
            vec![
                state_in("Reader A", empty_flags(), 0),
                state_in("Reader B", in_use_flags(), 1),
            ]
        );
        (call.callback)(StatusChangeResult::ReaderStates(vec![
            create_state_out("Reader A", ReaderState::Empty, false, 0, vec![]),
            create_state_out("Reader B", ReaderState::Empty, true, 2, vec![]),
        ]));
        f.run();
        assert_eq!(
            f.events(),
            vec![Event::Changed(create_reader_info(
                "Reader B",
                ReaderInfoState::Empty,
                2,
                vec![]
            ))]
        );

        // Now rinse and repeat. Still the same readers.
        (f.pending_list_readers())(ListReadersResult::Readers(vec![
            "Reader A".to_string(),
            "Reader B".to_string(),
        ]));
        // Since ListReaders did not return any reader unknown to the tracker,
        // it will now skip to waiting to be notified on any changes. Reader B
        // is now empty, with count 2.
        let call = f.pending_get_status_change();
        assert_eq!(
            call.reader_states,
            vec![
                state_in("Reader A", empty_flags(), 0),
                state_in("Reader B", empty_flags(), 2),
            ]
        );
        // Give an error, which will cause the tracker to go back into
        // Uninitialized state, making no further queries. Letting us end this
        // test.
        (call.callback)(StatusChangeResult::Error(SmartCardError::NoService));
        f.run();
        // The error is reported, and the context is dropped.
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
        assert_eq!(f.contexts_disconnected(), 1);
        assert_eq!(results.borrow().len(), 1);
    }

    #[test]
    fn dont_restart() {
        let f = Fixture::new();
        let results = f.start();
        f.answer_initialization(&["Reader A", "Reader B"], reader_a_and_b_initial());
        f.run();
        let expected = Some(vec![
            create_reader_info("Reader A", ReaderInfoState::Empty, 0, vec![]),
            create_reader_info("Reader B", ReaderInfoState::InUse, 1, vec![1, 2, 3, 4]),
        ]);
        assert_eq!(info_list(&results, 0), expected);

        // Wait until the tracker is in the Tracking state, waiting for the
        // GetStatusChange() call result.
        let tracking = f.pending_get_status_change();
        assert_eq!(
            tracking.reader_states,
            vec![
                state_in("Reader A", empty_flags(), 0),
                state_in("Reader B", in_use_flags(), 1),
            ]
        );

        // The second start() call seemingly without progress in time. It will
        // just fulfill the request from the cache without restarting tracking.
        let second = f.start();
        assert_eq!(info_list(&second, 0), expected);
        f.no_pending_get_status_change();

        // End the test by simulating an error on the outstanding
        // GetStatusChange.
        (tracking.callback)(StatusChangeResult::Error(SmartCardError::NoService));
        f.run();
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn restart() {
        let f = Fixture::new();
        let results = f.start();
        f.answer_initialization(&["Reader A", "Reader B"], reader_a_and_b_initial());
        f.run();
        assert_eq!(info_list(&results, 0).map(|v| v.len()), Some(2));

        // Wait until the tracker is in the Tracking state.
        let tracking = f.pending_get_status_change();

        f.queue
            .fast_forward_by(SmartCardReaderTrackerImpl::MIN_REFRESH_INTERVAL);
        // The second start() call at t0 + kMinRefreshInterval. It makes the
        // tracker cancel the outstanding GetStatusChange() request and restart
        // from the ListReaders() call.
        let second = f.start();
        (f.pending_cancel())(ContextResult::Success);
        // The ongoing GetStatusChange() PC/SC call was correspondingly
        // canceled.
        (tracking.callback)(StatusChangeResult::Error(SmartCardError::Cancelled));

        // Now rinse and repeat. Still the same readers.
        (f.pending_list_readers())(ListReadersResult::Readers(vec![
            "Reader A".to_string(),
            "Reader B".to_string(),
        ]));
        // The second start() call is fulfilled from the cache.
        assert_eq!(
            info_list(&second, 0),
            Some(vec![
                create_reader_info("Reader A", ReaderInfoState::Empty, 0, vec![]),
                create_reader_info("Reader B", ReaderInfoState::InUse, 1, vec![1, 2, 3, 4]),
            ])
        );
        let call = f.pending_get_status_change();
        assert_eq!(
            call.reader_states,
            vec![
                state_in("Reader A", empty_flags(), 0),
                state_in("Reader B", in_use_flags(), 1),
            ]
        );
        // Give an error, which will cause the tracker to go back into
        // Uninitialized state, making no further queries.
        (call.callback)(StatusChangeResult::Error(SmartCardError::NoService));
        f.run();
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn stop_when_tracking() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        (f.pending_list_readers())(ListReadersResult::Readers(vec!["Reader A".to_string()]));
        let call = f.pending_get_status_change();
        (call.callback)(StatusChangeResult::ReaderStates(vec![create_state_out(
            "Reader A",
            ReaderState::Empty,
            false,
            0,
            vec![],
        )]));
        f.run();
        assert_eq!(info_list(&results, 0).map(|v| v.len()), Some(1));

        // Wait until the tracker is in Tracking state, with an outstanding
        // GetStatusChange request.
        let tracking = f.pending_get_status_change();
        // When tracker.Stop() is called, the tracker should cancel the
        // outstanding GetStatusChange() request.
        f.stop();
        (f.pending_cancel())(ContextResult::Success);
        (tracking.callback)(StatusChangeResult::Error(SmartCardError::Cancelled));
        // The tracker drops its smart card context as it no longer tracks
        // readers.
        f.run();
        assert!(f.events().is_empty());
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn reader_removed() {
        let f = Fixture::new();
        let results = f.start();
        (f.pending_create_context())(CreateContextResult::Context(f.fake_context()));
        (f.pending_list_readers())(ListReadersResult::Readers(vec!["Reader A".to_string()]));
        let call = f.pending_get_status_change();
        (call.callback)(StatusChangeResult::ReaderStates(vec![create_state_out(
            "Reader A",
            ReaderState::Empty,
            false,
            0,
            vec![],
        )]));
        f.run();
        assert_eq!(info_list(&results, 0).map(|v| v.len()), Some(1));

        // Reader A has been removed. It's now unknown.
        let call = f.pending_get_status_change();
        (call.callback)(StatusChangeResult::ReaderStates(vec![create_state_out(
            "Reader A",
            ReaderState::Unknown,
            true,
            0,
            vec![],
        )]));
        f.run();
        // Tracker notifies observers about this removal. As there are no
        // readers left, it stops on its own and drops its smart card context.
        assert_eq!(f.events(), vec![Event::Removed("Reader A".to_string())]);
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn get_status_change_timeout_in_tracking() {
        let f = Fixture::new();
        let results = f.start();
        f.answer_initialization(
            &["Reader A"],
            vec![create_state_out(
                "Reader A",
                ReaderState::Empty,
                false,
                0,
                vec![],
            )],
        );
        f.run();
        assert_eq!(info_list(&results, 0).map(|v| v.len()), Some(1));

        // In Tracking state, GetStatusChange times out.
        let call = f.pending_get_status_change();
        (call.callback)(StatusChangeResult::Error(SmartCardError::Timeout));
        // After the timeout, the tracker tries to ListReaders again. This time
        // we return an error to end the test.
        (f.pending_list_readers())(ListReadersResult::Error(SmartCardError::NoService));
        f.run();
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
        assert_eq!(f.contexts_disconnected(), 1);
    }

    #[test]
    fn cancel_failed_in_tracking() {
        let f = Fixture::new();
        let results = f.start();
        f.answer_initialization(
            &["Reader A"],
            vec![create_state_out(
                "Reader A",
                ReaderState::Empty,
                false,
                0,
                vec![],
            )],
        );
        f.run();
        let expected = Some(vec![create_reader_info(
            "Reader A",
            ReaderInfoState::Empty,
            0,
            vec![],
        )]);
        assert_eq!(info_list(&results, 0), expected);

        // Tracking state.
        let tracking = f.pending_get_status_change();
        f.queue
            .fast_forward_by(SmartCardReaderTrackerImpl::MIN_REFRESH_INTERVAL);
        let second = f.start();
        // The cancel fails.
        (f.pending_cancel())(ContextResult::Error(SmartCardError::InternalError));
        f.run();
        // Should be fulfilled from the cache.
        assert_eq!(info_list(&second, 0), expected);
        // End the test by forcing an error.
        (tracking.callback)(StatusChangeResult::Error(SmartCardError::NoService));
        f.run();
        assert_eq!(f.events(), vec![Event::Error(SmartCardError::NoService)]);
        assert_eq!(f.contexts_disconnected(), 1);
    }
}

// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/delegating_ukm_recorder.h` and `.cc`.
//!
//! The recorder forwards each call to a set of other recorders. A delegate
//! that was added on the current sequence is called at once. Any other
//! delegate gets the call as a task on its own sequence, through the trait
//! [`SequencedTaskRunner`].
//!
//! Differences from the C++:
//!
//! - `AddDelegate` takes the task runner of the delegate. The C++ takes
//!   `SequencedTaskRunner::GetCurrentDefault()`, which has no counterpart here.
//! - The C++ holds a lock while it calls the delegates. Here the delegates are
//!   copied out of the table first, and then called with no borrow held. A
//!   delegate may therefore call back into the recorder, which the C++ does not
//!   allow.
//! - `DelegatingUkmRecorder::Get()` returns one recorder per thread. The
//!   recorders are `Rc`-based, so they cannot be shared between threads.
//! - `DLOG(FATAL)` is `debug_assert!`, which keeps the release behaviour of
//!   returning without an effect.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use services_metrics_s1::ukm_source_id::{get_source_id_type, SourceId, Type};
use services_network_s8::metrics::public::cpp::ukm_recorder::{AppType, Observer, UkmRecorder};
use services_tracing_s4::ukm_source::NavigationData;
use url_s2::gurl::GURL;

pub use crate::sequenced_task_runner::SequencedTaskRunner;

/// `DelegatingUkmRecorder::Delegate`: one recorder, and the sequence it lives on.
#[derive(Clone)]
struct Delegate {
    task_runner: Rc<dyn SequencedTaskRunner>,
    ptr: Weak<dyn UkmRecorder>,
}

impl Delegate {
    /// Runs `call` on the recorder now if this is its sequence, and posts it
    /// otherwise. The call is skipped when the recorder is gone.
    fn dispatch<F>(&self, call: F)
    where
        F: FnOnce(&dyn UkmRecorder) + 'static,
    {
        let ptr = self.ptr.clone();
        if self.task_runner.runs_tasks_in_current_sequence() {
            if let Some(recorder) = ptr.upgrade() {
                call(&*recorder);
            }
            return;
        }
        self.task_runner.post_task(Box::new(move || {
            if let Some(recorder) = ptr.upgrade() {
                call(&*recorder);
            }
        }));
    }

    fn update_source_url(&self, source_id: SourceId, url: GURL) {
        self.dispatch(move |recorder| recorder.update_source_url(source_id, &url));
    }

    fn update_app_url(&self, source_id: SourceId, url: GURL, app_type: AppType) {
        self.dispatch(move |recorder| recorder.update_app_url(source_id, &url, app_type));
    }

    fn record_navigation(&self, source_id: SourceId, navigation_data: NavigationData) {
        self.dispatch(move |recorder| recorder.record_navigation(source_id, &navigation_data));
    }

    fn add_entry(&self, entry: Box<UkmEntry>) {
        self.dispatch(move |recorder| recorder.add_entry(entry));
    }

    fn record_web_dx_features(
        &self,
        source_id: SourceId,
        features: BTreeSet<i32>,
        max_feature_value: usize,
    ) {
        self.dispatch(move |recorder| {
            recorder.record_web_dx_features(source_id, &features, max_feature_value);
        });
    }

    fn mark_source_for_deletion(&self, source_id: SourceId) {
        self.dispatch(move |recorder| recorder.mark_source_for_deletion(source_id));
    }
}

/// The address of a recorder, which identifies it in the delegate table. The C++
/// uses the `UkmRecorder*` as the key.
fn recorder_key<T: ?Sized>(recorder: *const T) -> usize {
    recorder as *const () as usize
}

/// `ukm::DelegatingUkmRecorder`: an `UkmRecorder` that forwards its calls to
/// the recorders that were added to it.
pub struct DelegatingUkmRecorder {
    observers: ObserverList<dyn Observer>,
    // The key is the address of the recorder. Only the first delegate with a
    // key is kept, as `std::unordered_map::insert` does.
    delegates: RefCell<BTreeMap<usize, Delegate>>,
}

thread_local! {
    static INSTANCE: Rc<DelegatingUkmRecorder> = Rc::new(DelegatingUkmRecorder::new());
}

impl DelegatingUkmRecorder {
    /// The `DelegatingUkmRecorder()` constructor.
    pub fn new() -> Self {
        Self {
            observers: ObserverList::default(),
            delegates: RefCell::new(BTreeMap::new()),
        }
    }

    /// `DelegatingUkmRecorder::Get()`: the instance of this thread.
    pub fn get() -> Rc<DelegatingUkmRecorder> {
        INSTANCE.with(Rc::clone)
    }

    /// `AddDelegate`: adds a recorder that the calls are forwarded to. The
    /// caller removes it, with [`Self::remove_delegate`], before it is dropped.
    pub fn add_delegate(
        &self,
        delegate: Weak<dyn UkmRecorder>,
        task_runner: Rc<dyn SequencedTaskRunner>,
    ) {
        let key = recorder_key(delegate.as_ptr());
        self.delegates.borrow_mut().entry(key).or_insert(Delegate {
            task_runner,
            ptr: delegate,
        });
    }

    /// `RemoveDelegate`. The recorder is only used as a key.
    pub fn remove_delegate(&self, delegate: &dyn UkmRecorder) {
        let key = recorder_key(delegate as *const dyn UkmRecorder);
        self.delegates.borrow_mut().remove(&key);
    }

    /// The delegates at this moment, copied so that no borrow is held while
    /// they run.
    fn snapshot(&self) -> Vec<Delegate> {
        self.delegates.borrow().values().cloned().collect()
    }

    /// The number of delegates.
    pub fn delegate_count(&self) -> usize {
        self.delegates.borrow().len()
    }
}

impl Default for DelegatingUkmRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl UkmRecorder for DelegatingUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn update_source_url(&self, source_id: SourceId, url: &GURL) {
        if matches!(
            get_source_id_type(source_id),
            Type::NavigationId | Type::AppId
        ) {
            debug_assert!(
                false,
                "UpdateSourceURL invoked for NAVIGATION_ID or APP_ID SourceId"
            );
            return;
        }
        for delegate in self.snapshot() {
            delegate.update_source_url(source_id, url.clone());
        }
    }

    fn record_navigation(&self, source_id: SourceId, navigation_data: &NavigationData) {
        if get_source_id_type(source_id) != Type::NavigationId {
            debug_assert!(
                false,
                "UpdateNavigationURL invoked for non-NAVIGATION_ID SourceId"
            );
            return;
        }
        for delegate in self.snapshot() {
            delegate.record_navigation(source_id, navigation_data.clone());
        }
    }

    fn update_app_url(&self, source_id: SourceId, url: &GURL, app_type: AppType) {
        if get_source_id_type(source_id) != Type::AppId {
            debug_assert!(false, "UpdateAppURL invoked for non-APP_ID SourceId");
            return;
        }
        for delegate in self.snapshot() {
            delegate.update_app_url(source_id, url.clone(), app_type);
        }
    }

    fn add_entry(&self, entry: Box<UkmEntry>) {
        let delegates = self.snapshot();
        // With exactly one delegate the entry is forwarded, not copied.
        if let [only] = delegates.as_slice() {
            only.add_entry(entry);
            return;
        }
        for delegate in delegates {
            delegate.add_entry(entry.clone());
        }
    }

    fn record_web_dx_features(
        &self,
        source_id: SourceId,
        features: &BTreeSet<i32>,
        max_feature_value: usize,
    ) {
        for delegate in self.snapshot() {
            delegate.record_web_dx_features(source_id, features.clone(), max_feature_value);
        }
    }

    fn mark_source_for_deletion(&self, source_id: SourceId) {
        for delegate in self.snapshot() {
            delegate.mark_source_for_deletion(source_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use services_metrics_s1::ukm_source_id::convert_to_source_id;

    /// A recorder that writes each call as a line of `calls`.
    #[derive(Default)]
    struct FakeRecorder {
        observers: ObserverList<dyn Observer>,
        calls: RefCell<Vec<String>>,
    }

    impl UkmRecorder for FakeRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.calls
                .borrow_mut()
                .push(format!("add_entry:{}", entry.source_id));
        }
        fn record_web_dx_features(
            &self,
            source_id: SourceId,
            features: &BTreeSet<i32>,
            max_feature_value: usize,
        ) {
            self.calls.borrow_mut().push(format!(
                "web_dx:{source_id}:{features:?}:{max_feature_value}"
            ));
        }
        fn update_source_url(&self, source_id: SourceId, url: &GURL) {
            self.calls.borrow_mut().push(format!(
                "update_source_url:{source_id}:{}",
                String::from_utf8_lossy(url.spec())
            ));
        }
        fn update_app_url(&self, source_id: SourceId, url: &GURL, app_type: AppType) {
            self.calls.borrow_mut().push(format!(
                "update_app_url:{source_id}:{}:{app_type:?}",
                String::from_utf8_lossy(url.spec())
            ));
        }
        fn record_navigation(&self, source_id: SourceId, _navigation_data: &NavigationData) {
            self.calls
                .borrow_mut()
                .push(format!("record_navigation:{source_id}"));
        }
        fn mark_source_for_deletion(&self, source_id: SourceId) {
            self.calls
                .borrow_mut()
                .push(format!("mark_source_for_deletion:{source_id}"));
        }
    }

    /// A sequence that is the current one or another one, and that keeps the
    /// tasks it is given.
    struct FakeRunner {
        on_current_sequence: bool,
        posted: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl FakeRunner {
        fn new(on_current_sequence: bool) -> Rc<Self> {
            Rc::new(Self {
                on_current_sequence,
                posted: RefCell::new(Vec::new()),
            })
        }

        /// Runs the tasks that were posted so far, in order.
        fn run_posted(&self) {
            let tasks: Vec<Box<dyn FnOnce()>> = self.posted.borrow_mut().drain(..).collect();
            for task in tasks {
                task();
            }
        }
    }

    impl SequencedTaskRunner for FakeRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.on_current_sequence
        }
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.posted.borrow_mut().push(task);
        }
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn default_id(value: i64) -> SourceId {
        convert_to_source_id(value, Type::Default)
    }

    fn nav_id(value: i64) -> SourceId {
        convert_to_source_id(value, Type::NavigationId)
    }

    fn app_id(value: i64) -> SourceId {
        convert_to_source_id(value, Type::AppId)
    }

    fn entry_for(source_id: SourceId) -> Box<UkmEntry> {
        Box::new(UkmEntry {
            source_id,
            ..UkmEntry::default()
        })
    }

    fn as_recorder(fake: &Rc<FakeRecorder>) -> Weak<dyn UkmRecorder> {
        let recorder: Rc<dyn UkmRecorder> = fake.clone();
        Rc::downgrade(&recorder)
    }

    fn as_runner(runner: &Rc<FakeRunner>) -> Rc<dyn SequencedTaskRunner> {
        runner.clone()
    }

    #[test]
    fn get_returns_the_same_instance_on_a_thread() {
        let first = DelegatingUkmRecorder::get();
        let second = DelegatingUkmRecorder::get();
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(first.delegate_count(), 0);
    }

    #[test]
    fn calls_reach_a_delegate_on_the_current_sequence_at_once() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));

        recorder.update_source_url(default_id(7), &url("https://a.test/"));
        recorder.mark_source_for_deletion(default_id(7));

        assert_eq!(
            *fake.calls.borrow(),
            vec![
                format!("update_source_url:{}:https://a.test/", default_id(7)),
                format!("mark_source_for_deletion:{}", default_id(7)),
            ]
        );
        assert!(runner.posted.borrow().is_empty());
    }

    #[test]
    fn calls_to_a_delegate_on_another_sequence_are_posted() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(false);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));

        recorder.mark_source_for_deletion(default_id(3));
        assert!(fake.calls.borrow().is_empty());
        assert_eq!(runner.posted.borrow().len(), 1);

        runner.run_posted();
        assert_eq!(
            *fake.calls.borrow(),
            vec![format!("mark_source_for_deletion:{}", default_id(3))]
        );
    }

    #[test]
    fn a_posted_call_does_nothing_when_the_recorder_is_gone() {
        let recorder = DelegatingUkmRecorder::new();
        let runner = FakeRunner::new(false);
        {
            let fake = Rc::new(FakeRecorder::default());
            recorder.add_delegate(as_recorder(&fake), as_runner(&runner));
            recorder.mark_source_for_deletion(default_id(3));
        }
        // The task runs after the recorder was dropped, and must not panic.
        runner.run_posted();
        assert_eq!(recorder.delegate_count(), 1);
    }

    #[test]
    fn add_entry_forwards_to_a_single_delegate_and_copies_for_several() {
        let recorder = DelegatingUkmRecorder::new();
        let first = Rc::new(FakeRecorder::default());
        let second = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&first), as_runner(&runner));

        recorder.add_entry(entry_for(default_id(1)));
        assert_eq!(first.calls.borrow().len(), 1);

        recorder.add_delegate(as_recorder(&second), as_runner(&runner));
        recorder.add_entry(entry_for(default_id(2)));
        // Each delegate gets its own copy of the entry.
        assert_eq!(first.calls.borrow().len(), 2);
        assert_eq!(second.calls.borrow().len(), 1);
        assert_eq!(
            second.calls.borrow()[0],
            format!("add_entry:{}", default_id(2))
        );
    }

    #[test]
    fn add_entry_with_no_delegate_does_nothing() {
        let recorder = DelegatingUkmRecorder::new();
        recorder.add_entry(entry_for(default_id(1)));
        assert_eq!(recorder.delegate_count(), 0);
    }

    #[test]
    fn adding_the_same_recorder_twice_keeps_one_delegate() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));
        assert_eq!(recorder.delegate_count(), 1);

        recorder.mark_source_for_deletion(default_id(4));
        assert_eq!(fake.calls.borrow().len(), 1);
    }

    #[test]
    fn remove_delegate_stops_the_calls() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));
        recorder.remove_delegate(&*fake);
        assert_eq!(recorder.delegate_count(), 0);

        recorder.mark_source_for_deletion(default_id(4));
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn record_web_dx_features_passes_the_features_on() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));

        let features: BTreeSet<i32> = [1, 5, 9].into_iter().collect();
        recorder.record_web_dx_features(default_id(6), &features, 12);
        assert_eq!(
            *fake.calls.borrow(),
            vec![format!("web_dx:{}:{features:?}:12", default_id(6))]
        );
    }

    #[test]
    fn record_navigation_requires_a_navigation_id() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));

        recorder.record_navigation(nav_id(2), &NavigationData::default());
        assert_eq!(
            *fake.calls.borrow(),
            vec![format!("record_navigation:{}", nav_id(2))]
        );
    }

    #[test]
    fn update_app_url_requires_an_app_id() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));

        recorder.update_app_url(app_id(8), &url("https://app.test/"), AppType::PWA);
        assert_eq!(
            *fake.calls.borrow(),
            vec![format!(
                "update_app_url:{}:https://app.test/:PWA",
                app_id(8)
            )]
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "UpdateSourceURL invoked for NAVIGATION_ID or APP_ID SourceId")]
    fn update_source_url_with_a_navigation_id_is_fatal_in_debug() {
        let recorder = DelegatingUkmRecorder::new();
        recorder.update_source_url(nav_id(1), &url("https://a.test/"));
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn update_source_url_with_a_navigation_id_is_ignored_in_release() {
        let recorder = DelegatingUkmRecorder::new();
        let fake = Rc::new(FakeRecorder::default());
        let runner = FakeRunner::new(true);
        recorder.add_delegate(as_recorder(&fake), as_runner(&runner));
        recorder.update_source_url(nav_id(1), &url("https://a.test/"));
        assert!(fake.calls.borrow().is_empty());
    }

    #[test]
    fn a_delegate_may_call_back_into_the_recorder() {
        // The copy of the delegates lets the nested call run.
        #[derive(Default)]
        struct Reentrant {
            observers: ObserverList<dyn Observer>,
            outer: RefCell<Option<Rc<DelegatingUkmRecorder>>>,
            calls: RefCell<u32>,
        }
        impl UkmRecorder for Reentrant {
            fn observers(&self) -> &ObserverList<dyn Observer> {
                &self.observers
            }
            fn add_entry(&self, _entry: Box<UkmEntry>) {}
            fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
            fn update_source_url(&self, _: SourceId, _: &GURL) {}
            fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
            fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
            fn mark_source_for_deletion(&self, source_id: SourceId) {
                *self.calls.borrow_mut() += 1;
                // Only the first call re-enters, so the test ends.
                if *self.calls.borrow() == 1 {
                    if let Some(outer) = self.outer.borrow().clone() {
                        outer.mark_source_for_deletion(source_id);
                    }
                }
            }
        }

        let outer = Rc::new(DelegatingUkmRecorder::new());
        let reentrant = Rc::new(Reentrant::default());
        *reentrant.outer.borrow_mut() = Some(outer.clone());
        let weak: Weak<dyn UkmRecorder> = {
            let recorder: Rc<dyn UkmRecorder> = reentrant.clone();
            Rc::downgrade(&recorder)
        };
        outer.add_delegate(
            weak,
            Rc::new(FakeRunner {
                on_current_sequence: true,
                posted: RefCell::new(Vec::new()),
            }),
        );
        outer.mark_source_for_deletion(default_id(1));
        assert_eq!(*reentrant.calls.borrow(), 2);
        *reentrant.outer.borrow_mut() = None;
    }
}

// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/mojo_ukm_recorder.{h,cc}`: a UKM
//! recorder for a process other than the browser. It sends the entries and
//! the source URLs to the browser process through `UkmRecorderInterface`, which
//! the `UkmRecorderFactory` creates.
//!
//! Differences from the C++:
//! - [`MojoUkmRecorder::create`] takes the task queue for the pipe to the
//!   recorder, and returns an `Rc`. The C++ `Create` returns a `unique_ptr`;
//!   the `Rc` is needed for [`MojoUkmRecorder::get_weak_ptr`], which gives a
//!   `Weak` as the C++ `WeakPtr`.
//! - The C++ `NOTREACHED()` methods (`UpdateAppURL`, `RecordNavigation`,
//!   `RecordWebDXFeatures`, `MarkSourceForDeletion`) panic, as `NOTREACHED`
//!   stops the process.
//! - `UpdateSourceURL` sends the spec of the URL as a `String`. The canonical
//!   spec of a `GURL` is ASCII, so the conversion keeps every byte.
//! - The C++ header has no unit test, and neither has this module. Its tests
//!   check what the C++ code does with a fake factory and a fake interface.

use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Remote};
use chromium_mojom::services::metrics::public::mojom::ukm_interface::{
    UkmEntry, UkmRecorderFactory, UkmRecorderInterface,
};
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_recorder::{AppType, Observer, UkmRecorder};
use services_tracing_s4::ukm_source::NavigationData;
use url_s2::gurl::GURL;

/// `ukm::MojoUkmRecorder`.
pub struct MojoUkmRecorder {
    /// `interface_`: the connection to the browser process.
    interface: Remote<dyn UkmRecorderInterface>,
    /// The observers of the recorder (`UkmRecorder::observers_`).
    observers: ObserverList<dyn Observer>,
}

impl MojoUkmRecorder {
    /// `MojoUkmRecorder::Create`. The factory gets the receiver of a new
    /// interface pipe, and the recorder keeps the remote.
    pub fn create(queue: &TaskQueue, factory: &dyn UkmRecorderFactory) -> Rc<Self> {
        let (pending, receiver) = pipe::<dyn UkmRecorderInterface>(queue);
        factory.create_ukm_recorder(receiver);
        Rc::new(Self {
            interface: pending.bind(),
            observers: ObserverList::default(),
        })
    }

    /// `MojoUkmRecorder::GetWeakPtr`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

impl UkmRecorder for MojoUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn add_entry(&self, entry: Box<UkmEntry>) {
        self.interface
            .call(move |interface| interface.add_entry(*entry));
    }

    fn record_web_dx_features(
        &self,
        _source_id: SourceId,
        _features: &BTreeSet<i32>,
        _max_feature_value: usize,
    ) {
        panic!("NOTREACHED: MojoUkmRecorder::RecordWebDXFeatures");
    }

    fn update_source_url(&self, source_id: SourceId, url: &GURL) {
        // The canonical spec is ASCII, so this conversion is exact.
        let spec = String::from_utf8_lossy(url.spec()).into_owned();
        self.interface
            .call(move |interface| interface.update_source_url(source_id, spec));
    }

    fn update_app_url(&self, _source_id: SourceId, _url: &GURL, _app_type: AppType) {
        panic!("NOTREACHED: MojoUkmRecorder::UpdateAppURL");
    }

    fn record_navigation(&self, _source_id: SourceId, _navigation_data: &NavigationData) {
        panic!("NOTREACHED: MojoUkmRecorder::RecordNavigation");
    }

    fn mark_source_for_deletion(&self, _source_id: SourceId) {
        panic!("NOTREACHED: MojoUkmRecorder::MarkSourceForDeletion");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{PendingReceiver, Receiver};
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::{
        UkmEntry, UkmRecorderFactory, UkmRecorderInterface,
    };
    use url_parse_s1::gurl;

    use super::MojoUkmRecorder;
    use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;

    /// A call that the interface got.
    #[derive(Debug, PartialEq)]
    enum Call {
        AddEntry(UkmEntry),
        UpdateSourceUrl(i64, String),
    }

    /// The browser side of the interface: it records what it gets.
    #[derive(Default)]
    struct FakeInterface {
        calls: RefCell<Vec<Call>>,
    }

    impl UkmRecorderInterface for FakeInterface {
        fn add_entry(&self, entry: UkmEntry) {
            self.calls.borrow_mut().push(Call::AddEntry(entry));
        }

        fn update_source_url(&self, source_id: i64, url: String) {
            self.calls
                .borrow_mut()
                .push(Call::UpdateSourceUrl(source_id, url));
        }
    }

    /// The factory. It binds the receiver it gets to the fake interface, and
    /// counts the calls.
    struct FakeFactory {
        target: Rc<FakeInterface>,
        creates: RefCell<u32>,
        receivers: RefCell<Vec<Receiver<dyn UkmRecorderInterface>>>,
    }

    impl FakeFactory {
        fn new(target: Rc<FakeInterface>) -> Self {
            Self {
                target,
                creates: RefCell::new(0),
                receivers: RefCell::new(Vec::new()),
            }
        }
    }

    impl UkmRecorderFactory for FakeFactory {
        fn create_ukm_recorder(&self, receiver: PendingReceiver<dyn UkmRecorderInterface>) {
            *self.creates.borrow_mut() += 1;
            let target: Rc<dyn UkmRecorderInterface> = self.target.clone();
            self.receivers.borrow_mut().push(receiver.bind(target));
        }
    }

    #[test]
    fn create_asks_the_factory_for_one_recorder() {
        let queue = TaskQueue::default();
        let target = Rc::new(FakeInterface::default());
        let factory = FakeFactory::new(target);
        let _recorder = MojoUkmRecorder::create(&queue, &factory);
        assert_eq!(*factory.creates.borrow(), 1);
    }

    #[test]
    fn update_source_url_sends_the_spec_of_the_url() {
        let queue = TaskQueue::default();
        let target = Rc::new(FakeInterface::default());
        let factory = FakeFactory::new(target.clone());
        let recorder = MojoUkmRecorder::create(&queue, &factory);

        recorder.update_source_url(42, &gurl("https://a.com/path?q=1"));
        queue.run_until_idle();

        assert_eq!(
            *target.calls.borrow(),
            vec![Call::UpdateSourceUrl(
                42,
                "https://a.com/path?q=1".to_owned()
            )]
        );
    }

    #[test]
    fn add_entry_sends_the_entry_unchanged() {
        let queue = TaskQueue::default();
        let target = Rc::new(FakeInterface::default());
        let factory = FakeFactory::new(target.clone());
        let recorder = MojoUkmRecorder::create(&queue, &factory);

        let entry = UkmEntry {
            source_id: 7,
            event_hash: 0x1234,
            metrics: [(1, 10), (2, -3)].into_iter().collect(),
        };
        recorder.add_entry(Box::new(entry.clone()));
        queue.run_until_idle();

        assert_eq!(*target.calls.borrow(), vec![Call::AddEntry(entry)]);
    }

    #[test]
    fn calls_are_delivered_in_order() {
        let queue = TaskQueue::default();
        let target = Rc::new(FakeInterface::default());
        let factory = FakeFactory::new(target.clone());
        let recorder = MojoUkmRecorder::create(&queue, &factory);

        recorder.update_source_url(1, &gurl("https://a.com/"));
        recorder.add_entry(Box::new(UkmEntry {
            source_id: 1,
            ..UkmEntry::default()
        }));
        recorder.update_source_url(2, &gurl("https://b.com/"));
        queue.run_until_idle();

        assert_eq!(
            *target.calls.borrow(),
            vec![
                Call::UpdateSourceUrl(1, "https://a.com/".to_owned()),
                Call::AddEntry(UkmEntry {
                    source_id: 1,
                    ..UkmEntry::default()
                }),
                Call::UpdateSourceUrl(2, "https://b.com/".to_owned()),
            ]
        );
    }

    #[test]
    fn get_weak_ptr_refers_to_the_recorder() {
        let queue = TaskQueue::default();
        let target = Rc::new(FakeInterface::default());
        let factory = FakeFactory::new(target);
        let recorder = MojoUkmRecorder::create(&queue, &factory);
        let weak = recorder.get_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(recorder);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    #[should_panic(expected = "NOTREACHED: MojoUkmRecorder::MarkSourceForDeletion")]
    fn mark_source_for_deletion_is_not_reached() {
        let queue = TaskQueue::default();
        let factory = FakeFactory::new(Rc::new(FakeInterface::default()));
        let recorder = MojoUkmRecorder::create(&queue, &factory);
        recorder.mark_source_for_deletion(1);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/cert_database.h` and `net/cert/cert_database.cc`.
//!
//! `CertDatabase` is a process-wide singleton in C++. Here it is one per
//! thread: [`get_instance`] leaks one `CertDatabase` for each thread that calls
//! it. Observers are held as `Rc`, so they are shared only on the thread that
//! made them. The C++ observer list is thread safe and posts each call to the
//! observer's sequence. That is not done here.
//!
//! The UMA histogram `Net.Certificate.ChangeNotification` is recorded in the
//! [`Histograms`] of the `CertDatabase`. C++ records it in the global metrics
//! system.
//!
//! The macOS keychain functions of the header are not ported, since they are
//! compiled only for Apple systems.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_event_type::NetLogEventType;

/// The name of the histogram, `Net.Certificate.ChangeNotification`.
pub const CHANGE_NOTIFICATION_HISTOGRAM: &str = "Net.Certificate.ChangeNotification";

/// An observer of the certificate database, `CertDatabase::Observer`. Both
/// methods do nothing by default, as in C++.
pub trait CertDatabaseObserver {
    /// The trust store changed.
    fn on_trust_store_changed(&self) {}

    /// The client certificate store changed.
    fn on_client_cert_store_changed(&self) {}
}

/// The kind of change that is recorded, `CertDatabase::HistogramNotificationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HistogramNotificationType {
    Trust = 0,
    ClientCert = 1,
}

impl HistogramNotificationType {
    /// `kMaxValue`, the largest value of the enum.
    pub const MAX_VALUE: i64 = HistogramNotificationType::ClientCert as i64;
}

/// The certificate database, `CertDatabase`.
pub struct CertDatabase {
    observer_list: ObserverList<dyn CertDatabaseObserver>,
    histograms: Histograms,
}

thread_local! {
    static INSTANCE: &'static CertDatabase = Box::leak(Box::new(CertDatabase::new()));
}

/// Returns the certificate database of this thread, `CertDatabase::GetInstance`.
pub fn get_instance() -> &'static CertDatabase {
    INSTANCE.with(|db| *db)
}

fn record_notification_histogram(histograms: &Histograms, notification: HistogramNotificationType) {
    histograms.record(CHANGE_NOTIFICATION_HISTOGRAM, notification as i64);
}

impl CertDatabase {
    /// Makes a database with its own histogram samples.
    pub fn new() -> Self {
        CertDatabase::with_histograms(Histograms::default())
    }

    /// Makes a database that records its histogram in `histograms`.
    pub fn with_histograms(histograms: Histograms) -> Self {
        CertDatabase {
            observer_list: ObserverList::default(),
            histograms,
        }
    }

    /// The histogram samples of this database.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// Adds an observer. Adding one that is already there has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn CertDatabaseObserver>) {
        self.observer_list.add(observer);
    }

    /// Removes an observer, `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn CertDatabaseObserver>) {
        self.observer_list.remove(observer);
    }

    /// Tells the observers that the trust store changed, and records it.
    /// `NotifyObserversTrustStoreChanged`.
    pub fn notify_observers_trust_store_changed(&self) {
        NetLog::get().add_global_entry(NetLogEventType::CertificateDatabaseTrustStoreChanged);
        record_notification_histogram(&self.histograms, HistogramNotificationType::Trust);
        self.observer_list.notify(|o| o.on_trust_store_changed());
    }

    /// Tells the observers that the client certificate store changed, and
    /// records it. `NotifyObserversClientCertStoreChanged`.
    pub fn notify_observers_client_cert_store_changed(&self) {
        NetLog::get().add_global_entry(NetLogEventType::CertificateDatabaseClientCertStoreChanged);
        record_notification_histogram(&self.histograms, HistogramNotificationType::ClientCert);
        self.observer_list
            .notify(|o| o.on_client_cert_store_changed());
    }
}

impl Default for CertDatabase {
    fn default() -> Self {
        CertDatabase::new()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

    use net_log_s1::net_log::{SharedObserver, ThreadSafeObserver};
    use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
    use net_log_s1::net_log_entry::NetLogEntry;

    use super::*;

    /// The NetLog is global, and so is the observer list of the tests here that
    /// notify. Tests that notify take this lock, so that their NetLog entries
    /// are not mixed up.
    static NOTIFY_LOCK: Mutex<()> = Mutex::new(());

    fn lock_notifications() -> MutexGuard<'static, ()> {
        NOTIFY_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts the changes that it hears of, as the C++ test `Observer`.
    #[derive(Default)]
    struct CountingObserver {
        trust_store_change_count: RefCell<i32>,
        client_cert_change_count: RefCell<i32>,
    }

    impl CertDatabaseObserver for CountingObserver {
        fn on_trust_store_changed(&self) {
            *self.trust_store_change_count.borrow_mut() += 1;
        }

        fn on_client_cert_store_changed(&self) {
            *self.client_cert_change_count.borrow_mut() += 1;
        }
    }

    /// Records the event types of the NetLog entries that it sees.
    #[derive(Default)]
    struct RecordingNetLogObserver {
        event_types: Vec<String>,
    }

    impl ThreadSafeObserver for RecordingNetLogObserver {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.event_types.push(format!("{:?}", entry.r#type));
        }
    }

    #[test]
    fn notifications() {
        let _guard = lock_notifications();
        let db = get_instance();
        let observer_1 = Rc::new(CountingObserver::default());
        let observer_2 = Rc::new(CountingObserver::default());
        let observer_1_dyn: Rc<dyn CertDatabaseObserver> = observer_1.clone();
        let observer_2_dyn: Rc<dyn CertDatabaseObserver> = observer_2.clone();
        db.add_observer(&observer_1_dyn);
        db.add_observer(&observer_2_dyn);

        {
            let net_log_observer = Arc::new(Mutex::new(RecordingNetLogObserver::default()));
            let shared: SharedObserver = net_log_observer.clone();
            NetLog::get().add_observer(shared.clone(), NetLogCaptureMode::Default);
            let before = db.histograms().count(CHANGE_NOTIFICATION_HISTOGRAM, 1);
            db.notify_observers_client_cert_store_changed();
            NetLog::get().remove_observer(&shared);
            assert_eq!(*observer_1.trust_store_change_count.borrow(), 0);
            assert_eq!(*observer_1.client_cert_change_count.borrow(), 1);
            assert_eq!(
                *observer_2.client_cert_change_count.borrow(),
                *observer_1.client_cert_change_count.borrow()
            );
            let entries = net_log_observer.lock().map(|o| o.event_types.clone());
            assert_eq!(
                entries.unwrap_or_default(),
                vec!["CertificateDatabaseClientCertStoreChanged".to_string()]
            );
            assert_eq!(
                db.histograms().count(CHANGE_NOTIFICATION_HISTOGRAM, 1),
                before + 1
            );
        }
        {
            let before = db.histograms().count(CHANGE_NOTIFICATION_HISTOGRAM, 0);
            db.notify_observers_trust_store_changed();
            assert_eq!(*observer_1.trust_store_change_count.borrow(), 1);
            assert_eq!(*observer_1.client_cert_change_count.borrow(), 1);
            assert_eq!(
                *observer_2.trust_store_change_count.borrow(),
                *observer_1.trust_store_change_count.borrow()
            );
            assert_eq!(
                db.histograms().count(CHANGE_NOTIFICATION_HISTOGRAM, 0),
                before + 1
            );
        }
        db.remove_observer(&observer_1_dyn);
        db.remove_observer(&observer_2_dyn);
    }

    #[test]
    fn removed_observer_is_not_called() {
        let _guard = lock_notifications();
        let db = CertDatabase::new();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn CertDatabaseObserver> = observer.clone();
        db.add_observer(&observer_dyn);
        db.remove_observer(&observer_dyn);
        db.notify_observers_trust_store_changed();
        assert_eq!(*observer.trust_store_change_count.borrow(), 0);
    }

    #[test]
    fn client_only_observer_ignores_trust_change() {
        let _guard = lock_notifications();
        let db = CertDatabase::new();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn CertDatabaseObserver> = observer.clone();
        db.add_observer(&observer_dyn);
        db.notify_observers_trust_store_changed();
        assert_eq!(*observer.trust_store_change_count.borrow(), 1);
        assert_eq!(*observer.client_cert_change_count.borrow(), 0);
    }

    #[test]
    fn max_value_is_client_cert() {
        assert_eq!(HistogramNotificationType::MAX_VALUE, 1);
    }

    #[test]
    fn instance_is_stable_on_one_thread() {
        assert!(std::ptr::eq(get_instance(), get_instance()));
    }
}

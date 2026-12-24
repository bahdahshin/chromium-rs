// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! One LE scan session (`BluetoothLowEnergyScanSessionFloss`).
//!
//! A session asks the scanner for a filter, reports when the scanner has
//! started or stopped, and passes device found and lost events to its
//! delegate.

use std::rc::Weak;

use chromium_base::time::TimeDelta;

use crate::types::{ScanFilter, ScanFilterCondition, ScanFilterPattern, Uuid};

/// One pattern of the scan filter, as the device-layer filter holds it
/// (`BluetoothLowEnergyScanFilter::Pattern`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterPattern {
    pub start_position: u8,
    /// The advertising data type, already converted to its byte value.
    pub data_type: u8,
    pub value: Vec<u8>,
}

/// The device-layer LE scan filter (`device::BluetoothLowEnergyScanFilter`).
pub trait LowEnergyScanFilter {
    fn device_found_rssi_threshold(&self) -> i16;
    fn device_lost_rssi_threshold(&self) -> i16;
    fn device_lost_timeout(&self) -> TimeDelta;
    /// `None` when the filter gives no sampling period.
    fn rssi_sampling_period(&self) -> Option<TimeDelta>;
    fn patterns(&self) -> Vec<FilterPattern>;
}

/// Error reported when a session cannot start or is released early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanSessionError {
    Failed,
}

/// The delegate of a scan session (`BluetoothLowEnergyScanSession::Delegate`).
///
/// `D` is the device handle type.
pub trait ScanSessionDelegate<D> {
    fn on_session_started(
        &self,
        session: &BluetoothLowEnergyScanSessionFloss<D>,
        error: Option<ScanSessionError>,
    );
    fn on_session_invalidated(&self, session: &BluetoothLowEnergyScanSessionFloss<D>);
    fn on_device_found(&self, session: &BluetoothLowEnergyScanSessionFloss<D>, device: &D);
    fn on_device_lost(&self, session: &BluetoothLowEnergyScanSessionFloss<D>, device: &D);
}

/// Callback that runs when the session is destroyed. It receives the UUID
/// that the scanner registered for the session.
pub type DestructorCallback = Box<dyn FnOnce(&str)>;

/// A scan session.
///
/// The delegate is held as a weak handle, like the C++ `base::WeakPtr`. A
/// session whose delegate is gone reports nothing.
pub struct BluetoothLowEnergyScanSessionFloss<D> {
    filter: Option<Box<dyn LowEnergyScanFilter>>,
    delegate: Weak<dyn ScanSessionDelegate<D>>,
    destructor_callback: Option<DestructorCallback>,
    uuid: Uuid,
    scanner_id: u8,
    has_activated: bool,
}

impl<D> BluetoothLowEnergyScanSessionFloss<D> {
    pub fn new(
        filter: Option<Box<dyn LowEnergyScanFilter>>,
        delegate: Weak<dyn ScanSessionDelegate<D>>,
        destructor_callback: DestructorCallback,
    ) -> Self {
        Self {
            filter,
            delegate,
            destructor_callback: Some(destructor_callback),
            uuid: Uuid::default(),
            scanner_id: 0,
            has_activated: false,
        }
    }

    /// The scanner's answer to the start request.
    pub fn on_activate(&mut self, scanner_id: u8, success: bool) {
        self.scanner_id = scanner_id;
        let Some(delegate) = self.delegate.upgrade() else {
            return;
        };

        if !success {
            delegate.on_session_started(self, Some(ScanSessionError::Failed));
            return;
        }

        self.has_activated = true;
        delegate.on_session_started(self, None);
    }

    /// The scanner released the session.
    pub fn on_release(&mut self) {
        let Some(delegate) = self.delegate.upgrade() else {
            return;
        };

        if !self.has_activated {
            delegate.on_session_started(self, Some(ScanSessionError::Failed));
            return;
        }

        delegate.on_session_invalidated(self);
    }

    pub fn on_device_found(&self, device: &D) {
        let Some(delegate) = self.delegate.upgrade() else {
            return;
        };
        delegate.on_device_found(self, device);
    }

    pub fn on_device_lost(&self, device: &D) {
        let Some(delegate) = self.delegate.upgrade() else {
            return;
        };
        delegate.on_device_lost(self, device);
    }

    /// Stores the UUID that the scanner registered for this session.
    pub fn on_registered(&mut self, uuid: Uuid) {
        self.uuid = uuid;
    }

    pub fn scanner_id(&self) -> u8 {
        self.scanner_id
    }

    /// Converts the device filter to the Floss scan filter.
    ///
    /// Each field is a `uint8_t` in the Floss struct, so the value wraps.
    /// Returns `None` when there is no filter.
    pub fn get_floss_scan_filter(&self) -> Option<ScanFilter> {
        let filter = self.filter.as_ref()?;

        // Sampling period is in units of 100 ms. With no value, the default
        // is one advertisement per device in each monitoring period.
        let rssi_sampling_period = match filter.rssi_sampling_period() {
            Some(period) => (period.in_millis() / 100) as u8,
            None => 0xFF,
        };

        let patterns = filter
            .patterns()
            .into_iter()
            .map(|pattern| ScanFilterPattern {
                start_position: pattern.start_position,
                ad_type: pattern.data_type,
                content: pattern.value,
            })
            .collect();

        Some(ScanFilter {
            rssi_high_threshold: filter.device_found_rssi_threshold() as u8,
            rssi_low_threshold: filter.device_lost_rssi_threshold() as u8,
            rssi_low_timeout: filter.device_lost_timeout().in_secs() as u8,
            rssi_sampling_period,
            condition: ScanFilterCondition { patterns },
        })
    }
}

impl<D> Drop for BluetoothLowEnergyScanSessionFloss<D> {
    fn drop(&mut self) {
        if let Some(callback) = self.destructor_callback.take() {
            callback(self.uuid.value());
        }
    }
}

/// Keeps the delegate alive for the duration of a test.
#[cfg(test)]
pub(crate) fn weak_of<T: ScanSessionDelegate<String> + 'static>(
    delegate: &std::rc::Rc<T>,
) -> Weak<dyn ScanSessionDelegate<String>> {
    let shared: std::rc::Rc<dyn ScanSessionDelegate<String>> = delegate.clone();
    std::rc::Rc::downgrade(&shared)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// Records the delegate calls made by a session.
    #[derive(Default)]
    struct RecordingDelegate {
        started: RefCell<Vec<Option<ScanSessionError>>>,
        invalidated: Cell<u32>,
        found: RefCell<Vec<String>>,
        lost: RefCell<Vec<String>>,
    }

    impl ScanSessionDelegate<String> for RecordingDelegate {
        fn on_session_started(
            &self,
            _session: &BluetoothLowEnergyScanSessionFloss<String>,
            error: Option<ScanSessionError>,
        ) {
            self.started.borrow_mut().push(error);
        }

        fn on_session_invalidated(&self, _session: &BluetoothLowEnergyScanSessionFloss<String>) {
            self.invalidated.set(self.invalidated.get() + 1);
        }

        fn on_device_found(
            &self,
            _session: &BluetoothLowEnergyScanSessionFloss<String>,
            device: &String,
        ) {
            self.found.borrow_mut().push(device.clone());
        }

        fn on_device_lost(
            &self,
            _session: &BluetoothLowEnergyScanSessionFloss<String>,
            device: &String,
        ) {
            self.lost.borrow_mut().push(device.clone());
        }
    }

    struct FixedFilter {
        found: i16,
        lost: i16,
        timeout: TimeDelta,
        period: Option<TimeDelta>,
        patterns: Vec<FilterPattern>,
    }

    impl LowEnergyScanFilter for FixedFilter {
        fn device_found_rssi_threshold(&self) -> i16 {
            self.found
        }
        fn device_lost_rssi_threshold(&self) -> i16 {
            self.lost
        }
        fn device_lost_timeout(&self) -> TimeDelta {
            self.timeout
        }
        fn rssi_sampling_period(&self) -> Option<TimeDelta> {
            self.period
        }
        fn patterns(&self) -> Vec<FilterPattern> {
            self.patterns.clone()
        }
    }

    fn session_with(
        filter: Option<Box<dyn LowEnergyScanFilter>>,
        delegate: &Rc<RecordingDelegate>,
    ) -> BluetoothLowEnergyScanSessionFloss<String> {
        let weak: Weak<dyn ScanSessionDelegate<String>> = weak_of(delegate);
        BluetoothLowEnergyScanSessionFloss::new(filter, weak, Box::new(|_| {}))
    }

    #[test]
    fn no_filter_gives_no_floss_filter() {
        let delegate = Rc::new(RecordingDelegate::default());
        let session = session_with(None, &delegate);
        assert_eq!(session.get_floss_scan_filter(), None);
    }

    #[test]
    fn filter_fields_are_converted_and_wrap_as_uint8() {
        let delegate = Rc::new(RecordingDelegate::default());
        let filter = FixedFilter {
            found: -50,
            lost: -70,
            timeout: TimeDelta::from_secs(300),
            period: Some(TimeDelta::from_millis(1000)),
            patterns: vec![FilterPattern {
                start_position: 2,
                data_type: 0x09,
                value: vec![0xAA, 0xBB],
            }],
        };
        let session = session_with(Some(Box::new(filter)), &delegate);
        let floss = session.get_floss_scan_filter().expect("filter");
        // -50 and -70 wrap to 206 and 186. 300 seconds wraps to 44.
        assert_eq!(floss.rssi_high_threshold, 206);
        assert_eq!(floss.rssi_low_threshold, 186);
        assert_eq!(floss.rssi_low_timeout, 44);
        // 1000 ms in units of 100 ms is 10.
        assert_eq!(floss.rssi_sampling_period, 10);
        assert_eq!(
            floss.condition.patterns,
            vec![ScanFilterPattern {
                start_position: 2,
                ad_type: 0x09,
                content: vec![0xAA, 0xBB],
            }]
        );
    }

    #[test]
    fn missing_sampling_period_uses_default_and_fraction_truncates() {
        let delegate = Rc::new(RecordingDelegate::default());
        let no_period = FixedFilter {
            found: 0,
            lost: 0,
            timeout: TimeDelta::from_secs(1),
            period: None,
            patterns: vec![],
        };
        let session = session_with(Some(Box::new(no_period)), &delegate);
        assert_eq!(
            session
                .get_floss_scan_filter()
                .map(|f| f.rssi_sampling_period),
            Some(0xFF)
        );

        let short_period = FixedFilter {
            found: 0,
            lost: 0,
            timeout: TimeDelta::from_secs(1),
            period: Some(TimeDelta::from_millis(250)),
            patterns: vec![],
        };
        let session = session_with(Some(Box::new(short_period)), &delegate);
        assert_eq!(
            session
                .get_floss_scan_filter()
                .map(|f| f.rssi_sampling_period),
            Some(2)
        );
    }

    #[test]
    fn activate_success_reports_started_without_error() {
        let delegate = Rc::new(RecordingDelegate::default());
        let mut session = session_with(None, &delegate);
        session.on_activate(5, true);
        assert_eq!(session.scanner_id(), 5);
        assert_eq!(*delegate.started.borrow(), vec![None]);
    }

    #[test]
    fn activate_failure_reports_failed() {
        let delegate = Rc::new(RecordingDelegate::default());
        let mut session = session_with(None, &delegate);
        session.on_activate(3, false);
        assert_eq!(session.scanner_id(), 3);
        assert_eq!(
            *delegate.started.borrow(),
            vec![Some(ScanSessionError::Failed)]
        );
    }

    #[test]
    fn release_before_activation_reports_failed() {
        let delegate = Rc::new(RecordingDelegate::default());
        let mut session = session_with(None, &delegate);
        session.on_release();
        assert_eq!(
            *delegate.started.borrow(),
            vec![Some(ScanSessionError::Failed)]
        );
        assert_eq!(delegate.invalidated.get(), 0);
    }

    #[test]
    fn release_after_activation_invalidates_session() {
        let delegate = Rc::new(RecordingDelegate::default());
        let mut session = session_with(None, &delegate);
        session.on_activate(1, true);
        session.on_release();
        assert_eq!(delegate.invalidated.get(), 1);
    }

    #[test]
    fn device_events_are_forwarded() {
        let delegate = Rc::new(RecordingDelegate::default());
        let session = session_with(None, &delegate);
        session.on_device_found(&"AA:BB".to_string());
        session.on_device_lost(&"CC:DD".to_string());
        assert_eq!(*delegate.found.borrow(), vec!["AA:BB".to_string()]);
        assert_eq!(*delegate.lost.borrow(), vec!["CC:DD".to_string()]);
    }

    #[test]
    fn dropped_delegate_stops_all_reports() {
        let delegate = Rc::new(RecordingDelegate::default());
        let mut session = session_with(None, &delegate);
        drop(delegate);
        session.on_activate(1, true);
        session.on_device_found(&"AA".to_string());
        session.on_release();
        // Nothing to assert on the delegate itself: the test passes when no
        // call panics and the session still works.
        assert_eq!(session.scanner_id(), 1);
    }

    #[test]
    fn destructor_callback_gets_registered_uuid() {
        let delegate = Rc::new(RecordingDelegate::default());
        let seen = Rc::new(RefCell::new(String::from("unset")));
        let seen_in_callback = seen.clone();
        let weak = weak_of(&delegate);
        let mut session: BluetoothLowEnergyScanSessionFloss<String> =
            BluetoothLowEnergyScanSessionFloss::new(
                None,
                weak,
                Box::new(move |uuid: &str| {
                    *seen_in_callback.borrow_mut() = uuid.to_string();
                }),
            );
        session.on_registered(Uuid::new("0000fe9f-0000-1000-8000-00805f9b34fb"));
        drop(session);
        assert_eq!(*seen.borrow(), "0000fe9f-0000-1000-8000-00805f9b34fb");
    }

    #[test]
    fn destructor_callback_without_registration_gets_empty_uuid() {
        let delegate = Rc::new(RecordingDelegate::default());
        let seen = Rc::new(RefCell::new(String::from("unset")));
        let seen_in_callback = seen.clone();
        let weak = weak_of(&delegate);
        let session: BluetoothLowEnergyScanSessionFloss<String> =
            BluetoothLowEnergyScanSessionFloss::new(
                None,
                weak,
                Box::new(move |uuid: &str| {
                    *seen_in_callback.borrow_mut() = uuid.to_string();
                }),
            );
        drop(session);
        assert_eq!(*seen.borrow(), "");
    }
}

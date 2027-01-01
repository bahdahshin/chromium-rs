// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/chromeos/bluetooth_connection_logger.h` and its
//! `.cc`.
//!
//! The C++ keeps one singleton per process. Here it is one per thread, in a
//! thread-local. `record_device_connected` creates it when it is missing, and
//! `shutdown` drops it. The histograms go to the per-thread recorder of
//! `crate::histograms`.

use crate::histograms;
use device_bluetooth_s1::bluetooth_common::BluetoothDeviceType;
use std::cell::RefCell;
use std::collections::BTreeSet;

/// `kBaseHistogramName`.
const BASE_HISTOGRAM_NAME: &str = "Bluetooth.ChromeOS.DeviceConnected";

thread_local! {
    /// The singleton instance (`g_instance`) of this thread.
    static INSTANCE: RefCell<Option<BluetoothConnectionLogger>> = const { RefCell::new(None) };
}

/// `device::BluetoothConnectionLogger`.
#[derive(Debug, Default)]
pub struct BluetoothConnectionLogger {
    /// `device_ids_logged_this_session_`.
    device_ids_logged_this_session: BTreeSet<String>,
}

impl BluetoothConnectionLogger {
    /// `BluetoothConnectionLogger::RecordDeviceConnected`: records a
    /// successful connection by the device `device_identifier` of type
    /// `device_type`.
    pub fn record_device_connected(device_identifier: &str, device_type: BluetoothDeviceType) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let logger = instance.get_or_insert_with(Self::default);
            logger.record_device_connected_metric(device_identifier, device_type);
        });
    }

    /// `BluetoothConnectionLogger::Shutdown`: resets the logging of this
    /// session.
    pub fn shutdown() {
        // The logger is dropped after the borrow ends, so that its drop does
        // not run while the borrow is held.
        let old = INSTANCE.with(|instance| instance.borrow_mut().take());
        drop(old);
    }

    /// `RecordDeviceConnectedMetric`.
    fn record_device_connected_metric(
        &mut self,
        device_identifier: &str,
        device_type: BluetoothDeviceType,
    ) {
        let histograms = histograms();
        let sample = device_type as i64;
        histograms.record(&format!("{BASE_HISTOGRAM_NAME}.AllConnections"), sample);
        if self
            .device_ids_logged_this_session
            .contains(device_identifier)
        {
            return;
        }
        histograms.record(
            &format!("{BASE_HISTOGRAM_NAME}.UniqueConnectionsInSession"),
            sample,
        );
        self.device_ids_logged_this_session
            .insert(device_identifier.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_BLUETOOTH_DEVICE_ID: &str = "bluetooth_device_id";

    /// `BluetoothConnectionLoggerTest::SetUp`.
    fn set_up() {
        BluetoothConnectionLogger::shutdown();
    }

    #[test]
    fn test_device_connection_metric() {
        set_up();
        let mouse = BluetoothDeviceType::Mouse;
        let all = format!("{BASE_HISTOGRAM_NAME}.AllConnections");
        let unique = format!("{BASE_HISTOGRAM_NAME}.UniqueConnectionsInSession");
        let histograms = histograms();

        BluetoothConnectionLogger::record_device_connected(TEST_BLUETOOTH_DEVICE_ID, mouse);
        assert_eq!(1, histograms.count(&all, mouse as i64));
        assert_eq!(1, histograms.count(&unique, mouse as i64));

        BluetoothConnectionLogger::record_device_connected(TEST_BLUETOOTH_DEVICE_ID, mouse);
        assert_eq!(2, histograms.count(&all, mouse as i64));
        assert_eq!(1, histograms.count(&unique, mouse as i64));
    }

    #[test]
    fn shutdown_starts_a_new_session() {
        set_up();
        let mouse = BluetoothDeviceType::Mouse;
        let unique = format!("{BASE_HISTOGRAM_NAME}.UniqueConnectionsInSession");
        let histograms = histograms();

        BluetoothConnectionLogger::record_device_connected(TEST_BLUETOOTH_DEVICE_ID, mouse);
        BluetoothConnectionLogger::shutdown();
        BluetoothConnectionLogger::record_device_connected(TEST_BLUETOOTH_DEVICE_ID, mouse);
        assert_eq!(2, histograms.count(&unique, mouse as i64));
    }
}

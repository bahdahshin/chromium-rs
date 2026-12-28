// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_connection.{h,cc}`.
//!
//! `HidConnection` is the base class of the platform connections. It checks
//! every write and read against the device's report sizes, the report IDs and
//! the protected reports, and it queues input reports until a reader asks for
//! them. The platform part is the trait [`PlatformHidConnection`].
//!
//! The C++ class is reference counted and may be used from one sequence. Here
//! the connection is shared through `Rc`. Its mutable state is kept in a
//! `RefCell` that is not borrowed while a callback runs, so a callback may call
//! back into the connection.
//!
//! The C++ `base::FeatureList::IsEnabled` is global. Here the feature list is
//! given to the connection when it is created.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_mojom::services::device::public::mojom::hid as mojom;
use services_device_s2::hid_report_type::HidReportType;
use services_device_s5::hid_report_utils::{
    collection_contains_report, find_collection_with_report,
    has_report_in_always_protected_collection, has_report_in_collection_with_usage_page,
    is_always_protected,
};
use services_device_s6::hid_blocklist::HidBlocklist;
use services_device_s6::hid_device_info::HidDeviceInfo;
use services_webnn_s1::device_features::{
    HID_VALIDATE_FEATURE_REPORT_SIZE, WEB_HID_RECURSIVE_FILTERING,
};

/// The report bytes of `base::RefCountedBytes`: the first byte is the report
/// ID, or 0 when the device does not use report IDs.
pub type RefCountedBytes = Rc<Vec<u8>>;

/// `HidConnection::ReadCallback`: success, the buffer and the number of bytes
/// that were received. The buffer is `None` when the read fails.
pub type ReadCallback = Box<dyn FnOnce(bool, Option<RefCountedBytes>, usize)>;

/// `HidConnection::WriteCallback`.
pub type WriteCallback = Box<dyn FnOnce(bool)>;

/// `HidConnection::SpecialReportIds::kNullReportId`.
pub const NULL_REPORT_ID: u8 = 0x00;
/// `HidConnection::SpecialReportIds::kAnyReportId`.
pub const ANY_REPORT_ID: u8 = 0xFF;

/// `HidConnection::Client`: notified when an input report arrives.
pub trait HidConnectionClient {
    /// `OnInputReport(buffer, size)`. The buffer is sized for the largest input
    /// report of the device, which may be larger than `size`.
    fn on_input_report(&self, buffer: RefCountedBytes, size: usize);
}

/// The calls that a platform connection makes. These are the `Platform*`
/// virtual functions of the C++ class. They take `&self`, so the platform can
/// call a callback that calls back into the connection.
pub trait PlatformHidConnection {
    /// `PlatformClose()`.
    fn platform_close(&self);

    /// `PlatformWrite(buffer, callback)`.
    fn platform_write(&self, buffer: RefCountedBytes, callback: WriteCallback);

    /// `PlatformGetFeatureReport(report_id, callback)`.
    fn platform_get_feature_report(&self, report_id: u8, callback: ReadCallback);

    /// `PlatformSendFeatureReport(buffer, callback)`.
    fn platform_send_feature_report(&self, buffer: RefCountedBytes, callback: WriteCallback);
}

/// The state that the C++ class keeps in its members.
struct State {
    client: Option<Weak<dyn HidConnectionClient>>,
    closed: bool,
    pending_reports: VecDeque<(RefCountedBytes, usize)>,
    pending_reads: VecDeque<ReadCallback>,
}

/// `device::HidConnection`.
pub struct HidConnection<P: PlatformHidConnection> {
    platform: P,
    device_info: Rc<HidDeviceInfo>,
    allow_protected_reports: bool,
    allow_fido_reports: bool,
    features: FeatureList,
    has_always_protected_collection_input: bool,
    has_always_protected_collection_output: bool,
    has_always_protected_collection_feature: bool,
    state: RefCell<State>,
}

/// `HasAlwaysProtectedCollection`: whether any top-level collection has an
/// always protected usage for `report_type`.
fn has_always_protected_collection(
    collections: &[mojom::HidCollectionInfo],
    report_type: HidReportType,
) -> bool {
    collections
        .iter()
        .any(|collection| is_always_protected(&collection.usage, report_type))
}

impl<P: PlatformHidConnection> HidConnection<P> {
    /// `HidConnection(device_info, allow_protected_reports, allow_fido_reports)`.
    /// `features` is the feature list that the protected-report checks read.
    pub fn new(
        platform: P,
        device_info: Rc<HidDeviceInfo>,
        allow_protected_reports: bool,
        allow_fido_reports: bool,
        features: FeatureList,
    ) -> Self {
        let collections = device_info.device().collections.as_slice();
        let has_always_protected_collection_input =
            has_always_protected_collection(collections, HidReportType::Input);
        let has_always_protected_collection_output =
            has_always_protected_collection(collections, HidReportType::Output);
        let has_always_protected_collection_feature =
            has_always_protected_collection(collections, HidReportType::Feature);
        Self {
            platform,
            device_info,
            allow_protected_reports,
            allow_fido_reports,
            features,
            has_always_protected_collection_input,
            has_always_protected_collection_output,
            has_always_protected_collection_feature,
            state: RefCell::new(State {
                client: None,
                closed: false,
                pending_reports: VecDeque::new(),
                pending_reads: VecDeque::new(),
            }),
        }
    }

    /// The platform connection, for the platform code and for tests.
    pub fn platform(&self) -> &P {
        &self.platform
    }

    /// `SetClient(client)`. A client can be set only when no reads or reports
    /// are queued. `None` removes the client.
    pub fn set_client(&self, client: Option<Weak<dyn HidConnectionClient>>) {
        let mut state = self.state.borrow_mut();
        if client.is_some() {
            debug_assert!(state.pending_reads.is_empty());
            debug_assert!(state.pending_reports.is_empty());
        }
        state.client = client;
    }

    /// `device_info()`.
    pub fn device_info(&self) -> Rc<HidDeviceInfo> {
        Rc::clone(&self.device_info)
    }

    /// `closed()`.
    pub fn closed(&self) -> bool {
        self.state.borrow().closed
    }

    /// `Close()`. The connection must be closed before it is freed.
    pub fn close(&self) {
        debug_assert!(!self.state.borrow().closed);
        self.platform.platform_close();
        self.state.borrow_mut().closed = true;
    }

    /// `Read(callback)`. The callback gets the next input report, from the
    /// queue or when one arrives. A device without input reports fails at once.
    pub fn read(&self, callback: ReadCallback) {
        debug_assert!(self.state.borrow().client.is_none());
        if self.device_info.max_input_report_size() == 0 {
            // "This device does not support input reports."
            callback(false, None, 0);
            return;
        }
        self.state.borrow_mut().pending_reads.push_back(callback);
        self.process_read_queue();
    }

    /// `Write(buffer, callback)`. The first byte of `buffer` is the report ID.
    pub fn write(&self, buffer: RefCountedBytes, callback: WriteCallback) {
        if self.device_info.max_output_report_size() == 0 {
            callback(false);
            return;
        }
        if buffer.len() as u64 > self.device_info.max_output_report_size() + 1 {
            callback(false);
            return;
        }
        debug_assert!(!buffer.is_empty());
        let report_id = buffer.first().copied().unwrap_or(NULL_REPORT_ID);
        if self.device_info.has_report_id() != (report_id != 0) {
            callback(false);
            return;
        }
        if self.is_report_protected(report_id, HidReportType::Output) {
            callback(false);
            return;
        }
        self.platform.platform_write(buffer, callback);
    }

    /// `GetFeatureReport(report_id, callback)`. The buffer holds whatever the
    /// device sends, including the report ID.
    pub fn get_feature_report(&self, report_id: u8, callback: ReadCallback) {
        if self.device_info.max_feature_report_size() == 0 {
            callback(false, None, 0);
            return;
        }
        if self.device_info.has_report_id() != (report_id != 0) {
            callback(false, None, 0);
            return;
        }
        if self.is_report_protected(report_id, HidReportType::Feature) {
            callback(false, None, 0);
            return;
        }
        self.platform
            .platform_get_feature_report(report_id, callback);
    }

    /// `SendFeatureReport(buffer, callback)`. The first byte of `buffer` is the
    /// report ID.
    pub fn send_feature_report(&self, buffer: RefCountedBytes, callback: WriteCallback) {
        if self.device_info.max_feature_report_size() == 0 {
            callback(false);
            return;
        }
        if self.features.is_enabled(&HID_VALIDATE_FEATURE_REPORT_SIZE)
            && buffer.len() as u64 > self.device_info.max_feature_report_size() + 1
        {
            callback(false);
            return;
        }
        debug_assert!(!buffer.is_empty());
        let report_id = buffer.first().copied().unwrap_or(NULL_REPORT_ID);
        if self.device_info.has_report_id() != (report_id != 0) {
            callback(false);
            return;
        }
        if self.is_report_protected(report_id, HidReportType::Feature) {
            callback(false);
            return;
        }
        self.platform.platform_send_feature_report(buffer, callback);
    }

    /// `IsReportProtected(report_id, report_type)`: whether the report must not
    /// be used by this connection.
    pub fn is_report_protected(&self, report_id: u8, report_type: HidReportType) -> bool {
        let device = self.device_info.device();

        if !self.allow_protected_reports {
            // If `allow_fido_reports` is true, allow access to reports in
            // collections with a usage from the FIDO usage page. FIDO reports
            // are normally blocked by the HID blocklist.
            if self.allow_fido_reports {
                // Allow all reports on known HID security keys.
                if HidBlocklist::is_known_security_key(
                    &self.features,
                    device.vendor_id,
                    device.product_id,
                ) {
                    return false;
                }
                if let Some(collection_info) =
                    find_collection_with_report(device, report_id, report_type)
                {
                    if self.features.is_enabled(&WEB_HID_RECURSIVE_FILTERING) {
                        if has_report_in_collection_with_usage_page(
                            collection_info,
                            report_id,
                            report_type,
                            mojom::kPageFido,
                        ) {
                            return false;
                        }
                    } else if collection_info.usage.usage_page == mojom::kPageFido {
                        return false;
                    }
                }
            }

            // Deny access to reports that match HID blocklist rules.
            let protected_ids = match report_type {
                HidReportType::Input => device.protected_input_report_ids.as_ref(),
                HidReportType::Output => device.protected_output_report_ids.as_ref(),
                HidReportType::Feature => device.protected_feature_report_ids.as_ref(),
            };
            if let Some(ids) = protected_ids {
                if ids.contains(&report_id) {
                    return true;
                }
            }
        }

        // Some types of reports are always blocked regardless of
        // `allow_protected_reports`.
        if device.has_report_id == (report_id != 0) {
            let mut has_matching_report = false;
            for collection_info in &device.collections {
                if !collection_contains_report(collection_info, report_id, report_type) {
                    continue;
                }
                has_matching_report = true;
                if self.features.is_enabled(&WEB_HID_RECURSIVE_FILTERING) {
                    if has_report_in_always_protected_collection(
                        collection_info,
                        report_id,
                        report_type,
                    ) {
                        return true;
                    }
                } else if is_always_protected(&collection_info.usage, report_type) {
                    return true;
                }
            }
            if has_matching_report {
                return false;
            }
        }

        self.has_always_protected_collection_for(report_type)
    }

    /// `ProcessInputReport(buffer, size)`: called by the platform when an input
    /// report arrives. The client gets it, or it is queued for the next read.
    pub fn process_input_report(&self, buffer: RefCountedBytes, size: usize) {
        debug_assert!(size >= 1);
        let report_id = buffer.first().copied().unwrap_or(NULL_REPORT_ID);
        if self.is_report_protected(report_id, HidReportType::Input) {
            return;
        }

        let client = self.state.borrow().client.clone();
        if let Some(client) = client {
            // The client is not kept alive by the connection. A client that
            // has been dropped gets no report.
            if let Some(client) = client.upgrade() {
                client.on_input_report(buffer, size);
            }
        } else {
            self.state
                .borrow_mut()
                .pending_reports
                .push_back((buffer, size));
            self.process_read_queue();
        }
    }

    /// `ProcessReadQueue()`: pairs queued reads with queued reports, in order.
    /// Each callback runs with no borrow of the state held.
    pub fn process_read_queue(&self) {
        debug_assert!(self.state.borrow().client.is_none());
        loop {
            let pair = {
                let mut state = self.state.borrow_mut();
                if state.pending_reads.is_empty() || state.pending_reports.is_empty() {
                    break;
                }
                let callback = state.pending_reads.pop_front();
                let report = state.pending_reports.pop_front();
                (callback, report)
            };
            if let (Some(callback), Some((buffer, size))) = pair {
                callback(true, Some(buffer), size);
            }
        }
    }

    /// `HasAlwaysProtectedCollectionFor(report_type)`.
    pub fn has_always_protected_collection_for(&self, report_type: HidReportType) -> bool {
        match report_type {
            HidReportType::Input => self.has_always_protected_collection_input,
            HidReportType::Output => self.has_always_protected_collection_output,
            HidReportType::Feature => self.has_always_protected_collection_feature,
        }
    }
}

impl<P: PlatformHidConnection> Drop for HidConnection<P> {
    /// `~HidConnection()`: the connection must have been closed.
    fn drop(&mut self) {
        debug_assert!(self.state.borrow().closed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::command_line::CommandLine;
    use chromium_base::token::TestRandom;
    use chromium_mojom::services::device::public::mojom::hid::{
        kGenericDesktopGamePad, kGenericDesktopKeyboard, kGenericDesktopMouse,
        kHIDCollectionTypeApplication, kHIDCollectionTypePhysical, kPageFido, kPageGenericDesktop,
        kPageVendor, HidBusType, HidCollectionInfo, HidReportDescription, HidUsageAndPage,
    };
    use services_device_s5::hid_collection::HidCollection;
    use services_device_s6::hid_device_info::BlocklistContext;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// The report descriptors that the C++ tests use, from
    /// `services/device/public/cpp/test/test_report_descriptors.cc`. The copy
    /// in `services-device-s5` is compiled only for that crate's tests.
    mod descriptors {
        /// `TestReportDescriptors::Mouse`.
        pub fn mouse() -> &'static [u8] {
            &[
                0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x05, 0x09, 0x19, 0x01,
                0x29, 0x03, 0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01,
                0x75, 0x05, 0x81, 0x03, 0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x81, 0x25, 0x7F,
                0x75, 0x08, 0x95, 0x02, 0x81, 0x06, 0xC0, 0xC0,
            ]
        }

        /// `TestReportDescriptors::SonyDualshock3Usb`.
        pub fn sony_dualshock3_usb() -> &'static [u8] {
            &[
                0x05, 0x01, 0x09, 0x04, 0xA1, 0x01, 0xA1, 0x02, 0x85, 0x01, 0x75, 0x08, 0x95, 0x01,
                0x15, 0x00, 0x26, 0xFF, 0x00, 0x81, 0x03, 0x75, 0x01, 0x95, 0x13, 0x15, 0x00, 0x25,
                0x01, 0x35, 0x00, 0x45, 0x01, 0x05, 0x09, 0x19, 0x01, 0x29, 0x13, 0x81, 0x02, 0x75,
                0x01, 0x95, 0x0D, 0x06, 0x00, 0xFF, 0x81, 0x03, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x05,
                0x01, 0x09, 0x01, 0xA1, 0x00, 0x75, 0x08, 0x95, 0x04, 0x35, 0x00, 0x46, 0xFF, 0x00,
                0x09, 0x30, 0x09, 0x31, 0x09, 0x32, 0x09, 0x35, 0x81, 0x02, 0xC0, 0x05, 0x01, 0x75,
                0x08, 0x95, 0x27, 0x09, 0x01, 0x81, 0x02, 0x75, 0x08, 0x95, 0x30, 0x09, 0x01, 0x91,
                0x02, 0x75, 0x08, 0x95, 0x30, 0x09, 0x01, 0xB1, 0x02, 0xC0, 0xA1, 0x02, 0x85, 0x02,
                0x75, 0x08, 0x95, 0x30, 0x09, 0x01, 0xB1, 0x02, 0xC0, 0xA1, 0x02, 0x85, 0xEE, 0x75,
                0x08, 0x95, 0x30, 0x09, 0x01, 0xB1, 0x02, 0xC0, 0xA1, 0x02, 0x85, 0xEF, 0x75, 0x08,
                0x95, 0x30, 0x09, 0x01, 0xB1, 0x02, 0xC0, 0xC0,
            ]
        }

        /// `TestReportDescriptors::RfideasPcproxBadgeReader`.
        pub fn rfideas_pcprox_badge_reader() -> &'static [u8] {
            &[
                0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00,
                0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08, 0x81, 0x03,
                0x95, 0x05, 0x75, 0x01, 0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x91, 0x02, 0x95, 0x01,
                0x75, 0x03, 0x91, 0x03, 0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07,
                0x19, 0x00, 0x29, 0x65, 0x81, 0x00, 0x09, 0xA0, 0x15, 0x80, 0x25, 0x7F, 0x75, 0x08,
                0x95, 0x08, 0xB1, 0x02, 0xC0,
            ]
        }

        /// `TestReportDescriptors::FidoU2fHid`.
        pub fn fido_u2f_hid() -> &'static [u8] {
            &[
                0x06, 0xD0, 0xF1, 0x09, 0x01, 0xA1, 0x01, 0x09, 0x20, 0x15, 0x00, 0x26, 0xFF, 0x00,
                0x75, 0x08, 0x95, 0x40, 0x81, 0x02, 0x09, 0x21, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75,
                0x08, 0x95, 0x40, 0x91, 0x02, 0xC0,
            ]
        }

        /// `TestReportDescriptors::VendorDefinedInputOutput`.
        pub fn vendor_defined_input_output() -> &'static [u8] {
            &[
                0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
                0x95, 0x40, 0x09, 0x20, 0x81, 0x02, 0x09, 0x21, 0x75, 0x08, 0x95, 0x40, 0x91, 0x02,
                0xC0,
            ]
        }

        /// `TestReportDescriptors::VendorWithNestedFido`.
        pub fn vendor_with_nested_fido() -> &'static [u8] {
            &[
                0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x06, 0xD0, 0xF1, 0x09, 0x01, 0xA1, 0x01,
                0x85, 0x01, 0x09, 0x20, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x81,
                0x02, 0x09, 0x21, 0x91, 0x02, 0xC0, 0xC0,
            ]
        }

        /// `TestReportDescriptors::VendorWithNestedKeyboard`.
        pub fn vendor_with_nested_keyboard() -> &'static [u8] {
            &[
                0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85,
                0x01, 0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x15, 0x00, 0x25, 0x65, 0x75, 0x08, 0x95,
                0x06, 0x81, 0x00, 0xC0, 0xC0,
            ]
        }
    }

    /// The platform operations of `TestHidConnection`: they always succeed.
    struct TestPlatform;

    impl PlatformHidConnection for TestPlatform {
        fn platform_close(&self) {}

        fn platform_write(&self, _buffer: RefCountedBytes, callback: WriteCallback) {
            callback(true);
        }

        fn platform_get_feature_report(&self, _report_id: u8, callback: ReadCallback) {
            let buffer = Rc::new(vec![42u8]);
            let size = buffer.len();
            callback(true, Some(buffer), size);
        }

        fn platform_send_feature_report(&self, _buffer: RefCountedBytes, callback: WriteCallback) {
            callback(true);
        }
    }

    type Conn = HidConnection<TestPlatform>;
    type ReadOutcome = (bool, Option<RefCountedBytes>, usize);

    /// `HidConnection::Client` of the C++ fixture: keeps the reports that it gets.
    #[derive(Default)]
    struct TestClient {
        reports: RefCell<VecDeque<(RefCountedBytes, usize)>>,
    }

    impl HidConnectionClient for TestClient {
        fn on_input_report(&self, buffer: RefCountedBytes, size: usize) {
            self.reports.borrow_mut().push_back((buffer, size));
        }
    }

    /// The blocklist, command line and features that the device infos and the
    /// connections of one test are built with.
    struct Env {
        features: FeatureList,
        blocklist: HidBlocklist,
        command_line: CommandLine,
    }

    impl Env {
        /// `WebHidRecursiveFiltering` is enabled, as in the C++ fixture. The
        /// size check of feature reports is `validate_feature_report_size`.
        fn new(validate_feature_report_size: bool) -> Self {
            let mut features = FeatureList::default();
            features.set_enabled(&WEB_HID_RECURSIVE_FILTERING, true);
            features.set_enabled(
                &HID_VALIDATE_FEATURE_REPORT_SIZE,
                validate_feature_report_size,
            );
            let blocklist = HidBlocklist::new(&features);
            Self {
                features,
                blocklist,
                command_line: CommandLine::default(),
            }
        }

        fn ctx(&self) -> BlocklistContext<'_> {
            BlocklistContext {
                blocklist: &self.blocklist,
                command_line: &self.command_line,
                features: &self.features,
            }
        }

        /// `CreateHidDeviceInfo(report_descriptor, vendor_id, product_id)`.
        fn descriptor_device(
            &self,
            descriptor: &[u8],
            vendor_id: u16,
            product_id: u16,
        ) -> HidDeviceInfo {
            let random = TestRandom(Cell::new(1));
            HidDeviceInfo::from_report_descriptor(
                self.ctx(),
                &random,
                "0".to_owned(),
                "physical-device-id",
                vendor_id,
                product_id,
                "product-name",
                "serial-number",
                HidBusType::kHIDBusTypeUSB,
                descriptor,
                "",
            )
        }

        /// `CreateHidDeviceInfo(collection, max_input, max_output, max_feature)`
        /// with vendor 0x1234 and product 0xabcd.
        fn collection_device(
            &self,
            collection: HidCollectionInfo,
            max_input_report_size: usize,
            max_output_report_size: usize,
            max_feature_report_size: usize,
        ) -> HidDeviceInfo {
            let random = TestRandom(Cell::new(1));
            HidDeviceInfo::from_collection(
                self.ctx(),
                &random,
                "0".to_owned(),
                "physical-device-id",
                "interface-id",
                0x1234,
                0xabcd,
                "product-name",
                "serial-number",
                HidBusType::kHIDBusTypeUSB,
                collection,
                max_input_report_size,
                max_output_report_size,
                max_feature_report_size,
            )
        }

        /// `new TestHidConnection(device_info, allow_protected, allow_fido)`.
        fn connect(
            &self,
            device: HidDeviceInfo,
            allow_protected_reports: bool,
            allow_fido_reports: bool,
        ) -> Conn {
            HidConnection::new(
                TestPlatform,
                Rc::new(device),
                allow_protected_reports,
                allow_fido_reports,
                self.features.clone(),
            )
        }
    }

    /// `base::MakeRefCounted<base::RefCountedBytes>(bytes)`.
    fn buf(bytes: &[u8]) -> RefCountedBytes {
        Rc::new(bytes.to_vec())
    }

    /// `HidConnection::Client` set to `client`. The test keeps the client alive.
    fn set_client(conn: &Conn, client: &Rc<TestClient>) {
        let shared: Rc<dyn HidConnectionClient> = client.clone();
        conn.set_client(Some(Rc::downgrade(&shared)));
    }

    /// `Read(callback)` with a callback that keeps its result. `None` when the
    /// callback has not run.
    fn do_read(conn: &Conn) -> Option<ReadOutcome> {
        let slot: Rc<RefCell<Option<ReadOutcome>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        conn.read(Box::new(move |success, buffer, size| {
            *sink.borrow_mut() = Some((success, buffer, size));
        }));
        slot.take()
    }

    /// `Write(buffer, callback)`; `None` when the callback has not run.
    fn do_write(conn: &Conn, buffer: RefCountedBytes) -> Option<bool> {
        let slot: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let sink = Rc::clone(&slot);
        conn.write(buffer, Box::new(move |success| sink.set(Some(success))));
        slot.get()
    }

    /// `GetFeatureReport(report_id, callback)`.
    fn do_get_feature(conn: &Conn, report_id: u8) -> Option<ReadOutcome> {
        let slot: Rc<RefCell<Option<ReadOutcome>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        conn.get_feature_report(
            report_id,
            Box::new(move |success, buffer, size| {
                *sink.borrow_mut() = Some((success, buffer, size));
            }),
        );
        slot.take()
    }

    /// `SendFeatureReport(buffer, callback)`.
    fn do_send_feature(conn: &Conn, buffer: RefCountedBytes) -> Option<bool> {
        let slot: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
        let sink = Rc::clone(&slot);
        conn.send_feature_report(buffer, Box::new(move |success| sink.set(Some(success))));
        slot.get()
    }

    /// The top-level collection with a single report `report_id` in `list`.
    fn collection_with_report(
        usage_page: u16,
        usage: u16,
        collection_type: u32,
        report_ids: &[u8],
        list: impl Fn(&mut HidCollectionInfo, Vec<HidReportDescription>),
        report_id: u8,
    ) -> HidCollectionInfo {
        let mut collection = HidCollectionInfo {
            usage: HidUsageAndPage { usage, usage_page },
            collection_type,
            report_ids: report_ids.to_vec(),
            ..Default::default()
        };
        list(
            &mut collection,
            vec![HidReportDescription {
                report_id,
                items: Vec::new(),
            }],
        );
        collection
    }

    /// The client that keeps reports of `TestHidConnection`, taken from its queue.
    fn take_next(client: &TestClient) -> Option<(RefCountedBytes, usize)> {
        client.reports.borrow_mut().pop_front()
    }

    /// `HidConnectionProtectedReportTest.UnprotectedReadWrite`.
    #[test]
    fn unprotected_read_write() {
        let env = Env::new(true);
        let device = env.descriptor_device(descriptors::sony_dualshock3_usb(), 0x1234, 0xabcd);
        let conn = env.connect(device, false, false);

        // Simulate an input report and read it.
        let report = buf(&[1]);
        conn.process_input_report(Rc::clone(&report), 1);
        let read = do_read(&conn).expect("the read completes");
        assert!(read.0);
        assert!(read.1.is_some_and(|buffer| Rc::ptr_eq(&buffer, &report)));

        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        // Another input report now goes to the client.
        conn.process_input_report(Rc::clone(&report), 1);
        let (received, size) = take_next(&client).expect("the client gets the report");
        assert!(Rc::ptr_eq(&received, &report));
        assert_eq!(size, 1);

        assert_eq!(do_write(&conn, Rc::clone(&report)), Some(true));
        assert_eq!(
            do_get_feature(&conn, 1).map(|outcome| outcome.0),
            Some(true)
        );
        assert_eq!(do_send_feature(&conn, report), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.ProtectedReportsWithClient`.
    #[test]
    fn protected_reports_with_client() {
        let env = Env::new(true);
        let device =
            env.descriptor_device(descriptors::rfideas_pcprox_badge_reader(), 0x1234, 0xabcd);
        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        // The input report is protected, so the client does not get it.
        conn.process_input_report(buf(&[0]), 1);
        assert!(take_next(&client).is_none());

        // The protected output report is blocked.
        assert_eq!(do_write(&conn, buf(&[0])), Some(false));
        // The feature reports are not protected.
        assert_eq!(
            do_get_feature(&conn, 0).map(|outcome| outcome.0),
            Some(true)
        );
        assert_eq!(do_send_feature(&conn, buf(&[0])), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.ProtectedInputReportWithoutClient`.
    #[test]
    fn protected_input_report_without_client() {
        let env = Env::new(true);
        let device = env.descriptor_device(descriptors::mouse(), 0x1234, 0xabcd);
        let conn = env.connect(device, false, false);

        // The input report is ignored, so the read stays pending.
        conn.process_input_report(buf(&[0]), 1);
        assert!(do_read(&conn).is_none());

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.AllowProtectedReportsAllowsFido`.
    #[test]
    fn allow_protected_reports_allows_fido() {
        let env = Env::new(true);
        let device = env.descriptor_device(descriptors::fido_u2f_hid(), 0x1234, 0xabcd);
        assert_eq!(device.collections().len(), 1);
        assert_eq!(device.collections()[0].usage.usage_page, kPageFido);
        let conn = env.connect(device, true, false);

        conn.process_input_report(buf(&[0]), 1);
        assert_eq!(do_read(&conn).map(|outcome| outcome.0), Some(true));
        assert_eq!(do_write(&conn, buf(&[0])), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.AllowFidoReportsAllowsFido`.
    #[test]
    fn allow_fido_reports_allows_fido() {
        let env = Env::new(true);
        let device = env.descriptor_device(descriptors::fido_u2f_hid(), 0x1234, 0xabcd);
        assert_eq!(device.collections().len(), 1);
        assert_eq!(device.collections()[0].usage.usage_page, kPageFido);
        let conn = env.connect(device, false, true);

        conn.process_input_report(buf(&[0]), 1);
        assert_eq!(do_read(&conn).map(|outcome| outcome.0), Some(true));
        assert_eq!(do_write(&conn, buf(&[0])), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.AllowFidoReportsAllowsNonFidoSecurityKey`.
    #[test]
    fn allow_fido_reports_allows_non_fido_security_key() {
        let env = Env::new(true);
        // A known security key without FIDO capabilities.
        let key = *HidBlocklist::known_security_keys_for_testing()
            .first()
            .expect("there is a known security key");
        assert!(HidBlocklist::is_known_security_key(
            &env.features,
            key.vendor_id,
            key.product_id
        ));
        let device = env.descriptor_device(
            descriptors::vendor_defined_input_output(),
            key.vendor_id,
            key.product_id,
        );
        let conn = env.connect(device, false, true);

        conn.process_input_report(buf(&[0]), 1);
        assert_eq!(do_read(&conn).map(|outcome| outcome.0), Some(true));
        assert_eq!(do_write(&conn, buf(&[0])), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.InvisibleConstFeatureReport`.
    #[test]
    fn invisible_const_feature_report() {
        let env = Env::new(true);
        let collection = HidCollection::new(
            None,
            u32::from(kPageGenericDesktop),
            u32::from(kGenericDesktopMouse),
            kHIDCollectionTypeApplication,
        )
        .to_mojo();
        let device = env.collection_device(collection, 0, 0, 1);
        let conn = env.connect(device, false, false);

        // Protected invisible input report: the read fails.
        conn.process_input_report(buf(&[0]), 1);
        assert_eq!(do_read(&conn).map(|outcome| outcome.0), Some(false));

        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        // Protected invisible output report: the write is blocked.
        assert_eq!(do_write(&conn, buf(&[0])), Some(false));
        // Unprotected invisible feature report: both feature calls succeed.
        assert_eq!(
            do_get_feature(&conn, 0).map(|outcome| outcome.0),
            Some(true)
        );
        assert_eq!(do_send_feature(&conn, buf(&[0])), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.FidoReportsInNestedCollectionBlocked`.
    #[test]
    fn fido_reports_in_nested_collection_blocked() {
        let env = Env::new(true);
        let device = env.descriptor_device(descriptors::vendor_with_nested_fido(), 0x1234, 0xabcd);
        assert_eq!(device.collections().len(), 1);
        assert_eq!(device.collections()[0].usage.usage_page, kPageVendor);
        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        conn.process_input_report(buf(&[1]), 1);
        assert!(take_next(&client).is_none());
        assert_eq!(do_write(&conn, buf(&[1])), Some(false));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.AllowFidoReportsAllowsFidoInNestedCollection`.
    #[test]
    fn allow_fido_reports_allows_fido_in_nested_collection() {
        let env = Env::new(true);
        let device = env.descriptor_device(descriptors::vendor_with_nested_fido(), 0x1234, 0xabcd);
        let conn = env.connect(device, false, true);

        conn.process_input_report(buf(&[1]), 1);
        assert_eq!(do_read(&conn).map(|outcome| outcome.0), Some(true));
        assert_eq!(do_write(&conn, buf(&[1])), Some(true));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.KeyboardReportsInNestedCollectionBlocked`.
    #[test]
    fn keyboard_reports_in_nested_collection_blocked() {
        let env = Env::new(true);
        let device =
            env.descriptor_device(descriptors::vendor_with_nested_keyboard(), 0x1234, 0xabcd);
        assert_eq!(device.collections().len(), 1);
        assert_eq!(device.collections()[0].usage.usage_page, kPageVendor);
        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        conn.process_input_report(buf(&[1]), 1);
        assert!(take_next(&client).is_none());

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.SiblingCollectionsWithoutReportIdsProtected`.
    #[test]
    fn sibling_collections_without_report_ids_protected() {
        let env = Env::new(true);
        // A vendor application collection, then an always-protected keyboard
        // collection, both with report 0.
        let vendor = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: 1,
                usage_page: kPageVendor,
            },
            collection_type: kHIDCollectionTypeApplication,
            input_reports: vec![HidReportDescription {
                report_id: 0,
                items: Vec::new(),
            }],
            ..Default::default()
        };
        let keyboard = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: kGenericDesktopKeyboard,
                usage_page: kPageGenericDesktop,
            },
            collection_type: kHIDCollectionTypeApplication,
            input_reports: vec![HidReportDescription {
                report_id: 0,
                items: Vec::new(),
            }],
            ..Default::default()
        };
        let mut device = env.collection_device(vendor, 1, 0, 0);
        let keyboard_device = env.collection_device(keyboard, 1, 0, 0);
        device.append_device_info(env.ctx(), &keyboard_device);
        assert!(!device.has_report_id());
        assert_eq!(device.collections().len(), 2);

        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        // The keyboard collection protects all report 0 input reports.
        conn.process_input_report(buf(&[0]), 1);
        assert!(take_next(&client).is_none());

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.SiblingCollectionsWithoutReportIdsUnprotected`.
    #[test]
    fn sibling_collections_without_report_ids_unprotected() {
        let env = Env::new(true);
        let vendor1 = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: 1,
                usage_page: kPageVendor,
            },
            collection_type: kHIDCollectionTypeApplication,
            input_reports: vec![HidReportDescription {
                report_id: 0,
                items: Vec::new(),
            }],
            ..Default::default()
        };
        let vendor2 = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: 2,
                usage_page: kPageVendor,
            },
            collection_type: kHIDCollectionTypeApplication,
            input_reports: vec![HidReportDescription {
                report_id: 0,
                items: Vec::new(),
            }],
            ..Default::default()
        };
        let mut device = env.collection_device(vendor1, 1, 0, 0);
        device.append_device_info(env.ctx(), &env.collection_device(vendor2, 1, 0, 0));
        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        let report = buf(&[0]);
        conn.process_input_report(Rc::clone(&report), 1);
        let (received, size) = take_next(&client).expect("the client gets the report");
        assert!(Rc::ptr_eq(&received, &report));
        assert_eq!(size, 1);

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.SiblingCollectionsWithSharedReportIdProtected`.
    #[test]
    fn sibling_collections_with_shared_report_id_protected() {
        let env = Env::new(true);
        // TLC 1 is Vendor (Usage Page 0xFF00, Usage 0x01, Report ID 1) and TLC 2
        // is Generic Desktop / Keyboard (Report ID 1).
        const LEADING_VENDOR_DESC: &[u8] = &[
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x01, 0x09, 0x01, 0x15, 0x00, 0x26,
            0xFF, 0x00, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, 0xC0, 0x05, 0x01, 0x09, 0x06, 0xA1,
            0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75,
            0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08, 0x81, 0x01, 0x95, 0x06, 0x75,
            0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x81, 0x00, 0xC0,
        ];
        let device = env.descriptor_device(LEADING_VENDOR_DESC, 0x1234, 0xabcd);
        assert!(device.has_report_id());
        assert_eq!(device.collections().len(), 2);
        assert_eq!(device.collections()[0].usage.usage_page, kPageVendor);
        assert_eq!(
            device.collections()[1].usage.usage_page,
            kPageGenericDesktop
        );
        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        conn.process_input_report(buf(&[1]), 1);
        assert!(take_next(&client).is_none());
        conn.close();
        assert!(conn.closed());

        // The opposite declaration order (keyboard first, then a vendor
        // collection with report ID 1) is blocked too.
        const TRAILING_VENDOR_DESC: &[u8] = &[
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7,
            0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08,
            0x81, 0x01, 0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07, 0x19, 0x00,
            0x29, 0x65, 0x81, 0x00, 0xC0, 0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x01,
            0x09, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, 0xC0,
        ];
        let device = env.descriptor_device(TRAILING_VENDOR_DESC, 0x1234, 0xabcd);
        assert!(device.has_report_id());
        assert_eq!(device.collections().len(), 2);
        let conn = env.connect(device, false, false);
        let client = Rc::new(TestClient::default());
        set_client(&conn, &client);

        conn.process_input_report(buf(&[1]), 1);
        assert!(take_next(&client).is_none());
        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.CollectionTypeAffectsProtection`.
    #[test]
    fn collection_type_affects_protection() {
        let env = Env::new(true);
        let report_id = 1;

        // Collection type Physical (0): the reports are not protected.
        let physical = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopKeyboard,
            kHIDCollectionTypePhysical,
            &[report_id],
            |collection, reports| collection.input_reports = reports,
            report_id,
        );
        let device = env.collection_device(physical, 1, 0, 0);
        let conn = env.connect(device, false, false);
        conn.process_input_report(buf(&[report_id]), 1);
        assert_eq!(do_read(&conn).map(|outcome| outcome.0), Some(true));
        conn.close();

        // Collection type Application (1): the reports are protected, so the
        // read stays pending.
        let application = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopKeyboard,
            kHIDCollectionTypeApplication,
            &[report_id],
            |collection, reports| collection.input_reports = reports,
            report_id,
        );
        let device = env.collection_device(application, 1, 0, 0);
        let conn = env.connect(device, false, false);
        conn.process_input_report(buf(&[report_id]), 1);
        assert!(do_read(&conn).is_none());
        conn.close();
    }

    /// `HidConnectionProtectedReportTest.OutputReportBufferTooLong`.
    #[test]
    fn output_report_buffer_too_long() {
        let env = Env::new(true);
        let report_id = 1;
        let collection = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopGamePad,
            kHIDCollectionTypeApplication,
            &[report_id],
            |collection, reports| collection.output_reports = reports,
            report_id,
        );
        let device = env.collection_device(collection, 0, 2, 0);
        let conn = env.connect(device, false, false);

        // A report ID and two bytes fit the maximum output report size of two.
        assert_eq!(do_write(&conn, buf(&[report_id, 0x01, 0x02])), Some(true));
        // A report ID and three bytes do not.
        assert_eq!(
            do_write(&conn, buf(&[report_id, 0x01, 0x02, 0x03])),
            Some(false)
        );

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.OutputReportBufferTooLongWithoutReportId`.
    #[test]
    fn output_report_buffer_too_long_without_report_id() {
        let env = Env::new(true);
        let collection = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopGamePad,
            kHIDCollectionTypeApplication,
            &[],
            |collection, reports| collection.output_reports = reports,
            0,
        );
        let device = env.collection_device(collection, 0, 2, 0);
        let conn = env.connect(device, false, false);

        assert_eq!(do_write(&conn, buf(&[0, 0x01, 0x02])), Some(true));
        assert_eq!(do_write(&conn, buf(&[0, 0x01, 0x02, 0x03])), Some(false));

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.FeatureReportBufferTooLong`.
    #[test]
    fn feature_report_buffer_too_long() {
        let env = Env::new(true);
        let report_id = 1;
        let collection = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopGamePad,
            kHIDCollectionTypeApplication,
            &[report_id],
            |collection, reports| collection.feature_reports = reports,
            report_id,
        );
        let device = env.collection_device(collection, 0, 0, 2);
        let conn = env.connect(device, false, false);

        assert_eq!(
            do_send_feature(&conn, buf(&[report_id, 0x01, 0x02])),
            Some(true)
        );
        assert_eq!(
            do_send_feature(&conn, buf(&[report_id, 0x01, 0x02, 0x03])),
            Some(false)
        );

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.FeatureReportBufferTooLongFeatureDisabled`.
    #[test]
    fn feature_report_buffer_too_long_feature_disabled() {
        let env = Env::new(false);
        let report_id = 1;
        let collection = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopGamePad,
            kHIDCollectionTypeApplication,
            &[report_id],
            |collection, reports| collection.feature_reports = reports,
            report_id,
        );
        let device = env.collection_device(collection, 0, 0, 2);
        let conn = env.connect(device, false, false);

        // With the size check off, an oversized buffer is permitted.
        assert_eq!(
            do_send_feature(&conn, buf(&[report_id, 0x01, 0x02, 0x03])),
            Some(true)
        );

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.FeatureReportBufferTooLongWithoutReportId`.
    #[test]
    fn feature_report_buffer_too_long_without_report_id() {
        let env = Env::new(true);
        let collection = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopGamePad,
            kHIDCollectionTypeApplication,
            &[],
            |collection, reports| collection.feature_reports = reports,
            0,
        );
        let device = env.collection_device(collection, 0, 0, 2);
        let conn = env.connect(device, false, false);

        assert_eq!(do_send_feature(&conn, buf(&[0, 0x01, 0x02])), Some(true));
        assert_eq!(
            do_send_feature(&conn, buf(&[0, 0x01, 0x02, 0x03])),
            Some(false)
        );

        conn.close();
        assert!(conn.closed());
    }

    /// `HidConnectionProtectedReportTest.FeatureReportBufferTooLongWithoutReportIdFeatureDisabled`.
    #[test]
    fn feature_report_buffer_too_long_without_report_id_feature_disabled() {
        let env = Env::new(false);
        let collection = collection_with_report(
            kPageGenericDesktop,
            kGenericDesktopGamePad,
            kHIDCollectionTypeApplication,
            &[],
            |collection, reports| collection.feature_reports = reports,
            0,
        );
        let device = env.collection_device(collection, 0, 0, 2);
        let conn = env.connect(device, false, false);

        assert_eq!(
            do_send_feature(&conn, buf(&[0, 0x01, 0x02, 0x03])),
            Some(true)
        );

        conn.close();
        assert!(conn.closed());
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/hid/hid_connection_impl.{h,cc}`.
//!
//! `HidConnectionImpl` handles the Mojo calls of one HID connection. It
//! delegates the work to [`HidConnection`], which does the checks and the
//! platform calls. Report bytes on the connection carry the report ID in their
//! first byte, and the Mojo calls carry it separately.
//!
//! The C++ class deletes itself when its receiver or watcher pipe disconnects.
//! Here the object is held by an `Rc`, which the pipe's disconnect handler
//! releases. The Mojo receiver is bound to a small target that holds only a
//! `Weak` to the object, so the pipe does not keep it alive by itself.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::device::public::mojom::hid::{
    HidConnection as MojomHidConnection, HidConnectionClient as MojomHidConnectionClient,
    HidConnectionWatcher,
};

use crate::hid_connection::{
    HidConnection, HidConnectionClient, PlatformHidConnection, RefCountedBytes,
};

/// The report bytes that a read or a feature report returns after the report
/// ID. The C++ takes `span(buffer).first(size).subspan(1)`: the bytes from the
/// second byte up to `size`. A `size` past the end of the buffer is cut to the
/// end here, where the C++ would fail a bounds check.
fn payload_after_report_id(buffer: &[u8], size: usize) -> Vec<u8> {
    let end = size.min(buffer.len());
    buffer.get(1..end).map(<[u8]>::to_vec).unwrap_or_default()
}

/// The reply of the Mojo `Read`: success, report ID and payload.
type MojomReadReply = Box<dyn FnOnce(bool, u8, Option<Vec<u8>>)>;
/// The reply of the Mojo `GetFeatureReport`: success and the report.
type MojomFeatureReply = Box<dyn FnOnce(bool, Option<Vec<u8>>)>;
/// The reply of the Mojo `Write` and `SendFeatureReport`: success.
type MojomWriteReply = Box<dyn FnOnce(bool)>;

/// `HidConnectionImpl`.
pub struct HidConnectionImpl<P: PlatformHidConnection + 'static> {
    /// `this` as a `Weak`, for the callbacks that must not run after the
    /// object is gone (the C++ uses `weak_factory_`).
    weak_self: Weak<Self>,
    /// `hid_connection_`: the connection that does the work.
    hid_connection: Rc<HidConnection<P>>,
    /// `client_`: the client that gets input reports.
    client: RefCell<Option<Remote<dyn MojomHidConnectionClient>>>,
    /// `watcher_`: when the remote side of it closes, the connection closes.
    watcher: RefCell<Option<Remote<dyn HidConnectionWatcher>>>,
    /// The receiver that delivers the calls of the remote side.
    receiver: RefCell<Option<Receiver<dyn MojomHidConnection>>>,
}

/// The target of the receiver. It holds only a `Weak` to the connection, so the
/// pipe does not keep the connection alive.
struct ReceiverTarget<P: PlatformHidConnection + 'static> {
    inner: Weak<HidConnectionImpl<P>>,
}

impl<P: PlatformHidConnection + 'static> MojomHidConnection for ReceiverTarget<P> {
    fn read(&self, callback: MojomReadReply) {
        if let Some(inner) = self.inner.upgrade() {
            inner.read(callback);
        }
    }

    fn write(&self, report_id: u8, buffer: Vec<u8>, callback: MojomWriteReply) {
        if let Some(inner) = self.inner.upgrade() {
            inner.write(report_id, buffer, callback);
        }
    }

    fn get_feature_report(&self, report_id: u8, callback: MojomFeatureReply) {
        if let Some(inner) = self.inner.upgrade() {
            inner.get_feature_report(report_id, callback);
        }
    }

    fn send_feature_report(&self, report_id: u8, buffer: Vec<u8>, callback: MojomWriteReply) {
        if let Some(inner) = self.inner.upgrade() {
            inner.send_feature_report(report_id, buffer, callback);
        }
    }
}

impl<P: PlatformHidConnection + 'static> HidConnectionImpl<P> {
    /// `HidConnectionImpl::Create`: makes a connection that is owned by its
    /// receiver and watcher. `connection_client`, when given, gets the input
    /// reports, and `watcher`, when given, closes the connection when it
    /// disconnects. Returns the object, which the caller may keep.
    pub fn create(
        connection: Rc<HidConnection<P>>,
        receiver: PendingReceiver<dyn MojomHidConnection>,
        connection_client: Option<PendingRemote<dyn MojomHidConnectionClient>>,
        watcher: Option<PendingRemote<dyn HidConnectionWatcher>>,
    ) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            hid_connection: connection,
            client: RefCell::new(None),
            watcher: RefCell::new(None),
            receiver: RefCell::new(None),
        });

        let target: Rc<dyn MojomHidConnection> = Rc::new(ReceiverTarget {
            inner: Rc::downgrade(&this),
        });
        let bound_receiver = receiver.bind(target);
        // The disconnect handler keeps the object alive until a pipe closes,
        // as the C++ object owns itself through its receiver and watcher.
        let owner = Rc::clone(&this);
        bound_receiver.set_disconnect_handler(move || owner.on_pipe_closed());
        *this.receiver.borrow_mut() = Some(bound_receiver);

        if let Some(connection_client) = connection_client {
            let client_weak: Weak<dyn HidConnectionClient> = Rc::downgrade(&this) as _;
            this.hid_connection.set_client(Some(client_weak));
            *this.client.borrow_mut() = Some(connection_client.bind());
        }

        if let Some(watcher) = watcher {
            let watcher = watcher.bind();
            let owner = Rc::clone(&this);
            watcher.set_disconnect_handler(move || owner.on_pipe_closed());
            *this.watcher.borrow_mut() = Some(watcher);
        }

        this
    }

    /// Runs when the receiver or the watcher pipe disconnects. The C++ object
    /// deletes itself then: here the connection is closed, and the pipe ends
    /// and the client are dropped. Dropping the pipe ends releases the
    /// disconnect handlers, which hold the last references to this object.
    fn on_pipe_closed(&self) {
        self.hid_connection.set_client(None);
        if !self.hid_connection.closed() {
            self.hid_connection.close();
        }
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
        let watcher = self.watcher.borrow_mut().take();
        drop(watcher);
        let client = self.client.borrow_mut().take();
        drop(client);
    }

    /// `Read(callback)` of the Mojo interface.
    fn read(&self, callback: MojomReadReply) {
        let weak = self.weak_self.clone();
        self.hid_connection
            .read(Box::new(move |success, buffer, size| {
                if weak.upgrade().is_none() {
                    return;
                }
                Self::on_read(callback, success, buffer, size);
            }));
    }

    /// `OnRead`: passes the report ID and the payload to the caller, or fails.
    fn on_read(
        callback: MojomReadReply,
        success: bool,
        buffer: Option<RefCountedBytes>,
        size: usize,
    ) {
        let Some(buffer) = buffer.filter(|_| success) else {
            callback(false, 0, None);
            return;
        };
        let data = payload_after_report_id(&buffer, size);
        let report_id = buffer.first().copied().unwrap_or(0);
        callback(true, report_id, Some(data));
    }

    /// `Write(report_id, buffer, callback)` of the Mojo interface.
    fn write(&self, report_id: u8, buffer: Vec<u8>, callback: MojomWriteReply) {
        let io_buffer = Self::with_report_id(report_id, &buffer);
        let weak = self.weak_self.clone();
        self.hid_connection.write(
            io_buffer,
            Box::new(move |success| {
                if weak.upgrade().is_some() {
                    callback(success);
                }
            }),
        );
    }

    /// `GetFeatureReport(report_id, callback)` of the Mojo interface.
    fn get_feature_report(&self, report_id: u8, callback: MojomFeatureReply) {
        let weak = self.weak_self.clone();
        self.hid_connection.get_feature_report(
            report_id,
            Box::new(move |success, buffer, size| {
                if weak.upgrade().is_none() {
                    return;
                }
                Self::on_get_feature_report(callback, success, buffer, size);
            }),
        );
    }

    /// `OnGetFeatureReport`: passes the whole buffer, the report ID included.
    fn on_get_feature_report(
        callback: MojomFeatureReply,
        success: bool,
        buffer: Option<RefCountedBytes>,
        size: usize,
    ) {
        let Some(buffer) = buffer.filter(|_| success) else {
            callback(false, None);
            return;
        };
        let end = size.min(buffer.len());
        let data = buffer.get(..end).map(<[u8]>::to_vec).unwrap_or_default();
        callback(true, Some(data));
    }

    /// `SendFeatureReport(report_id, buffer, callback)` of the Mojo interface.
    fn send_feature_report(&self, report_id: u8, buffer: Vec<u8>, callback: MojomWriteReply) {
        let io_buffer = Self::with_report_id(report_id, &buffer);
        let weak = self.weak_self.clone();
        self.hid_connection.send_feature_report(
            io_buffer,
            Box::new(move |success| {
                if weak.upgrade().is_some() {
                    callback(success);
                }
            }),
        );
    }

    /// The report ID followed by `buffer`, as the connection expects it.
    fn with_report_id(report_id: u8, buffer: &[u8]) -> RefCountedBytes {
        let mut bytes = Vec::with_capacity(buffer.len() + 1);
        bytes.push(report_id);
        bytes.extend_from_slice(buffer);
        Rc::new(bytes)
    }
}

impl<P: PlatformHidConnection + 'static> HidConnectionClient for HidConnectionImpl<P> {
    /// `OnInputReport(buffer, size)`: sends the report ID and the payload to
    /// the client.
    fn on_input_report(&self, buffer: RefCountedBytes, size: usize) {
        let data = payload_after_report_id(&buffer, size);
        let report_id = buffer.first().copied().unwrap_or(0);
        if let Some(client) = self.client.borrow().as_ref() {
            client.call(move |client| client.on_input_report(report_id, data));
        }
    }
}

impl<P: PlatformHidConnection + 'static> Drop for HidConnectionImpl<P> {
    /// `~HidConnectionImpl`: removes the client and closes the connection.
    fn drop(&mut self) {
        self.hid_connection.set_client(None);
        if !self.hid_connection.closed() {
            self.hid_connection.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid_connection::{ReadCallback, WriteCallback};
    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::FeatureList;
    use chromium_base::task::TaskQueue;
    use chromium_base::token::TestRandom;
    use chromium_mojom::bindings::pipe;
    use chromium_mojom::services::device::public::mojom::hid::{
        HidBusType, HidCollectionInfo, HidUsageAndPage,
    };
    use services_device_s6::hid_blocklist::HidBlocklist;
    use services_device_s6::hid_device_info::{BlocklistContext, HidDeviceInfo};
    use services_webnn_s1::device_features::HID_VALIDATE_FEATURE_REPORT_SIZE;
    use std::cell::Cell;
    use std::collections::VecDeque;

    /// `kTestReportId`: the report ID of the reports of the test device.
    const TEST_REPORT_ID: u8 = 0x42;
    /// `kMaxReportSizeBytes`: the largest input, output and feature report.
    const MAX_REPORT_SIZE: usize = 10;
    /// The reply of `Read`: success, report ID and payload.
    type ReadOutcome = (bool, u8, Option<Vec<u8>>);
    /// The reply of `GetFeatureReport`: success and report.
    type FeatureOutcome = (bool, Option<Vec<u8>>);

    /// What the platform operations of the mock connection got.
    #[derive(Default)]
    struct PlatformCalls {
        writes: RefCell<Vec<RefCountedBytes>>,
        feature_gets: RefCell<Vec<u8>>,
        feature_sends: RefCell<Vec<RefCountedBytes>>,
    }

    /// `MockHidConnection`: the platform operations succeed and keep what they got.
    struct MockPlatform {
        calls: Rc<PlatformCalls>,
    }

    impl PlatformHidConnection for MockPlatform {
        fn platform_close(&self) {}

        fn platform_write(&self, buffer: RefCountedBytes, callback: WriteCallback) {
            self.calls.writes.borrow_mut().push(buffer);
            callback(true);
        }

        fn platform_get_feature_report(&self, report_id: u8, callback: ReadCallback) {
            self.calls.feature_gets.borrow_mut().push(report_id);
            let buffer = Rc::new(vec![report_id]);
            let size = buffer.len();
            callback(true, Some(buffer), size);
        }

        fn platform_send_feature_report(&self, buffer: RefCountedBytes, callback: WriteCallback) {
            self.calls.feature_sends.borrow_mut().push(buffer);
            callback(true);
        }
    }

    /// The client of the connection: it keeps the input reports that it gets.
    #[derive(Default)]
    struct ClientTarget {
        reports: RefCell<VecDeque<(u8, Vec<u8>)>>,
    }

    impl MojomHidConnectionClient for ClientTarget {
        fn on_input_report(&self, report_id: u8, buffer: Vec<u8>) {
            self.reports.borrow_mut().push_back((report_id, buffer));
        }
    }

    /// The watcher of the connection. It has no calls of its own.
    struct WatcherTarget;

    impl HidConnectionWatcher for WatcherTarget {}

    /// The objects that one test makes: the queue, the mojo pipes and the
    /// connection, which the test also holds.
    struct Harness {
        queue: TaskQueue,
        calls: Rc<PlatformCalls>,
        conn: Rc<HidConnection<MockPlatform>>,
        hid: Remote<dyn MojomHidConnection>,
        /// The receiving end of the client pipe, kept alive by the test.
        client: Option<(Receiver<dyn MojomHidConnectionClient>, Rc<ClientTarget>)>,
    }

    impl Harness {
        /// Runs the posted calls, until nothing is left to run.
        fn run(&self) {
            self.queue.run_until_idle();
        }

        /// `Write(report_id, buffer, callback)`; `None` if no reply came.
        fn write(&self, report_id: u8, buffer: Vec<u8>) -> Option<bool> {
            let result: Rc<Cell<Option<bool>>> = Rc::default();
            let sink = Rc::clone(&result);
            self.hid.call(move |hid| {
                hid.write(report_id, buffer, Box::new(move |ok| sink.set(Some(ok))));
            });
            self.run();
            result.get()
        }

        /// `Read(callback)`; `None` if no reply came.
        fn read(&self) -> Option<ReadOutcome> {
            let result: Rc<RefCell<Option<ReadOutcome>>> = Rc::default();
            let sink = Rc::clone(&result);
            self.hid.call(move |hid| {
                hid.read(Box::new(move |ok, report_id, data| {
                    *sink.borrow_mut() = Some((ok, report_id, data));
                }));
            });
            self.run();
            result.take()
        }

        /// `GetFeatureReport(report_id, callback)`; `None` if no reply came.
        fn get_feature_report(&self, report_id: u8) -> Option<FeatureOutcome> {
            let result: Rc<RefCell<Option<FeatureOutcome>>> = Rc::default();
            let sink = Rc::clone(&result);
            self.hid.call(move |hid| {
                hid.get_feature_report(
                    report_id,
                    Box::new(move |ok, data| *sink.borrow_mut() = Some((ok, data))),
                );
            });
            self.run();
            result.take()
        }

        /// `SendFeatureReport(report_id, buffer, callback)`; `None` if no reply came.
        fn send_feature_report(&self, report_id: u8, buffer: Vec<u8>) -> Option<bool> {
            let result: Rc<Cell<Option<bool>>> = Rc::default();
            let sink = Rc::clone(&result);
            self.hid.call(move |hid| {
                hid.send_feature_report(report_id, buffer, Box::new(move |ok| sink.set(Some(ok))));
            });
            self.run();
            result.get()
        }

        /// The next input report that the client got.
        fn next_client_report(&self) -> Option<(u8, Vec<u8>)> {
            self.run();
            let (_, target) = self.client.as_ref()?;
            target.reports.borrow_mut().pop_front()
        }

        /// Drops the test's end of the connection. The C++ object then deletes
        /// itself, which closes the connection.
        fn finish(self) {
            let Harness {
                queue, conn, hid, ..
            } = self;
            drop(hid);
            queue.run_until_idle();
            assert!(conn.closed());
        }
    }

    /// `CreateTestDevice()`: a device with one report ID, and reports of
    /// `MAX_REPORT_SIZE` bytes in each direction.
    fn create_test_device(features: &FeatureList) -> HidDeviceInfo {
        let blocklist = HidBlocklist::new(features);
        let command_line = CommandLine::default();
        let random = TestRandom(Cell::new(1));
        let collection = HidCollectionInfo {
            usage: HidUsageAndPage {
                usage: 0,
                usage_page: 0,
            },
            report_ids: vec![TEST_REPORT_ID],
            ..Default::default()
        };
        HidDeviceInfo::from_collection(
            BlocklistContext {
                blocklist: &blocklist,
                command_line: &command_line,
                features,
            },
            &random,
            "123".to_owned(),
            "1",
            "interface id",
            0x1234,
            0xabcd,
            "product name",
            "serial number",
            HidBusType::kHIDBusTypeUSB,
            collection,
            MAX_REPORT_SIZE,
            MAX_REPORT_SIZE,
            MAX_REPORT_SIZE,
        )
    }

    /// `CreateTestReportBuffer(report_id, size)`: byte 0 is the report ID, and
    /// byte `i` is `i`.
    fn create_test_report_buffer(report_id: u8, size: usize) -> Vec<u8> {
        let mut buffer = vec![0u8; size];
        if let Some(first) = buffer.first_mut() {
            *first = report_id;
        }
        for (i, byte) in buffer.iter_mut().enumerate().skip(1) {
            *byte = u8::try_from(i).unwrap_or(u8::MAX);
        }
        buffer
    }

    /// `CreateHidConnection(with_connection_client)`, with the feature size check on
    /// or off. The impl is owned by its pipes, as in C++.
    fn create_harness(with_client: bool, validate_feature_report_size: bool) -> Harness {
        let mut features = FeatureList::default();
        features.set_enabled(
            &HID_VALIDATE_FEATURE_REPORT_SIZE,
            validate_feature_report_size,
        );
        let queue = TaskQueue::default();
        let calls = Rc::new(PlatformCalls::default());
        let conn = Rc::new(HidConnection::new(
            MockPlatform {
                calls: Rc::clone(&calls),
            },
            Rc::new(create_test_device(&features)),
            false,
            false,
            features,
        ));

        let (client_pending, client) = if with_client {
            let (pending, receiver) = pipe::<dyn MojomHidConnectionClient>(&queue);
            let target = Rc::new(ClientTarget::default());
            let dyn_target: Rc<dyn MojomHidConnectionClient> = target.clone();
            (Some(pending), Some((receiver.bind(dyn_target), target)))
        } else {
            (None, None)
        };

        let (hid_pending, hid_receiver) = pipe::<dyn MojomHidConnection>(&queue);
        let hid = hid_pending.bind();
        HidConnectionImpl::create(Rc::clone(&conn), hid_receiver, client_pending, None);
        Harness {
            queue,
            calls,
            conn,
            hid,
            client,
        }
    }

    /// `HidConnectionImplTest.ReadWrite`.
    #[test]
    fn read_write() {
        let h = create_harness(false, true);
        let buffer_vec = create_test_report_buffer(TEST_REPORT_ID, MAX_REPORT_SIZE);

        // An output report (host to device).
        assert_eq!(h.write(TEST_REPORT_ID, buffer_vec.clone()), Some(true));
        assert_eq!(h.calls.writes.borrow().len(), 1);

        // An input report (device to host), then the read of it.
        let buffer = Rc::new(buffer_vec.clone());
        h.conn
            .process_input_report(Rc::clone(&buffer), buffer.len());
        let (ok, report_id, data) = h.read().expect("the read completes");
        assert!(ok);
        assert_eq!(report_id, TEST_REPORT_ID);
        assert_eq!(data.as_deref(), Some(&buffer_vec[1..]));
        h.finish();
    }

    /// `HidConnectionImplTest.ReadWriteWithConnectionClient`.
    #[test]
    fn read_write_with_connection_client() {
        let h = create_harness(true, true);
        let buffer_vec = create_test_report_buffer(TEST_REPORT_ID, MAX_REPORT_SIZE);
        assert_eq!(h.write(TEST_REPORT_ID, buffer_vec.clone()), Some(true));
        assert_eq!(h.calls.writes.borrow().len(), 1);

        let buffer = Rc::new(buffer_vec.clone());
        h.conn
            .process_input_report(Rc::clone(&buffer), buffer.len());
        let (report_id, in_buffer) = h.next_client_report().expect("the client gets the report");
        assert_eq!(report_id, TEST_REPORT_ID);
        assert_eq!(in_buffer, buffer_vec[1..]);
        h.finish();
    }

    /// `HidConnectionImplTest.DestroyWithPendingInputReport`.
    #[test]
    fn destroy_with_pending_input_report() {
        let h = create_harness(false, true);
        let buffer = Rc::new(create_test_report_buffer(TEST_REPORT_ID, MAX_REPORT_SIZE));
        h.conn
            .process_input_report(Rc::clone(&buffer), buffer.len());
        // Destroy the connection without reading the report.
        h.finish();
    }

    /// `HidConnectionImplTest.DestroyWithPendingRead`.
    #[test]
    fn destroy_with_pending_read() {
        let h = create_harness(false, true);
        // The read waits for an input report, which never comes.
        h.hid.call(|hid| hid.read(Box::new(|_, _, _| {})));
        h.run();
        h.finish();
    }

    /// `HidConnectionImplTest.WatcherClosedWhenHidConnectionClosed`.
    #[test]
    fn watcher_closed_when_hid_connection_closed() {
        let queue = TaskQueue::default();
        let (watcher_pending, watcher_receiver) = pipe::<dyn HidConnectionWatcher>(&queue);
        // The watcher end stays open while the test holds its receiver.
        let watcher_closed = Rc::new(Cell::new(false));
        let watcher_bound = watcher_receiver.bind(Rc::new(WatcherTarget));
        let flag = Rc::clone(&watcher_closed);
        watcher_bound.set_disconnect_handler(move || flag.set(true));

        let (hid_pending, hid_receiver) = pipe::<dyn MojomHidConnection>(&queue);
        let hid = hid_pending.bind();
        let features = FeatureList::default();
        let conn = Rc::new(HidConnection::new(
            MockPlatform {
                calls: Rc::new(PlatformCalls::default()),
            },
            Rc::new(create_test_device(&features)),
            false,
            false,
            features,
        ));
        HidConnectionImpl::create(conn, hid_receiver, None, Some(watcher_pending));
        queue.run_until_idle();
        assert!(hid.is_connected());
        assert!(!watcher_closed.get());

        // When the HID connection is closed, the watcher connection is closed.
        drop(hid);
        queue.run_until_idle();
        assert!(watcher_closed.get());
        drop(watcher_bound);
    }

    /// `HidConnectionImplTest.HidConnectionClosedWhenWatcherClosed`.
    #[test]
    fn hid_connection_closed_when_watcher_closed() {
        let queue = TaskQueue::default();
        let (watcher_pending, watcher_receiver) = pipe::<dyn HidConnectionWatcher>(&queue);
        let watcher_bound = watcher_receiver.bind(Rc::new(WatcherTarget));

        let (hid_pending, hid_receiver) = pipe::<dyn MojomHidConnection>(&queue);
        let hid = hid_pending.bind();
        let features = FeatureList::default();
        let conn = Rc::new(HidConnection::new(
            MockPlatform {
                calls: Rc::new(PlatformCalls::default()),
            },
            Rc::new(create_test_device(&features)),
            false,
            false,
            features,
        ));
        HidConnectionImpl::create(Rc::clone(&conn), hid_receiver, None, Some(watcher_pending));
        queue.run_until_idle();
        assert!(hid.is_connected());

        // When the watcher connection is closed, the HID connection is closed too.
        drop(watcher_bound);
        queue.run_until_idle();
        assert!(!hid.is_connected());
        assert!(conn.closed());
    }

    /// `HidConnectionImplTest.ReadZeroLengthInputReport`.
    #[test]
    fn read_zero_length_input_report() {
        let h = create_harness(false, true);
        let buffer = Rc::new(create_test_report_buffer(TEST_REPORT_ID, 1));
        h.conn.process_input_report(Rc::clone(&buffer), 1);
        let (ok, report_id, data) = h.read().expect("the read completes");
        assert!(ok);
        assert_eq!(report_id, TEST_REPORT_ID);
        assert_eq!(data, Some(Vec::new()));
        h.finish();
    }

    /// `HidConnectionImplTest.ReadZeroLengthInputReportWithClient`.
    #[test]
    fn read_zero_length_input_report_with_client() {
        let h = create_harness(true, true);
        let buffer = Rc::new(create_test_report_buffer(TEST_REPORT_ID, 1));
        h.conn.process_input_report(Rc::clone(&buffer), 1);
        let (report_id, in_buffer) = h.next_client_report().expect("the client gets the report");
        assert_eq!(report_id, TEST_REPORT_ID);
        assert!(in_buffer.is_empty());
        h.finish();
    }

    /// `HidConnectionImplTest.WriteZeroLengthOutputReport`.
    #[test]
    fn write_zero_length_output_report() {
        let h = create_harness(false, true);
        assert_eq!(h.write(TEST_REPORT_ID, Vec::new()), Some(true));
        assert_eq!(h.calls.writes.borrow().len(), 1);
        h.finish();
    }

    /// `HidConnectionImplTest.ReadZeroLengthFeatureReport`.
    #[test]
    fn read_zero_length_feature_report() {
        let h = create_harness(false, true);
        let (ok, data) = h
            .get_feature_report(TEST_REPORT_ID)
            .expect("the call completes");
        assert!(ok);
        assert_eq!(data.map(|bytes| bytes.len()), Some(1));
        h.finish();
    }

    /// `HidConnectionImplTest.WriteZeroLengthFeatureReport`.
    #[test]
    fn write_zero_length_feature_report() {
        let h = create_harness(false, true);
        assert_eq!(
            h.send_feature_report(TEST_REPORT_ID, Vec::new()),
            Some(true)
        );
        let sends = h.calls.feature_sends.borrow();
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].as_slice(), &[TEST_REPORT_ID]);
        drop(sends);
        h.finish();
    }

    /// `HidConnectionImplTest.WriteOutputReportBufferTooLong`.
    #[test]
    fn write_output_report_buffer_too_long() {
        let h = create_harness(false, true);
        // The report ID and 11 bytes are one byte more than the device takes.
        let too_long = vec![0x42; MAX_REPORT_SIZE + 1];
        assert_eq!(h.write(TEST_REPORT_ID, too_long), Some(false));
        assert!(h.calls.writes.borrow().is_empty());
        h.finish();
    }

    /// `HidConnectionImplTest.SendFeatureReport`.
    #[test]
    fn send_feature_report() {
        let h = create_harness(false, true);
        let buffer = vec![0x42; MAX_REPORT_SIZE];
        assert_eq!(h.send_feature_report(TEST_REPORT_ID, buffer), Some(true));
        let sends = h.calls.feature_sends.borrow();
        assert_eq!(sends.len(), 1);
        assert_eq!(sends[0].len(), MAX_REPORT_SIZE + 1);
        assert_eq!(sends[0].first(), Some(&TEST_REPORT_ID));
        drop(sends);
        h.finish();
    }

    /// `HidConnectionImplTest.SendFeatureReportBufferTooLong`.
    #[test]
    fn send_feature_report_buffer_too_long() {
        let h = create_harness(false, true);
        let too_long = vec![0x42; MAX_REPORT_SIZE + 1];
        assert_eq!(h.send_feature_report(TEST_REPORT_ID, too_long), Some(false));
        assert!(h.calls.feature_sends.borrow().is_empty());
        h.finish();
    }

    /// `HidConnectionImplTest.SendFeatureReportBufferTooLongFeatureDisabled`.
    #[test]
    fn send_feature_report_buffer_too_long_feature_disabled() {
        let h = create_harness(false, false);
        let too_long = vec![0x42; MAX_REPORT_SIZE + 1];
        assert_eq!(h.send_feature_report(TEST_REPORT_ID, too_long), Some(true));
        h.finish();
    }
}

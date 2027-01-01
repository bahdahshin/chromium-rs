// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/client/report_queue.h` and `.cc`.
//!
//! `ReportQueue` is a trait. Its `Enqueue` overloads are the methods
//! [`ReportQueue::enqueue_string`], [`ReportQueue::enqueue_dict`] and
//! [`ReportQueue::enqueue_proto`].

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::reporting::proto::synced::record_constants::{
    Destination, Priority,
};
use chromium_proto::wire::Message;
use components_reporting_s1::status::{error, Status};
use components_skills_s1::statusor::{ErrorStatus, StatusOr};

/// `ReportQueue::kEnqueueMetricsName`.
pub const ENQUEUE_METRICS_NAME: &str = "Browser.ERP.EventEnqueueResult";

/// `ReportQueue::kEnqueueFailedDestinationMetricsName`.
pub const ENQUEUE_FAILED_DESTINATION_METRICS_NAME: &str = "Browser.ERP.EnqueueFailureDestination";

/// `ReportQueue::kEnqueueSuccessDestinationMetricsName`.
pub const ENQUEUE_SUCCESS_DESTINATION_METRICS_NAME: &str = "Browser.ERP.EnqueueSuccessDestination";

/// `Destination_ARRAYSIZE`: one past the largest value of `Destination`, as
/// the generated C++ enum has it.
pub const DESTINATION_ARRAYSIZE: i64 = 45;

/// `ReportQueue::RecordProducer`: produces the data to be added to the
/// storage. Called asynchronously.
pub type RecordProducer = Box<dyn FnOnce() -> StatusOr<Vec<u8>>>;

/// `ReportQueue::EnqueueCallback`: called on the completion of any `Enqueue`.
pub type EnqueueCallback = Box<dyn FnOnce(Status)>;

/// `ReportQueue::FlushCallback`: called on the completion of `Flush`.
pub type FlushCallback = Box<dyn FnOnce(Status)>;

/// The callback of `ReportQueue::PrepareToAttachActualQueue`: attaches the
/// actual queue to a speculative one.
pub type AttachActualQueueCallback = Box<dyn FnOnce(StatusOr<Box<dyn ReportQueue>>)>;

/// `ReportQueue::SpeculativeConfigSettings`: the settings of a speculative
/// queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeculativeConfigSettings {
    /// The destination of the queue.
    pub destination: Destination,
}

impl Default for SpeculativeConfigSettings {
    fn default() -> Self {
        Self {
            destination: Destination::UNDEFINED_DESTINATION,
        }
    }
}

/// A protobuf record, as `google::protobuf::MessageLite`: it can be
/// serialized to bytes. Every [`Message`] is one.
pub trait SerializableRecord {
    /// `SerializeToString`: the bytes of the record. Returns `None` if the
    /// record cannot be serialized.
    fn serialize_to_string(&self) -> Option<Vec<u8>>;
}

impl<T: Message> SerializableRecord for T {
    /// Like `SerializeToString`, this fails if a required field is unset.
    fn serialize_to_string(&self) -> Option<Vec<u8>> {
        self.is_initialized().then(|| self.encode())
    }
}

/// `ReportQueue`: stores and delivers records to the handler of a
/// destination. A queue is created by `ReportQueueProvider`.
///
/// The `Enqueue` methods are provided methods, which are the C++ overloads.
/// `add_produced_record` is the private virtual method of the C++ class: it
/// should only be used by implementations of this trait.
pub trait ReportQueue {
    /// The histograms that the queue records into. Stands for the global
    /// histogram functions of the C++.
    fn histograms(&self) -> &Histograms;

    /// Initiates upload of collected records according to the priority.
    /// Called usually for a queue with an infinite or very large upload
    /// period. Multiple `flush` calls can safely run in parallel.
    fn flush(&mut self, priority: Priority, callback: FlushCallback);

    /// Prepares a callback to attach actual queue to the speculative. Only a
    /// speculative queue implements it; a regular one panics, as the C++
    /// `CHECK`s.
    #[must_use]
    fn prepare_to_attach_actual_queue(&self) -> AttachActualQueueCallback;

    /// Returns the reporting destination used to configure the report queue.
    fn get_destination(&self) -> Destination;

    /// Invokes `record_producer` and posts resulting data to the queue
    /// storage. `record_producer` is expected to be called asynchronously.
    fn add_produced_record(
        &self,
        record_producer: RecordProducer,
        priority: Priority,
        callback: EnqueueCallback,
    );

    /// `Enqueue(std::string record, ...)`: `record` is sent with no
    /// conversion.
    fn enqueue_string(&self, record: Vec<u8>, priority: Priority, callback: EnqueueCallback) {
        self.add_produced_record(
            Box::new(move || Ok(record)),
            priority,
            enqueue_responded_callback(self, callback),
        );
    }

    /// `Enqueue(base::DictValue record, ...)`: `record` is converted to a
    /// JSON string with `JSONWriter::Write`.
    fn enqueue_dict(&self, record: Dict, priority: Priority, callback: EnqueueCallback) {
        self.add_produced_record(
            Box::new(move || value_to_json(record)),
            priority,
            enqueue_responded_callback(self, callback),
        );
    }

    /// `Enqueue(std::unique_ptr<const MessageLite> record, ...)`: `record` is
    /// serialized with `SerializeToString()`. The handler converts it back.
    fn enqueue_proto(
        &self,
        record: Box<dyn SerializableRecord>,
        priority: Priority,
        callback: EnqueueCallback,
    ) {
        self.add_produced_record(
            Box::new(move || proto_to_string(record.as_ref())),
            priority,
            enqueue_responded_callback(self, callback),
        );
    }
}

/// `ValueToJson`: the JSON text of the record.
fn value_to_json(record: Dict) -> StatusOr<Vec<u8>> {
    let json = Value::Dict(record).to_json();
    Ok(json.into_bytes())
}

/// `ProtoToString`: the serialized record.
fn proto_to_string(record: &dyn SerializableRecord) -> StatusOr<Vec<u8>> {
    match record.serialize_to_string() {
        Some(bytes) => Ok(bytes),
        None => Err(ErrorStatus::new(Status::new(
            error::INVALID_ARGUMENT,
            "Unabled to serialize record to string. Most likely due to unset required fields.",
        ))),
    }
}

/// `EnqueueResponded`, bound with the callback and the destination: records
/// the result of the enqueue in the histograms, then runs the callback.
///
/// The histograms are those of `queue`, and the destination is the one of the
/// queue when the enqueue was started.
fn enqueue_responded_callback<Q: ReportQueue + ?Sized>(
    queue: &Q,
    callback: EnqueueCallback,
) -> EnqueueCallback {
    let histograms = queue.histograms().clone();
    let destination = queue.get_destination();
    Box::new(move |status: Status| {
        enqueue_responded(&histograms, callback, destination, status);
    })
}

/// `EnqueueResponded`: logs the overall enqueue error status, the error status
/// for the destination, and whether the enqueue succeeded for the destination,
/// then runs `callback`.
fn enqueue_responded(
    histograms: &Histograms,
    callback: EnqueueCallback,
    destination: Destination,
    status: Status,
) {
    // Log the overall enqueue error status. Gives us insight to how the ERP is
    // performing in general.
    histograms.record(ENQUEUE_METRICS_NAME, i64::from(status.code()));

    // Log the type of enqueue error (if any) for this destination. Gives us
    // insights as to what types of errors this destination experiences.
    histograms.record(
        &format!("{}.{}", ENQUEUE_METRICS_NAME, destination.name()),
        i64::from(status.code()),
    );

    // Log whether the enqueue succeeded or failed for this destination. Gives us
    // insight as to whether one destination experiences more failures than
    // others.
    let enqueue_destination_metrics_name = if status.ok() {
        ENQUEUE_SUCCESS_DESTINATION_METRICS_NAME
    } else {
        ENQUEUE_FAILED_DESTINATION_METRICS_NAME
    };
    histograms.record(enqueue_destination_metrics_name, i64::from(destination.0));
    callback(status);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A queue that stores the records that are enqueued, in memory, and
    /// runs each producer at once.
    struct FakeQueue {
        histograms: Histograms,
        destination: Destination,
        stored: Rc<RefCell<Vec<Vec<u8>>>>,
    }

    impl ReportQueue for FakeQueue {
        fn histograms(&self) -> &Histograms {
            &self.histograms
        }

        fn flush(&mut self, _priority: Priority, callback: FlushCallback) {
            callback(Status::status_ok().clone());
        }

        fn prepare_to_attach_actual_queue(&self) -> AttachActualQueueCallback {
            Box::new(|_| {})
        }

        fn get_destination(&self) -> Destination {
            self.destination
        }

        fn add_produced_record(
            &self,
            record_producer: RecordProducer,
            _priority: Priority,
            callback: EnqueueCallback,
        ) {
            match record_producer() {
                Ok(bytes) => {
                    self.stored.borrow_mut().push(bytes);
                    callback(Status::status_ok().clone());
                }
                Err(status) => callback(status.into_status()),
            }
        }
    }

    fn fake_queue(destination: Destination) -> (FakeQueue, Rc<RefCell<Vec<Vec<u8>>>>) {
        let stored = Rc::new(RefCell::new(Vec::new()));
        (
            FakeQueue {
                histograms: Histograms::default(),
                destination,
                stored: Rc::clone(&stored),
            },
            stored,
        )
    }

    #[test]
    fn enqueue_string_stores_the_bytes_and_records_success() {
        let (queue, stored) = fake_queue(Destination::UPLOAD_EVENTS);
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        queue.enqueue_string(
            b"\xff\x00abc".to_vec(),
            Priority::IMMEDIATE,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert_eq!(vec![b"\xff\x00abc".to_vec()], *stored.borrow());
        assert!(result.borrow().as_ref().is_some_and(|s| s.ok()));
        assert_eq!(
            1,
            queue
                .histograms()
                .count(ENQUEUE_SUCCESS_DESTINATION_METRICS_NAME, 1)
        );
        assert_eq!(
            1,
            queue
                .histograms()
                .count(ENQUEUE_METRICS_NAME, i64::from(error::OK))
        );
    }

    #[test]
    fn enqueue_dict_stores_the_json_text() {
        let (queue, stored) = fake_queue(Destination::UPLOAD_EVENTS);
        let mut dict = Dict::new();
        dict.insert("key".to_string(), Value::Int(3));
        queue.enqueue_dict(dict, Priority::SLOW_BATCH, Box::new(|_| {}));
        assert_eq!(vec![br#"{"key":3}"#.to_vec()], *stored.borrow());
    }

    /// A record that cannot be serialized, such as one with unset required
    /// fields.
    struct UnserializableRecord;

    impl SerializableRecord for UnserializableRecord {
        fn serialize_to_string(&self) -> Option<Vec<u8>> {
            None
        }
    }

    #[test]
    fn enqueue_proto_records_the_failure_of_the_destination() {
        let (queue, stored) = fake_queue(Destination::WEB_PROTECT);
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        queue.enqueue_proto(
            Box::new(UnserializableRecord),
            Priority::IMMEDIATE,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert!(stored.borrow().is_empty());
        assert_eq!(
            Some(error::INVALID_ARGUMENT),
            result.borrow().as_ref().map(|s: &Status| s.code())
        );
        assert_eq!(
            1,
            queue
                .histograms()
                .count(ENQUEUE_FAILED_DESTINATION_METRICS_NAME, 3)
        );
        assert_eq!(
            1,
            queue.histograms().count(
                "Browser.ERP.EventEnqueueResult.WEB_PROTECT",
                i64::from(error::INVALID_ARGUMENT)
            )
        );
    }

    #[test]
    fn enqueue_string_records_the_failure_of_a_producer() {
        let (queue, _stored) = fake_queue(Destination::WEB_PROTECT);
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        // A producer that fails: the status is the one of the producer.
        queue.add_produced_record(
            Box::new(|| Err(ErrorStatus::new(Status::new(error::DATA_LOSS, "lost")))),
            Priority::IMMEDIATE,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert_eq!(
            Some(error::DATA_LOSS),
            result.borrow().as_ref().map(|s: &Status| s.code())
        );
    }

    /// A queue whose enqueues all fail with a cancelled status, as the mock of
    /// the C++ test does.
    struct CancelledQueue {
        histograms: Histograms,
        destination: Destination,
    }

    impl ReportQueue for CancelledQueue {
        fn histograms(&self) -> &Histograms {
            &self.histograms
        }

        fn flush(&mut self, _priority: Priority, callback: FlushCallback) {
            callback(Status::status_ok().clone());
        }

        fn prepare_to_attach_actual_queue(&self) -> AttachActualQueueCallback {
            Box::new(|_| {})
        }

        fn get_destination(&self) -> Destination {
            self.destination
        }

        fn add_produced_record(
            &self,
            _record_producer: RecordProducer,
            _priority: Priority,
            callback: EnqueueCallback,
        ) {
            callback(Status::new(error::CANCELLED, "Cancelled by test"));
        }
    }

    /// `ReportQueueTest.EnqueueTest`: a successful enqueue is recorded as an OK
    /// result, and as a success of the destination only.
    #[test]
    fn enqueue_test() {
        let (queue, _stored) = fake_queue(Destination::EVENT_METRIC);
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        queue.enqueue_string(
            b"Record".to_vec(),
            Priority::FAST_BATCH,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert!(result.borrow().as_ref().is_some_and(|s| s.ok()));
        let histograms = queue.histograms();
        assert_eq!(
            1,
            histograms.count(ENQUEUE_METRICS_NAME, i64::from(error::OK))
        );
        assert_eq!(1, histograms.total(ENQUEUE_METRICS_NAME));
        assert_eq!(
            1,
            histograms.count(
                ENQUEUE_SUCCESS_DESTINATION_METRICS_NAME,
                i64::from(Destination::EVENT_METRIC.0)
            )
        );
        assert_eq!(
            1,
            histograms.total(ENQUEUE_SUCCESS_DESTINATION_METRICS_NAME)
        );
        assert_eq!(0, histograms.total(ENQUEUE_FAILED_DESTINATION_METRICS_NAME));
    }

    /// `ReportQueueTest.EnqueueWithErrorTest`: a failed enqueue is recorded as
    /// the error code, and as a failure of the destination only.
    #[test]
    fn enqueue_with_error_test() {
        let queue = CancelledQueue {
            histograms: Histograms::default(),
            destination: Destination::EVENT_METRIC,
        };
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        queue.enqueue_string(
            b"Record".to_vec(),
            Priority::FAST_BATCH,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert_eq!(
            Some(error::CANCELLED),
            result.borrow().as_ref().map(|s: &Status| s.code())
        );
        let histograms = queue.histograms();
        assert_eq!(
            1,
            histograms.count(ENQUEUE_METRICS_NAME, i64::from(error::CANCELLED))
        );
        assert_eq!(1, histograms.total(ENQUEUE_METRICS_NAME));
        assert_eq!(
            1,
            histograms.count(
                ENQUEUE_FAILED_DESTINATION_METRICS_NAME,
                i64::from(Destination::EVENT_METRIC.0)
            )
        );
        assert_eq!(1, histograms.total(ENQUEUE_FAILED_DESTINATION_METRICS_NAME));
        assert_eq!(
            0,
            histograms.total(ENQUEUE_SUCCESS_DESTINATION_METRICS_NAME)
        );
    }

    /// `ReportQueueTest.FlushTest`: `flush` runs the callback with the status
    /// of the queue.
    #[test]
    fn flush_test() {
        let (mut queue, _stored) = fake_queue(Destination::UNDEFINED_DESTINATION);
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        queue.flush(
            Priority::MANUAL_BATCH,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert!(result.borrow().as_ref().is_some_and(|s| s.ok()));
    }

    /// A protobuf message whose required field is unset. The generated code of
    /// `chromium-proto` does not check required fields, so the test type says
    /// so itself.
    #[derive(Clone, Default, PartialEq)]
    struct UnsetRequiredField {
        unknown: Vec<u8>,
    }

    impl Message for UnsetRequiredField {
        fn merge_field(
            &mut self,
            _number: u32,
            _wire: u8,
            _r: &mut chromium_proto::wire::Reader<'_>,
        ) -> Result<bool, chromium_proto::wire::Error> {
            Ok(false)
        }

        fn unknown_mut(&mut self) -> &mut Vec<u8> {
            &mut self.unknown
        }

        fn encode_to(&self, _w: &mut Vec<u8>) {}

        fn is_initialized(&self) -> bool {
            false
        }

        fn default_instance() -> &'static Self {
            static INSTANCE: UnsetRequiredField = UnsetRequiredField {
                unknown: Vec::new(),
            };
            &INSTANCE
        }
    }

    /// `SerializeToString` fails when a required field is unset, and the
    /// enqueue reports INVALID_ARGUMENT for the destination.
    #[test]
    fn enqueue_proto_fails_when_a_required_field_is_unset() {
        let (queue, stored) = fake_queue(Destination::EVENT_METRIC);
        let result = Rc::new(RefCell::new(None));
        let result_in_callback = Rc::clone(&result);
        queue.enqueue_proto(
            Box::new(UnsetRequiredField::default()),
            Priority::IMMEDIATE,
            Box::new(move |status| *result_in_callback.borrow_mut() = Some(status)),
        );
        assert!(stored.borrow().is_empty());
        assert_eq!(
            Some(error::INVALID_ARGUMENT),
            result.borrow().as_ref().map(|s: &Status| s.code())
        );
        assert_eq!(
            1,
            queue
                .histograms()
                .count(ENQUEUE_FAILED_DESTINATION_METRICS_NAME, 16)
        );
    }
}

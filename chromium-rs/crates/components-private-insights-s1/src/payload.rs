// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/allocation_recorder/crash_handler/payload.h` and `.cc`.
//!
//! The payload is a Protocol Buffers message, `allocation_recorder.Payload`,
//! defined in `memory_operation_report.proto`. That message is not generated
//! in `chromium-proto`, so its fields are written here as plain types, with the
//! presence rules of proto3: a field of a message is `Option`, and a `optional`
//! scalar is `Option` as well.
//!
//! The recorder is `base::debug::tracer::AllocationTraceRecorder`, which is in
//! no crate. It is read through [`AllocationTraceRecorder`], with the calls that
//! the conversion makes.

/// `kStackTraceSize` of `base/debug/allocation_trace.h`.
pub const STACK_TRACE_SIZE: usize = 16;

/// `base::debug::tracer::StackTraceContainer`. A zero entry is a null pointer:
/// the entries from the first zero on are not used.
pub type StackTraceContainer = [usize; STACK_TRACE_SIZE];

/// `base::debug::tracer::OperationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedOperationType {
    None,
    Allocation,
    Free,
}

/// One record of the recorder: `base::debug::tracer::OperationRecord`.
///
/// `size` is only read for an allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationRecord {
    pub operation_type: RecordedOperationType,
    pub address: usize,
    pub size: usize,
    pub stack_trace: StackTraceContainer,
}

/// `base::debug::tracer::AllocationTraceRecorderStatistics`, as read by the
/// conversion. `total_number_of_collisions` is `Some` only when the recorder
/// reports collisions, which the C++ does under
/// `ENABLE_ALLOCATION_TRACE_RECORDER_FULL_REPORTING`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecorderStatistics {
    pub total_number_of_allocations: usize,
    pub total_number_of_collisions: Option<usize>,
}

/// The read side of `base::debug::tracer::AllocationTraceRecorder` that the
/// conversion uses: `size()`, `operator[]` and `GetRecorderStatistics()`.
pub trait AllocationTraceRecorder {
    /// The records, in order: `recorder[0]` up to `recorder[size() - 1]`.
    fn records(&self) -> &[OperationRecord];

    /// `GetRecorderStatistics()`.
    fn recorder_statistics(&self) -> RecorderStatistics;
}

/// `allocation_recorder::OperationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OperationType {
    Allocation = 0,
    Free = 1,
    None = 2,
}

/// `allocation_recorder::StackFrame`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackFrame {
    pub address: u64,
}

/// `allocation_recorder::StackTrace`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StackTrace {
    pub frames: Vec<StackFrame>,
}

/// `allocation_recorder::MemoryOperation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryOperation {
    pub operation_type: OperationType,
    pub address: u64,
    /// Set only for an allocation.
    pub size: Option<u64>,
    /// `mutable_stack_trace()` is always set by the conversion.
    pub stack_trace: Option<StackTrace>,
}

/// `allocation_recorder::Statistics`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Statistics {
    pub total_number_of_operations: u64,
    /// Set only when the recorder reports collisions.
    pub total_number_of_collisions: Option<u64>,
}

/// `allocation_recorder::MemoryOperationReport`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryOperationReport {
    pub memory_operations: Vec<MemoryOperation>,
    pub statistics: Option<Statistics>,
}

/// `allocation_recorder::ProcessingFailures`. The messages are text, as the
/// proto field is a `string`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessingFailures {
    pub messages: Vec<String>,
}

/// `allocation_recorder::Payload`: a `oneof` with two members. A payload holds
/// one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    OperationReport(MemoryOperationReport),
    ProcessingFailures(ProcessingFailures),
}

impl Payload {
    /// `has_operation_report()`.
    pub fn operation_report(&self) -> Option<&MemoryOperationReport> {
        match self {
            Payload::OperationReport(report) => Some(report),
            Payload::ProcessingFailures(_) => None,
        }
    }

    /// `has_processing_failures()` and `processing_failures()`.
    pub fn processing_failures(&self) -> Option<&ProcessingFailures> {
        match self {
            Payload::OperationReport(_) => None,
            Payload::ProcessingFailures(failures) => Some(failures),
        }
    }
}

fn convert_recorder_statistics(statistics: RecorderStatistics) -> Statistics {
    Statistics {
        // The conversion keeps the value as the recorder gives it.
        total_number_of_operations: statistics.total_number_of_allocations as u64,
        total_number_of_collisions: statistics.total_number_of_collisions.map(|c| c as u64),
    }
}

fn convert_stack_frame(frame: usize) -> StackFrame {
    StackFrame {
        address: frame as u64,
    }
}

fn convert_operation_type(operation_type: RecordedOperationType) -> OperationType {
    match operation_type {
        RecordedOperationType::None => OperationType::None,
        RecordedOperationType::Allocation => OperationType::Allocation,
        RecordedOperationType::Free => OperationType::Free,
    }
}

/// Copies the frames before the first null entry, which is the top of the
/// stack. A trace without a null entry is copied in full.
fn convert_call_stack(source_trace: &StackTraceContainer) -> StackTrace {
    StackTrace {
        frames: source_trace
            .iter()
            .take_while(|&&frame| frame != 0)
            .map(|&frame| convert_stack_frame(frame))
            .collect(),
    }
}

fn convert_single_record(record: &OperationRecord) -> MemoryOperation {
    let is_allocation = record.operation_type == RecordedOperationType::Allocation;
    MemoryOperation {
        operation_type: convert_operation_type(record.operation_type),
        address: record.address as u64,
        size: is_allocation.then_some(record.size as u64),
        stack_trace: Some(convert_call_stack(&record.stack_trace)),
    }
}

/// `ConvertMemoryOperations`: one operation for each record, in order.
fn convert_memory_operations(records: &[OperationRecord]) -> Vec<MemoryOperation> {
    records.iter().map(convert_single_record).collect()
}

/// `CreatePayloadWithMemoryOperationReport`: a payload with the
/// `MemoryOperationReport` set from the content of `recorder`.
pub fn create_payload_with_memory_operation_report(
    recorder: &dyn AllocationTraceRecorder,
) -> Payload {
    let memory_operations = convert_memory_operations(recorder.records());

    Payload::OperationReport(MemoryOperationReport {
        memory_operations,
        statistics: Some(convert_recorder_statistics(recorder.recorder_statistics())),
    })
}

/// `CreatePayloadWithProcessingFailures` for a list of messages: a payload with
/// the `ProcessingFailures` set from `error_messages`.
pub fn create_payload_with_processing_failures(error_messages: &[&str]) -> Payload {
    Payload::ProcessingFailures(ProcessingFailures {
        messages: error_messages
            .iter()
            .map(|message| message.to_string())
            .collect(),
    })
}

/// `CreatePayloadWithProcessingFailures(std::string_view)`: the inline overload
/// for one message.
pub fn create_payload_with_processing_failure(error_message: &str) -> Payload {
    create_payload_with_processing_failures(&[error_message])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorder that stores the records it is given, with the statistics of
    /// the C++ recorder: every record counts as an allocation, and collisions
    /// are reported as zero.
    struct FakeRecorder {
        records: Vec<OperationRecord>,
    }

    impl AllocationTraceRecorder for FakeRecorder {
        fn records(&self) -> &[OperationRecord] {
            &self.records
        }

        fn recorder_statistics(&self) -> RecorderStatistics {
            RecorderStatistics {
                total_number_of_allocations: self.records.len(),
                total_number_of_collisions: Some(0),
            }
        }
    }

    /// The address that the allocations of the tests are made at.
    const ALLOCATION_ADDRESS: usize = 0xA000;

    /// Records what `CreateFakeAllocationData` records: odd entries are frees
    /// of their own index, even entries are allocations of `size == index`.
    /// Each record has a stack trace of a few frames followed by null entries,
    /// which is the shape the C++ recorder gives.
    fn create_fake_allocation_data(recorder: &mut FakeRecorder, number_of_entries: usize) {
        for entry_counter in 0..number_of_entries {
            let mut stack_trace = [0usize; STACK_TRACE_SIZE];
            let frame_count = entry_counter % 4;
            for (depth, frame) in stack_trace.iter_mut().take(frame_count).enumerate() {
                *frame = 0x10000 + entry_counter * 16 + depth;
            }
            let record = if entry_counter & 0x1 == 1 {
                OperationRecord {
                    operation_type: RecordedOperationType::Free,
                    address: entry_counter,
                    size: 0,
                    stack_trace,
                }
            } else {
                OperationRecord {
                    operation_type: RecordedOperationType::Allocation,
                    address: ALLOCATION_ADDRESS,
                    size: entry_counter,
                    stack_trace,
                }
            };
            recorder.records.push(record);
        }
    }

    fn verify_allocation_entries_are_equal(
        source_entry: &OperationRecord,
        report_entry: &MemoryOperation,
    ) {
        assert_eq!(source_entry.address as u64, report_entry.address);

        if source_entry.operation_type == RecordedOperationType::Allocation {
            assert_eq!(Some(source_entry.size as u64), report_entry.size);
        } else {
            assert_eq!(None, report_entry.size);
        }

        match source_entry.operation_type {
            RecordedOperationType::Allocation => {
                assert_eq!(report_entry.operation_type, OperationType::Allocation);
            }
            RecordedOperationType::Free => {
                assert_eq!(report_entry.operation_type, OperationType::Free);
            }
            RecordedOperationType::None => {
                assert_ne!(source_entry.operation_type, RecordedOperationType::None);
            }
        }

        let report_trace = report_entry
            .stack_trace
            .as_ref()
            .expect("the conversion always sets the stack trace");
        assert!(report_trace.frames.len() <= source_entry.stack_trace.len());

        let converted_frames: Vec<usize> = report_trace
            .frames
            .iter()
            .map(|frame| frame.address as usize)
            .collect();
        // The converted frames are the prefix of the source up to the first
        // null entry, and the rest of the source is null.
        assert_eq!(
            converted_frames.as_slice(),
            source_entry
                .stack_trace
                .get(..converted_frames.len())
                .expect("the converted frames fit in the source trace")
        );
        assert!(source_entry
            .stack_trace
            .iter()
            .skip(converted_frames.len())
            .all(|&ptr| ptr == 0));
    }

    #[test]
    fn create_payload_with_memory_operation_report_verify() {
        let number_of_entries: usize = 1024;
        let mut recorder = FakeRecorder {
            records: Vec::new(),
        };

        create_fake_allocation_data(&mut recorder, number_of_entries);

        assert_eq!(recorder.records.len(), number_of_entries);

        let payload = create_payload_with_memory_operation_report(&recorder);

        let report = payload.operation_report().expect("the report is set");
        let statistics = report.statistics.expect("the statistics are set");
        assert_eq!(
            statistics.total_number_of_operations,
            number_of_entries as u64
        );
        assert_eq!(statistics.total_number_of_collisions, Some(0));

        assert_eq!(report.memory_operations.len(), number_of_entries);

        for (entry_index, source_entry) in recorder.records.iter().enumerate() {
            let converted_entry = report
                .memory_operations
                .get(entry_index)
                .expect("one operation per record");
            verify_allocation_entries_are_equal(source_entry, converted_entry);
        }
    }

    #[test]
    fn create_payload_with_memory_operation_report_verify_error_data_is_not_set() {
        let mut recorder = FakeRecorder {
            records: Vec::new(),
        };

        create_fake_allocation_data(&mut recorder, 8);

        let payload = create_payload_with_memory_operation_report(&recorder);

        assert!(payload.processing_failures().is_none());
    }

    #[test]
    fn create_payload_with_processing_failures_verify_single_message() {
        let message = "This is a very important message.";

        let payload = create_payload_with_processing_failure(message);

        let failures = payload.processing_failures().expect("the failures are set");
        assert_eq!(failures.messages.len(), 1);
        assert_eq!(failures.messages.first().map(String::as_str), Some(message));
    }

    #[test]
    fn create_payload_with_processing_failures_verify_multiple_messages() {
        let messages = [
            "This is a very important message.",
            "You'd better not ignore it.",
        ];

        let payload = create_payload_with_processing_failures(&messages);

        let failures = payload.processing_failures().expect("the failures are set");
        assert_eq!(failures.messages.len(), messages.len());

        for (message_index, source_message) in messages.iter().enumerate() {
            assert_eq!(
                failures.messages.get(message_index).map(String::as_str),
                Some(*source_message),
                " at index={message_index}"
            );
        }
    }

    #[test]
    fn create_payload_with_processing_failures_verify_regular_report_data_is_not_set() {
        let message = "This is a very important message.";

        let payload = create_payload_with_processing_failure(message);

        assert!(payload.operation_report().is_none());
    }
}

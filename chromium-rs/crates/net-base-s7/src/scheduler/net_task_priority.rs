// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheduler/net_task_priority.{h,cc}`: the task priorities
//! of the network thread, their conversions to the tracing priorities and to
//! the thread types, and the settings of the sequence manager.
//!
//! The C++ keeps these in `base::sequence_manager::SequenceManager::
//! PrioritySettings`, which is not in this tree. [`PrioritySettings`] here
//! keeps the same three things: the count, the default priority, and the two
//! converters.

use net_base_s2::request_priority::{
    RequestPriority, DEFAULT_PRIORITY, MAXIMUM_PRIORITY, NUM_PRIORITIES,
};

/// `base::sequence_manager::TaskQueue::QueuePriority`, which is `uint8_t`.
pub type QueuePriority = u8;

/// `internal::NetTaskPriority`. The priorities are in descending order, and
/// they are the reverse of `net::RequestPriority`, as the sequence manager
/// needs it. The C++ `kPriorityCount` is [`PRIORITY_COUNT`], which is not a
/// variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NetTaskPriority {
    HighestPriority = 0,
    MediumPriority = 1,
    LowPriority = 2,
    LowestPriority = 3,
    IdlePriority = 4,
    ThrottledPriority = 5,
}

/// `kDefaultPriority`, which is `kLowestPriority`.
pub const DEFAULT_TASK_PRIORITY: NetTaskPriority = NetTaskPriority::LowestPriority;

/// `kPriorityCount`: the number of priorities. Also the `NUM_PRIORITIES` of
/// `net::RequestPriority`.
pub const PRIORITY_COUNT: QueuePriority = 6;

// `static_assert`s of the C++ header.
const _: () = assert!(DEFAULT_PRIORITY as i32 == RequestPriority::Lowest as i32);
const _: () = assert!(PRIORITY_COUNT as usize == NUM_PRIORITIES);
const _: () = assert!(PRIORITY_COUNT as usize == MAXIMUM_PRIORITY as usize + 1);

/// `perfetto::protos::pbzero::SequenceManagerTask::Priority`, for the names
/// of the tracing protocol. The numbers of the protocol are in
/// `base/tracing/protos/chrome_track_event.proto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtoPriority {
    /// `HIGHEST_PRIORITY = 2`.
    HighestPriority,
    /// `MEDIUM_PRIORITY = 12`.
    MediumPriority,
    /// `LOW_PRIORITY = 6`.
    LowPriority,
    /// `LOWEST_PRIORITY = 13`.
    LowestPriority,
    /// `IDLE_PRIORITY = 14`.
    IdlePriority,
    /// `THROTTLED_PRIORITY = 15`.
    ThrottledPriority,
}

/// `base::ThreadType`, from `base/task/thread_type.h`. The values of the C++
/// enum are kept, in the same order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ThreadType {
    Background = 0,
    Utility = 1,
    Default = 2,
    Presentation = 3,
    AudioProcessing = 4,
    RealtimeAudio = 5,
}

/// `ToProtoPriority`: the tracing priority of a network priority.
pub fn to_proto_priority(priority: NetTaskPriority) -> ProtoPriority {
    match priority {
        NetTaskPriority::HighestPriority => ProtoPriority::HighestPriority,
        NetTaskPriority::MediumPriority => ProtoPriority::MediumPriority,
        NetTaskPriority::LowPriority => ProtoPriority::LowPriority,
        NetTaskPriority::LowestPriority => ProtoPriority::LowestPriority,
        NetTaskPriority::IdlePriority => ProtoPriority::IdlePriority,
        NetTaskPriority::ThrottledPriority => ProtoPriority::ThrottledPriority,
    }
}

/// The network priority of a queue priority. `CHECK_LT`, in the C++, is a panic
/// for a value that is not below [`PRIORITY_COUNT`].
fn checked_priority(priority: QueuePriority) -> NetTaskPriority {
    assert!(
        priority < PRIORITY_COUNT,
        "queue priority {priority} is not a network task priority"
    );
    match priority {
        0 => NetTaskPriority::HighestPriority,
        1 => NetTaskPriority::MediumPriority,
        2 => NetTaskPriority::LowPriority,
        3 => NetTaskPriority::LowestPriority,
        4 => NetTaskPriority::IdlePriority,
        _ => NetTaskPriority::ThrottledPriority,
    }
}

/// `TaskPriorityToProto`: the converter that the sequence manager calls.
///
/// # Panics
///
/// If `priority` is not below [`PRIORITY_COUNT`].
pub fn task_priority_to_proto(priority: QueuePriority) -> ProtoPriority {
    to_proto_priority(checked_priority(priority))
}

/// `ToThreadType`: the thread type of a network priority.
pub fn to_thread_type(priority: NetTaskPriority) -> ThreadType {
    match priority {
        NetTaskPriority::HighestPriority => ThreadType::Presentation,
        NetTaskPriority::MediumPriority => ThreadType::Default,
        NetTaskPriority::LowPriority => ThreadType::Utility,
        NetTaskPriority::LowestPriority
        | NetTaskPriority::IdlePriority
        | NetTaskPriority::ThrottledPriority => ThreadType::Background,
    }
}

/// `TaskPriorityToThreadType`: the thread-type mapping that the sequence
/// manager calls.
///
/// # Panics
///
/// If `priority` is not below [`PRIORITY_COUNT`].
pub fn task_priority_to_thread_type(priority: QueuePriority) -> ThreadType {
    to_thread_type(checked_priority(priority))
}

/// `base::sequence_manager::SequenceManager::PrioritySettings`: the number of
/// priorities, the default one, and the two mappings.
#[derive(Clone, Copy, Debug)]
pub struct PrioritySettings {
    priority_count: QueuePriority,
    default_priority: QueuePriority,
    proto_priority_converter: Option<fn(QueuePriority) -> ProtoPriority>,
    thread_type_mapping: Option<fn(QueuePriority) -> ThreadType>,
}

impl PrioritySettings {
    /// `PrioritySettings(priority_count, default_priority)`.
    pub fn new(priority_count: QueuePriority, default_priority: QueuePriority) -> Self {
        Self {
            priority_count,
            default_priority,
            proto_priority_converter: None,
            thread_type_mapping: None,
        }
    }

    /// `SetProtoPriorityConverter`.
    pub fn set_proto_priority_converter(&mut self, converter: fn(QueuePriority) -> ProtoPriority) {
        self.proto_priority_converter = Some(converter);
    }

    /// `SetThreadTypeMapping`.
    pub fn set_thread_type_mapping(&mut self, mapping: fn(QueuePriority) -> ThreadType) {
        self.thread_type_mapping = Some(mapping);
    }

    /// The number of priorities.
    pub fn priority_count(&self) -> QueuePriority {
        self.priority_count
    }

    /// The priority that tasks get when none is given.
    pub fn default_priority(&self) -> QueuePriority {
        self.default_priority
    }

    /// The converter to the tracing priorities, if one is set.
    pub fn proto_priority_converter(&self) -> Option<fn(QueuePriority) -> ProtoPriority> {
        self.proto_priority_converter
    }

    /// The thread-type mapping, if one is set.
    pub fn thread_type_mapping(&self) -> Option<fn(QueuePriority) -> ThreadType> {
        self.thread_type_mapping
    }
}

/// `CreateNetTaskPrioritySettings`.
pub fn create_net_task_priority_settings() -> PrioritySettings {
    let mut settings =
        PrioritySettings::new(PRIORITY_COUNT, DEFAULT_TASK_PRIORITY as QueuePriority);
    settings.set_proto_priority_converter(task_priority_to_proto);
    settings.set_thread_type_mapping(task_priority_to_thread_type);
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_the_lowest_priority() {
        assert_eq!(DEFAULT_TASK_PRIORITY, NetTaskPriority::LowestPriority);
        assert_eq!(DEFAULT_TASK_PRIORITY as u8, 3);
    }

    #[test]
    fn proto_priorities() {
        assert_eq!(task_priority_to_proto(0), ProtoPriority::HighestPriority);
        assert_eq!(task_priority_to_proto(1), ProtoPriority::MediumPriority);
        assert_eq!(task_priority_to_proto(2), ProtoPriority::LowPriority);
        assert_eq!(task_priority_to_proto(3), ProtoPriority::LowestPriority);
        assert_eq!(task_priority_to_proto(4), ProtoPriority::IdlePriority);
        assert_eq!(task_priority_to_proto(5), ProtoPriority::ThrottledPriority);
    }

    #[test]
    fn thread_types() {
        assert_eq!(task_priority_to_thread_type(0), ThreadType::Presentation);
        assert_eq!(task_priority_to_thread_type(1), ThreadType::Default);
        assert_eq!(task_priority_to_thread_type(2), ThreadType::Utility);
        assert_eq!(task_priority_to_thread_type(3), ThreadType::Background);
        assert_eq!(task_priority_to_thread_type(4), ThreadType::Background);
        assert_eq!(task_priority_to_thread_type(5), ThreadType::Background);
    }

    #[test]
    #[should_panic]
    fn proto_priority_of_the_count_panics() {
        task_priority_to_proto(PRIORITY_COUNT);
    }

    #[test]
    #[should_panic]
    fn thread_type_of_the_count_panics() {
        task_priority_to_thread_type(PRIORITY_COUNT);
    }

    #[test]
    fn settings_have_the_count_the_default_and_both_mappings() {
        let settings = create_net_task_priority_settings();
        assert_eq!(settings.priority_count(), 6);
        assert_eq!(settings.default_priority(), 3);
        let convert = settings
            .proto_priority_converter()
            .expect("converter is set");
        assert_eq!(convert(5), ProtoPriority::ThrottledPriority);
        let map = settings.thread_type_mapping().expect("mapping is set");
        assert_eq!(map(0), ThreadType::Presentation);
    }
}

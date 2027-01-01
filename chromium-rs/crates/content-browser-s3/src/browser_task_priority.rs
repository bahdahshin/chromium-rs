// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/scheduler/browser_task_priority.{h,cc}`: the task
//! priorities of the browser process, their conversions to the tracing
//! priorities and to the thread types, and the settings of the sequence
//! manager.
//!
//! The C++ keeps the settings in `base::sequence_manager::SequenceManager::
//! PrioritySettings`, which is not in this tree. [`PrioritySettings`] keeps the
//! same three things: the count, the default priority, and the two converters.

/// `base::sequence_manager::TaskQueue::QueuePriority`, a `uint8_t`.
pub type QueuePriority = u8;

/// `internal::BrowserTaskPriority`. The priorities are in descending order.
/// The C++ `kDefaultPriority` is [`DEFAULT_PRIORITY`], and `kPriorityCount` is
/// [`PRIORITY_COUNT`], which is not a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BrowserTaskPriority {
    ControlPriority = 0,
    HighestPriority = 1,
    HighPriority = 2,
    NormalPriority = 3,
    LowPriority = 4,
    BestEffortPriority = 5,
}

/// `kDefaultPriority`, which is `kNormalPriority`.
pub const DEFAULT_PRIORITY: BrowserTaskPriority = BrowserTaskPriority::NormalPriority;

/// `kPriorityCount`: the number of priorities. It must be the last entry.
pub const PRIORITY_COUNT: QueuePriority = 6;

impl BrowserTaskPriority {
    /// The priority with the number `priority`, or `None` if the number is
    /// not below [`PRIORITY_COUNT`].
    pub fn from_queue_priority(priority: QueuePriority) -> Option<Self> {
        match priority {
            0 => Some(Self::ControlPriority),
            1 => Some(Self::HighestPriority),
            2 => Some(Self::HighPriority),
            3 => Some(Self::NormalPriority),
            4 => Some(Self::LowPriority),
            5 => Some(Self::BestEffortPriority),
            _ => None,
        }
    }
}

/// `perfetto::protos::pbzero::SequenceManagerTask::Priority`, for the names of
/// the tracing protocol. The numbers are the ones of
/// `base/tracing/protos/chrome_track_event.proto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProtoPriority {
    ControlPriority = 1,
    HighestPriority = 2,
    HighPriority = 4,
    NormalPriority = 5,
    LowPriority = 6,
    BestEffortPriority = 7,
}

/// `base::ThreadType`: the thread type that a task priority maps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadType {
    /// `base::ThreadType::kPresentation`.
    Presentation,
    /// `base::ThreadType::kDefault`.
    Default,
    /// `base::ThreadType::kUtility`.
    Utility,
    /// `base::ThreadType::kBackground`.
    Background,
}

/// `SequenceManager::PrioritySettings`: the count, the default priority and the
/// two converters.
#[derive(Clone, Copy, Debug)]
pub struct PrioritySettings {
    /// `priority_count`.
    pub priority_count: QueuePriority,
    /// `default_priority`.
    pub default_priority: QueuePriority,
    /// `SetProtoPriorityConverter`.
    pub proto_priority_converter: fn(QueuePriority) -> ProtoPriority,
    /// `SetThreadTypeMapping`. `None` for a number that is not a priority.
    pub thread_type_mapping: fn(QueuePriority) -> Option<ThreadType>,
}

/// `ToProtoPriority`.
fn to_proto_priority(priority: BrowserTaskPriority) -> ProtoPriority {
    match priority {
        BrowserTaskPriority::ControlPriority => ProtoPriority::ControlPriority,
        BrowserTaskPriority::HighestPriority => ProtoPriority::HighestPriority,
        BrowserTaskPriority::HighPriority => ProtoPriority::HighPriority,
        BrowserTaskPriority::NormalPriority => ProtoPriority::NormalPriority,
        BrowserTaskPriority::LowPriority => ProtoPriority::LowPriority,
        BrowserTaskPriority::BestEffortPriority => ProtoPriority::BestEffortPriority,
    }
}

/// `TaskPriorityToProto`.
///
/// # Panics
///
/// Panics if `priority` is not below [`PRIORITY_COUNT`], as the `CHECK_LT` of
/// the C++ code does.
pub fn task_priority_to_proto(priority: QueuePriority) -> ProtoPriority {
    assert!(priority < PRIORITY_COUNT);
    match BrowserTaskPriority::from_queue_priority(priority) {
        Some(priority) => to_proto_priority(priority),
        None => unreachable!("the check above keeps the number below the count"),
    }
}

/// `ToThreadType`.
fn to_thread_type(priority: BrowserTaskPriority) -> ThreadType {
    match priority {
        BrowserTaskPriority::ControlPriority
        | BrowserTaskPriority::HighestPriority
        | BrowserTaskPriority::HighPriority => ThreadType::Presentation,
        BrowserTaskPriority::NormalPriority => ThreadType::Default,
        BrowserTaskPriority::LowPriority => ThreadType::Utility,
        BrowserTaskPriority::BestEffortPriority => ThreadType::Background,
    }
}

/// `TaskPriorityToThreadType`. A number that is not below [`PRIORITY_COUNT`]
/// gives `None`. The C++ code only checks this in debug builds, so it is not
/// reached in a valid run.
pub fn task_priority_to_thread_type(priority: QueuePriority) -> Option<ThreadType> {
    debug_assert!(priority < PRIORITY_COUNT);
    BrowserTaskPriority::from_queue_priority(priority).map(to_thread_type)
}

/// `CreateBrowserTaskPrioritySettings`.
pub fn create_browser_task_priority_settings() -> PrioritySettings {
    PrioritySettings {
        priority_count: PRIORITY_COUNT,
        default_priority: DEFAULT_PRIORITY as QueuePriority,
        proto_priority_converter: task_priority_to_proto,
        thread_type_mapping: task_priority_to_thread_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_numbers_follow_the_cpp_enum() {
        assert_eq!(BrowserTaskPriority::ControlPriority as QueuePriority, 0);
        assert_eq!(BrowserTaskPriority::HighestPriority as QueuePriority, 1);
        assert_eq!(BrowserTaskPriority::HighPriority as QueuePriority, 2);
        assert_eq!(BrowserTaskPriority::NormalPriority as QueuePriority, 3);
        assert_eq!(BrowserTaskPriority::LowPriority as QueuePriority, 4);
        assert_eq!(BrowserTaskPriority::BestEffortPriority as QueuePriority, 5);
        assert_eq!(PRIORITY_COUNT, 6);
        assert_eq!(DEFAULT_PRIORITY, BrowserTaskPriority::NormalPriority);
    }

    #[test]
    fn from_queue_priority_refuses_the_count() {
        assert_eq!(
            BrowserTaskPriority::from_queue_priority(5),
            Some(BrowserTaskPriority::BestEffortPriority)
        );
        assert_eq!(
            BrowserTaskPriority::from_queue_priority(PRIORITY_COUNT),
            None
        );
    }

    #[test]
    fn every_priority_maps_to_its_proto_priority() {
        assert_eq!(task_priority_to_proto(0), ProtoPriority::ControlPriority);
        assert_eq!(task_priority_to_proto(1), ProtoPriority::HighestPriority);
        assert_eq!(task_priority_to_proto(2), ProtoPriority::HighPriority);
        assert_eq!(task_priority_to_proto(3), ProtoPriority::NormalPriority);
        assert_eq!(task_priority_to_proto(4), ProtoPriority::LowPriority);
        assert_eq!(task_priority_to_proto(5), ProtoPriority::BestEffortPriority);
    }

    #[test]
    fn proto_numbers_follow_the_tracing_protocol() {
        assert_eq!(ProtoPriority::ControlPriority as i32, 1);
        assert_eq!(ProtoPriority::HighestPriority as i32, 2);
        assert_eq!(ProtoPriority::HighPriority as i32, 4);
        assert_eq!(ProtoPriority::NormalPriority as i32, 5);
        assert_eq!(ProtoPriority::LowPriority as i32, 6);
        assert_eq!(ProtoPriority::BestEffortPriority as i32, 7);
    }

    #[test]
    #[should_panic]
    fn proto_conversion_checks_the_range() {
        task_priority_to_proto(PRIORITY_COUNT);
    }

    #[test]
    fn thread_types_group_the_priorities() {
        let expected = [
            ThreadType::Presentation,
            ThreadType::Presentation,
            ThreadType::Presentation,
            ThreadType::Default,
            ThreadType::Utility,
            ThreadType::Background,
        ];
        for (number, thread_type) in expected.into_iter().enumerate() {
            let number = QueuePriority::try_from(number).expect("small number");
            assert_eq!(task_priority_to_thread_type(number), Some(thread_type));
        }
    }

    #[test]
    #[should_panic]
    fn thread_type_mapping_checks_the_range_in_debug_builds() {
        task_priority_to_thread_type(PRIORITY_COUNT);
    }

    #[test]
    fn settings_hold_the_count_the_default_and_both_converters() {
        let settings = create_browser_task_priority_settings();
        assert_eq!(settings.priority_count, 6);
        assert_eq!(settings.default_priority, 3);
        assert_eq!(
            (settings.proto_priority_converter)(4),
            ProtoPriority::LowPriority
        );
        assert_eq!(
            (settings.thread_type_mapping)(5),
            Some(ThreadType::Background)
        );
    }
}

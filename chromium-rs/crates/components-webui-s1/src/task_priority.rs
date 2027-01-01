// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The scheduler task priorities of Blink, `third_party/blink/renderer/
//! platform/scheduler/common/task_priority.{h,cc}`.
//!
//! `base::sequence_manager::SequenceManager::PrioritySettings` and
//! `base::ThreadType` belong to classes that no crate has. The Rust port keeps
//! what this file needs: [`PrioritySettings`] with the same three values, and
//! [`ThreadType`] with the four values that the mapping uses. The trace protos
//! of `SequenceManagerTask::Priority` are in [`ProtoPriority`]; their numbers are
//! the ones of `base/tracing/protos/chrome_track_event.proto`.

/// `base::sequence_manager::TaskQueue::QueuePriority`, a `uint8_t`.
pub type QueuePriority = u8;

/// `blink::scheduler::TaskPriority`. The discriminants are the queue
/// priorities. `kPriorityCount` (11) is not a variant: see
/// [`TaskPriority::PRIORITY_COUNT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TaskPriority {
    /// `kControlPriority`.
    Control = 0,
    /// `kHighestPriority`.
    Highest = 1,
    /// `kExtremelyHighPriority`, named "render_blocking" in the trace strings.
    ExtremelyHigh = 2,
    /// `kVeryHighPriority`.
    VeryHigh = 3,
    /// `kHighPriorityContinuation`.
    HighContinuation = 4,
    /// `kHighPriority`.
    High = 5,
    /// `kNormalPriorityContinuation`.
    NormalContinuation = 6,
    /// `kNormalPriority`.
    Normal = 7,
    /// `kLowPriorityContinuation`.
    LowContinuation = 8,
    /// `kLowPriority`.
    Low = 9,
    /// `kBestEffortPriority`.
    BestEffort = 10,
}

impl TaskPriority {
    /// `kPriorityCount`: the number of priorities. Not a priority itself.
    pub const PRIORITY_COUNT: QueuePriority = 11;

    /// `kDefaultPriority`, the same as `kNormalPriority`.
    pub const DEFAULT_PRIORITY: TaskPriority = TaskPriority::Normal;

    /// The priority with queue value `priority`, or `None` for a value of
    /// `kPriorityCount` or more. The C++ DCHECK says this is not reached.
    pub const fn from_queue_priority(priority: QueuePriority) -> Option<TaskPriority> {
        Some(match priority {
            0 => TaskPriority::Control,
            1 => TaskPriority::Highest,
            2 => TaskPriority::ExtremelyHigh,
            3 => TaskPriority::VeryHigh,
            4 => TaskPriority::HighContinuation,
            5 => TaskPriority::High,
            6 => TaskPriority::NormalContinuation,
            7 => TaskPriority::Normal,
            8 => TaskPriority::LowContinuation,
            9 => TaskPriority::Low,
            10 => TaskPriority::BestEffort,
            _ => return None,
        })
    }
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

/// `SequenceManagerTask::Priority` of `base/tracing/protos/chrome_track_event.proto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProtoPriority {
    /// `UNKNOWN = 0`.
    Unknown = 0,
    /// `CONTROL_PRIORITY = 1`.
    ControlPriority = 1,
    /// `HIGHEST_PRIORITY = 2`.
    HighestPriority = 2,
    /// `VERY_HIGH_PRIORITY = 3`.
    VeryHighPriority = 3,
    /// `HIGH_PRIORITY = 4`.
    HighPriority = 4,
    /// `NORMAL_PRIORITY = 5`.
    NormalPriority = 5,
    /// `LOW_PRIORITY = 6`.
    LowPriority = 6,
    /// `BEST_EFFORT_PRIORITY = 7`.
    BestEffortPriority = 7,
    /// `HIGH_PRIORITY_CONTINUATION = 8`.
    HighPriorityContinuation = 8,
    /// `NORMAL_PRIORITY_CONTINUATION = 9`.
    NormalPriorityContinuation = 9,
    /// `LOW_PRIORITY_CONTINUATION = 10`.
    LowPriorityContinuation = 10,
    /// `EXTREMELY_HIGH_PRIORITY = 11`.
    ExtremelyHighPriority = 11,
}

/// `base::sequence_manager::SequenceManager::PrioritySettings`, with the two
/// callbacks that [`create_priority_settings`] sets. The function pointers
/// stand for `SetProtoPriorityConverter` and `SetThreadTypeMapping`.
#[derive(Clone, Copy, Debug)]
pub struct PrioritySettings {
    /// The `priority_count` given to the constructor (`kPriorityCount`).
    pub priority_count: QueuePriority,
    /// The `default_priority` given to the constructor (`kDefaultPriority`).
    pub default_priority: QueuePriority,
    /// The proto converter (`TaskPriorityToProto`).
    pub proto_priority_converter: fn(QueuePriority) -> ProtoPriority,
    /// The thread type mapping (`TaskPriorityToThreadType`). `None` where the
    /// C++ DCHECK fails.
    pub thread_type_mapping: fn(QueuePriority) -> Option<ThreadType>,
}

/// `ToProtoPriority`: `kPriorityCount` gives `UNKNOWN`.
const fn to_proto_priority(priority: TaskPriority) -> ProtoPriority {
    match priority {
        TaskPriority::Control => ProtoPriority::ControlPriority,
        TaskPriority::Highest => ProtoPriority::HighestPriority,
        TaskPriority::ExtremelyHigh => ProtoPriority::ExtremelyHighPriority,
        TaskPriority::VeryHigh => ProtoPriority::VeryHighPriority,
        TaskPriority::HighContinuation => ProtoPriority::HighPriorityContinuation,
        TaskPriority::High => ProtoPriority::HighPriority,
        TaskPriority::NormalContinuation => ProtoPriority::NormalPriorityContinuation,
        TaskPriority::Normal => ProtoPriority::NormalPriority,
        TaskPriority::LowContinuation => ProtoPriority::LowPriorityContinuation,
        TaskPriority::Low => ProtoPriority::LowPriority,
        TaskPriority::BestEffort => ProtoPriority::BestEffortPriority,
    }
}

/// `TaskPriorityToProto`. A value of `kPriorityCount` or more gives `Unknown`.
pub fn task_priority_to_proto(priority: QueuePriority) -> ProtoPriority {
    match TaskPriority::from_queue_priority(priority) {
        Some(priority) => to_proto_priority(priority),
        None => ProtoPriority::Unknown,
    }
}

/// `ToThreadType`.
pub const fn to_thread_type(priority: TaskPriority) -> ThreadType {
    match priority {
        TaskPriority::Control
        | TaskPriority::Highest
        | TaskPriority::ExtremelyHigh
        | TaskPriority::VeryHigh
        | TaskPriority::HighContinuation
        | TaskPriority::High => ThreadType::Presentation,
        TaskPriority::NormalContinuation | TaskPriority::Normal => ThreadType::Default,
        TaskPriority::LowContinuation | TaskPriority::Low => ThreadType::Utility,
        TaskPriority::BestEffort => ThreadType::Background,
    }
}

/// `TaskPriorityToThreadType`. `None` for a value of `kPriorityCount` or more,
/// where the C++ DCHECK fails and `ToThreadType` is NOTREACHED.
pub fn task_priority_to_thread_type(priority: QueuePriority) -> Option<ThreadType> {
    TaskPriority::from_queue_priority(priority).map(to_thread_type)
}

/// `CreatePrioritySettings`.
pub fn create_priority_settings() -> PrioritySettings {
    PrioritySettings {
        priority_count: TaskPriority::PRIORITY_COUNT,
        default_priority: TaskPriority::DEFAULT_PRIORITY as QueuePriority,
        proto_priority_converter: task_priority_to_proto,
        thread_type_mapping: task_priority_to_thread_type,
    }
}

/// `TaskPriorityToString`: the name of the priority in traces.
pub const fn task_priority_to_string(priority: TaskPriority) -> &'static str {
    match priority {
        TaskPriority::Control => "control",
        TaskPriority::Highest => "highest",
        TaskPriority::ExtremelyHigh => "render_blocking",
        TaskPriority::VeryHigh => "very_high",
        TaskPriority::HighContinuation => "high_continuation",
        TaskPriority::High => "high",
        TaskPriority::NormalContinuation => "normal_continuation",
        TaskPriority::Normal => "normal",
        TaskPriority::LowContinuation => "low_continuation",
        TaskPriority::Low => "low",
        TaskPriority::BestEffort => "best_effort",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_enum() {
        assert_eq!(TaskPriority::BestEffort as u8, 10);
        assert_eq!(TaskPriority::PRIORITY_COUNT, 11);
        assert_eq!(TaskPriority::DEFAULT_PRIORITY as u8, 7);
        assert_eq!(TaskPriority::from_queue_priority(11), None);
        assert_eq!(TaskPriority::from_queue_priority(255), None);
        assert_eq!(
            TaskPriority::from_queue_priority(2),
            Some(TaskPriority::ExtremelyHigh)
        );
    }

    #[test]
    fn proto_priorities_match_the_trace_proto() {
        assert_eq!(task_priority_to_proto(0), ProtoPriority::ControlPriority);
        assert_eq!(task_priority_to_proto(1), ProtoPriority::HighestPriority);
        assert_eq!(
            task_priority_to_proto(2),
            ProtoPriority::ExtremelyHighPriority
        );
        assert_eq!(
            task_priority_to_proto(4),
            ProtoPriority::HighPriorityContinuation
        );
        assert_eq!(task_priority_to_proto(7), ProtoPriority::NormalPriority);
        assert_eq!(
            task_priority_to_proto(10),
            ProtoPriority::BestEffortPriority
        );
        assert_eq!(task_priority_to_proto(11), ProtoPriority::Unknown);
        assert_eq!(ProtoPriority::ExtremelyHighPriority as i32, 11);
    }

    #[test]
    fn thread_types_follow_the_groups() {
        assert_eq!(
            task_priority_to_thread_type(0),
            Some(ThreadType::Presentation)
        );
        assert_eq!(
            task_priority_to_thread_type(5),
            Some(ThreadType::Presentation)
        );
        assert_eq!(task_priority_to_thread_type(6), Some(ThreadType::Default));
        assert_eq!(task_priority_to_thread_type(7), Some(ThreadType::Default));
        assert_eq!(task_priority_to_thread_type(8), Some(ThreadType::Utility));
        assert_eq!(task_priority_to_thread_type(9), Some(ThreadType::Utility));
        assert_eq!(
            task_priority_to_thread_type(10),
            Some(ThreadType::Background)
        );
        assert_eq!(task_priority_to_thread_type(11), None);
    }

    #[test]
    fn settings_carry_the_count_default_and_mappings() {
        let settings = create_priority_settings();
        assert_eq!(settings.priority_count, 11);
        assert_eq!(settings.default_priority, 7);
        assert_eq!(
            (settings.proto_priority_converter)(6),
            ProtoPriority::NormalPriorityContinuation
        );
        assert_eq!(
            (settings.proto_priority_converter)(9),
            ProtoPriority::LowPriority
        );
        assert_eq!(
            (settings.thread_type_mapping)(10),
            Some(ThreadType::Background)
        );
    }

    #[test]
    fn strings_match_the_trace_names() {
        assert_eq!(task_priority_to_string(TaskPriority::Control), "control");
        assert_eq!(
            task_priority_to_string(TaskPriority::ExtremelyHigh),
            "render_blocking"
        );
        assert_eq!(
            task_priority_to_string(TaskPriority::HighContinuation),
            "high_continuation"
        );
        assert_eq!(
            task_priority_to_string(TaskPriority::NormalContinuation),
            "normal_continuation"
        );
        assert_eq!(
            task_priority_to_string(TaskPriority::LowContinuation),
            "low_continuation"
        );
        assert_eq!(
            task_priority_to_string(TaskPriority::BestEffort),
            "best_effort"
        );
    }
}

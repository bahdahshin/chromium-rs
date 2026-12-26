// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The task priorities of the GPU main thread, and the sequence manager
//! settings that use them.

/// The priority type of `base::sequence_manager::TaskQueue::QueuePriority`.
pub type QueuePriority = u8;

/// `gpu::GpuTaskPriority`. The values are the queue priorities, so 0 is the
/// highest priority and 6 the lowest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GpuTaskPriority {
    Control = 0,
    HighContinuation = 1,
    High = 2,
    NormalContinuation = 3,
    Normal = 4,
    LowContinuation = 5,
    Low = 6,
}

impl GpuTaskPriority {
    /// `GpuTaskPriority::kDefault`, which is the same as `kNormal`.
    pub const DEFAULT: GpuTaskPriority = GpuTaskPriority::Normal;
    /// `GpuTaskPriority::kMaxValue`, which is the same as `kLow`.
    pub const MAX_VALUE: GpuTaskPriority = GpuTaskPriority::Low;
}

/// `perfetto::protos::pbzero::SequenceManagerTask::Priority`: the names that
/// the tracing protocol uses for each priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtoPriority {
    ControlPriority,
    HighPriorityContinuation,
    HighPriority,
    NormalPriorityContinuation,
    NormalPriority,
    LowPriorityContinuation,
    LowPriority,
}

/// `GpuTaskPriorityToProto`. A priority that is not a GPU task priority gives
/// `None`. The C++ code calls `NOTREACHED()` there, and the sequence manager
/// never passes such a value.
pub fn gpu_task_priority_to_proto(priority: QueuePriority) -> Option<ProtoPriority> {
    let priority = match priority {
        0 => GpuTaskPriority::Control,
        1 => GpuTaskPriority::HighContinuation,
        2 => GpuTaskPriority::High,
        3 => GpuTaskPriority::NormalContinuation,
        4 => GpuTaskPriority::Normal,
        5 => GpuTaskPriority::LowContinuation,
        6 => GpuTaskPriority::Low,
        _ => return None,
    };
    Some(match priority {
        GpuTaskPriority::Control => ProtoPriority::ControlPriority,
        GpuTaskPriority::HighContinuation => ProtoPriority::HighPriorityContinuation,
        GpuTaskPriority::High => ProtoPriority::HighPriority,
        GpuTaskPriority::NormalContinuation => ProtoPriority::NormalPriorityContinuation,
        GpuTaskPriority::Normal => ProtoPriority::NormalPriority,
        GpuTaskPriority::LowContinuation => ProtoPriority::LowPriorityContinuation,
        GpuTaskPriority::Low => ProtoPriority::LowPriority,
    })
}

/// The converter that `SetProtoPriorityConverter` takes.
pub type ProtoPriorityConverter = fn(QueuePriority) -> Option<ProtoPriority>;

/// `base::sequence_manager::SequenceManager::PrioritySettings`, which is not
/// in this tree: it keeps the count, the default and the converter.
#[derive(Clone, Debug)]
pub struct PrioritySettings {
    priority_count: QueuePriority,
    default_priority: QueuePriority,
    proto_priority_converter: Option<ProtoPriorityConverter>,
}

impl PrioritySettings {
    /// `PrioritySettings(priority_count, default_priority)`.
    pub fn new(priority_count: QueuePriority, default_priority: QueuePriority) -> Self {
        Self {
            priority_count,
            default_priority,
            proto_priority_converter: None,
        }
    }

    /// `SetProtoPriorityConverter`.
    pub fn set_proto_priority_converter(&mut self, converter: ProtoPriorityConverter) {
        self.proto_priority_converter = Some(converter);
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
    pub fn proto_priority_converter(&self) -> Option<ProtoPriorityConverter> {
        self.proto_priority_converter
    }
}

/// `base::sequence_manager::SequenceManagerSettings`, which is not in this
/// tree. `P` is the message pump type (`base::MessagePumpType` in C++), which
/// no crate defines yet. The C++ builder is written as a struct literal.
#[derive(Clone, Debug)]
pub struct SequenceManagerSettings<P> {
    pub message_pump_type: P,
    pub priority_settings: PrioritySettings,
}

/// `CreateGpuPrioritySettings`.
pub fn create_gpu_priority_settings() -> PrioritySettings {
    let mut settings = PrioritySettings::new(
        GpuTaskPriority::MAX_VALUE as QueuePriority + 1,
        GpuTaskPriority::DEFAULT as QueuePriority,
    );
    settings.set_proto_priority_converter(gpu_task_priority_to_proto);
    settings
}

/// `CreateGpuSequenceManagerSettings`. The C++ default argument,
/// `base::MessagePumpType::DEFAULT`, is for the caller to pass.
pub fn create_gpu_sequence_manager_settings<P>(
    message_pump_type: P,
) -> Box<SequenceManagerSettings<P>> {
    Box::new(SequenceManagerSettings {
        message_pump_type,
        priority_settings: create_gpu_priority_settings(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_values_match_cpp() {
        assert_eq!(GpuTaskPriority::Control as u8, 0);
        assert_eq!(GpuTaskPriority::Normal as u8, 4);
        assert_eq!(GpuTaskPriority::Low as u8, 6);
        assert_eq!(GpuTaskPriority::DEFAULT, GpuTaskPriority::Normal);
        assert_eq!(GpuTaskPriority::MAX_VALUE, GpuTaskPriority::Low);
    }

    #[test]
    fn converts_every_priority_and_rejects_others() {
        assert_eq!(
            gpu_task_priority_to_proto(0),
            Some(ProtoPriority::ControlPriority)
        );
        assert_eq!(
            gpu_task_priority_to_proto(1),
            Some(ProtoPriority::HighPriorityContinuation)
        );
        assert_eq!(
            gpu_task_priority_to_proto(2),
            Some(ProtoPriority::HighPriority)
        );
        assert_eq!(
            gpu_task_priority_to_proto(3),
            Some(ProtoPriority::NormalPriorityContinuation)
        );
        assert_eq!(
            gpu_task_priority_to_proto(4),
            Some(ProtoPriority::NormalPriority)
        );
        assert_eq!(
            gpu_task_priority_to_proto(5),
            Some(ProtoPriority::LowPriorityContinuation)
        );
        assert_eq!(
            gpu_task_priority_to_proto(6),
            Some(ProtoPriority::LowPriority)
        );
        assert_eq!(gpu_task_priority_to_proto(7), None);
        assert_eq!(gpu_task_priority_to_proto(255), None);
    }

    #[test]
    fn priority_settings_have_seven_levels_and_normal_default() {
        let settings = create_gpu_priority_settings();
        assert_eq!(settings.priority_count(), 7);
        assert_eq!(settings.default_priority(), 4);
        let converter = settings.proto_priority_converter();
        assert_eq!(
            converter.and_then(|f| f(6)),
            Some(ProtoPriority::LowPriority)
        );
    }

    #[test]
    fn sequence_manager_settings_keep_the_pump_type() {
        let settings = create_gpu_sequence_manager_settings("ui");
        assert_eq!(settings.message_pump_type, "ui");
        assert_eq!(settings.priority_settings.priority_count(), 7);
        assert_eq!(settings.priority_settings.default_priority(), 4);
    }
}

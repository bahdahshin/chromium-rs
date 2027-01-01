// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/scheduler/sequence_manager_configurator.h` and
//! `net/base/scheduler/sequence_manager_configurator.cc`: the settings of the
//! task sequence manager of a network thread, with the net task priorities.
//!
//! The C++ `base::sequence_manager::SequenceManagerSettings` wraps the
//! `SequenceManager::Settings` that the builder of the C++ code creates. The
//! struct [`SequenceManagerSettings`] keeps the fields of those settings that
//! the builder sets. The `base::Thread::Options` that the C++ code changes are
//! the trait [`ThreadOptions`], which the caller supplies.

use std::sync::atomic::{AtomicBool, Ordering};

use net_base_s7::scheduler::net_task_priority::{
    create_net_task_priority_settings, PrioritySettings,
};

/// `base::sequence_manager::SequenceManagerSettings`, with the values that
/// `ConfigureSequenceManager` sets. `P` is the message pump type of the thread.
#[derive(Clone, Debug)]
pub struct SequenceManagerSettings<P> {
    /// `SetPrioritySettings`.
    pub priority_settings: PrioritySettings,
    /// `SetMessagePumpType`: the pump type of the thread.
    pub message_pump_type: P,
    /// `SetCanRunTasksByBatches`.
    pub can_run_tasks_by_batches: bool,
    /// `SetAddQueueTimeToTasks`.
    pub add_queue_time_to_tasks: bool,
    /// `SetShouldSampleCPUTime`.
    pub should_sample_cpu_time: bool,
}

/// The parts of `base::Thread::Options` that `ConfigureSequenceManager` uses.
pub trait ThreadOptions {
    /// The message pump type, `base::MessagePumpType`.
    type MessagePumpType: Copy;

    /// `options.message_pump_type`.
    fn message_pump_type(&self) -> Self::MessagePumpType;

    /// `options.sequence_manager_settings = ...`: replaces the settings.
    fn set_sequence_manager_settings(
        &mut self,
        settings: Box<SequenceManagerSettings<Self::MessagePumpType>>,
    );
}

/// Whether [`configure_sequence_manager`] has been called. In C++ this is a
/// global of the process, and it is never reset.
static IS_SEQUENCE_MANAGER_CONFIGURED: AtomicBool = AtomicBool::new(false);

/// `ConfigureSequenceManager`: sets the sequence manager settings of `options`
/// to the net task priorities, with the message pump type that `options`
/// already has. Tasks run in batches, record the time that they wait in their
/// queue, and sample the CPU time.
pub fn configure_sequence_manager<O: ThreadOptions>(options: &mut O) {
    let settings = SequenceManagerSettings {
        priority_settings: create_net_task_priority_settings(),
        message_pump_type: options.message_pump_type(),
        can_run_tasks_by_batches: true,
        add_queue_time_to_tasks: true,
        should_sample_cpu_time: true,
    };
    options.set_sequence_manager_settings(Box::new(settings));
    IS_SEQUENCE_MANAGER_CONFIGURED.store(true, Ordering::SeqCst);
}

/// `IsSequenceManagerConfigured`: whether [`configure_sequence_manager`] has
/// been called in this process.
pub fn is_sequence_manager_configured() -> bool {
    IS_SEQUENCE_MANAGER_CONFIGURED.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pump types of the tests.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum PumpType {
        Io,
    }

    /// Thread options that keep the settings they are given.
    struct FakeOptions {
        message_pump_type: PumpType,
        settings: Option<Box<SequenceManagerSettings<PumpType>>>,
    }

    impl ThreadOptions for FakeOptions {
        type MessagePumpType = PumpType;

        fn message_pump_type(&self) -> PumpType {
            self.message_pump_type
        }

        fn set_sequence_manager_settings(
            &mut self,
            settings: Box<SequenceManagerSettings<PumpType>>,
        ) {
            self.settings = Some(settings);
        }
    }

    #[test]
    fn configure_sets_the_net_priorities_and_the_flags() {
        let mut options = FakeOptions {
            message_pump_type: PumpType::Io,
            settings: None,
        };
        configure_sequence_manager(&mut options);

        let settings = options.settings.expect("settings are set");
        assert_eq!(settings.message_pump_type, PumpType::Io);
        assert!(settings.can_run_tasks_by_batches);
        assert!(settings.add_queue_time_to_tasks);
        assert!(settings.should_sample_cpu_time);

        let expected = create_net_task_priority_settings();
        assert_eq!(
            settings.priority_settings.priority_count(),
            expected.priority_count()
        );
        assert_eq!(
            settings.priority_settings.default_priority(),
            expected.default_priority()
        );
        assert!(settings
            .priority_settings
            .proto_priority_converter()
            .is_some());
        assert!(settings.priority_settings.thread_type_mapping().is_some());
    }

    #[test]
    fn configure_sets_the_process_flag() {
        let mut options = FakeOptions {
            message_pump_type: PumpType::Io,
            settings: None,
        };
        configure_sequence_manager(&mut options);
        assert!(is_sequence_manager_configured());
    }
}

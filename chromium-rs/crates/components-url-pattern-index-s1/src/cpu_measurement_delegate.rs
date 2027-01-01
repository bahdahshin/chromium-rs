// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/performance_manager/public/resource_attribution/
// cpu_measurement_delegate.h. `SetDelegateFactoryForTesting`, `GetDefaultFactory`
// and the production delegate are defined in cpu_measurement_delegate.cc, which
// needs the query scheduler and the CPU monitor of resource attribution; see
// PORTED.tsv.

use chromium_base::time::TimeDelta;

/// `base::ProcessUsageError`, from base/process/process_metrics.h.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessUsageError {
    /// The OS returned an error while measuring the CPU usage. The possible
    /// causes vary by platform.
    SystemError,
    /// Process CPU usage couldn't be measured because the process wasn't
    /// running. Some platforms may return `SystemError` instead in this
    /// situation.
    ProcessNotFound,
}

/// `base::ProcessCPUUsageError`.
pub type ProcessCpuUsageError = ProcessUsageError;

/// `base::ProcessId`. This is `pid_t` on Linux.
pub type ProcessId = i32;

/// `base::kNullProcessId` on Linux.
pub const NULL_PROCESS_ID: ProcessId = 0;

/// A shim that Resource Attribution queries use to request CPU measurements for
/// a process. A new delegate is created for each process node to be measured.
pub trait CpuMeasurementDelegate {
    /// Requests the CPU usage of the process. Has the semantics of
    /// `ProcessMetrics::GetCumulativeCPUUsage()`.
    fn get_cumulative_cpu_usage(&mut self) -> Result<TimeDelta, ProcessCpuUsageError>;
}

/// The part of a `ProcessNode` that the factory reads.
pub trait ProcessNodeView {
    /// `GetProcessId()`.
    fn process_id(&self) -> ProcessId;

    /// `GetProcess().IsValid()`: whether the node has a valid `base::Process`.
    fn process_is_valid(&self) -> bool;
}

/// `CPUMeasurementDelegate::Factory`: creates a delegate for each process node
/// to be measured.
pub trait CpuMeasurementDelegateFactory<P: ProcessNodeView + ?Sized> {
    /// Returns true iff a delegate should be created for `process_node`.
    fn should_measure_process(&self, process_node: &P) -> bool;

    /// Creates a delegate for `process_node`. Called only if
    /// `should_measure_process` returned true for it.
    fn create_delegate_for_process(&self, process_node: &P) -> Box<dyn CpuMeasurementDelegate>;
}

/// `CPUMeasurementDelegate::Factory::ProcessNodeHasRunningProcess`: returns true
/// if `process_node` has a process id and a valid `base::Process`.
///
/// The process start time is not available until the process id is assigned.
/// A process that has exited keeps its node, so a node without a valid process
/// is not measured.
pub fn process_node_has_running_process<P: ProcessNodeView + ?Sized>(process_node: &P) -> bool {
    if process_node.process_id() == NULL_PROCESS_ID {
        return false;
    }
    process_node.process_is_valid()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeProcessNode {
        pid: ProcessId,
        valid: bool,
    }

    impl ProcessNodeView for FakeProcessNode {
        fn process_id(&self) -> ProcessId {
            self.pid
        }

        fn process_is_valid(&self) -> bool {
            self.valid
        }
    }

    #[test]
    fn node_without_process_id_has_no_running_process() {
        let node = FakeProcessNode {
            pid: NULL_PROCESS_ID,
            valid: true,
        };
        assert!(!process_node_has_running_process(&node));
    }

    #[test]
    fn node_with_invalid_process_has_no_running_process() {
        let node = FakeProcessNode {
            pid: 42,
            valid: false,
        };
        assert!(!process_node_has_running_process(&node));
    }

    #[test]
    fn node_with_pid_and_valid_process_is_running() {
        let node = FakeProcessNode {
            pid: 42,
            valid: true,
        };
        assert!(process_node_has_running_process(&node));
    }

    struct FixedDelegate(Result<TimeDelta, ProcessCpuUsageError>);

    impl CpuMeasurementDelegate for FixedDelegate {
        fn get_cumulative_cpu_usage(&mut self) -> Result<TimeDelta, ProcessCpuUsageError> {
            self.0
        }
    }

    struct FakeFactory;

    impl CpuMeasurementDelegateFactory<FakeProcessNode> for FakeFactory {
        fn should_measure_process(&self, process_node: &FakeProcessNode) -> bool {
            process_node_has_running_process(process_node)
        }

        fn create_delegate_for_process(
            &self,
            _process_node: &FakeProcessNode,
        ) -> Box<dyn CpuMeasurementDelegate> {
            Box::new(FixedDelegate(Ok(TimeDelta::from_millis(5))))
        }
    }

    #[test]
    fn factory_measures_only_running_processes() {
        let factory = FakeFactory;
        let running = FakeProcessNode {
            pid: 7,
            valid: true,
        };
        let exited = FakeProcessNode {
            pid: 7,
            valid: false,
        };
        assert!(factory.should_measure_process(&running));
        assert!(!factory.should_measure_process(&exited));
        let mut delegate = factory.create_delegate_for_process(&running);
        assert_eq!(
            delegate.get_cumulative_cpu_usage(),
            Ok(TimeDelta::from_millis(5))
        );
    }

    #[test]
    fn errors_are_passed_through() {
        let mut delegate = FixedDelegate(Err(ProcessUsageError::ProcessNotFound));
        assert_eq!(
            delegate.get_cumulative_cpu_usage(),
            Err(ProcessCpuUsageError::ProcessNotFound)
        );
    }
}

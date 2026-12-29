// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_task_runner.{h,cc}`: the task runner of QUIC for a
//! request priority.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::features::NET_TASK_SCHEDULER_QUIC;
use net_network_error_logging_s1::task_runner::get_task_runner;

/// `GetQuicTaskRunner(priority)`: the task runner of the net task scheduler for
/// `priority`, when `kNetTaskSchedulerQuic` is enabled in `features`. Otherwise
/// the current default task runner, `current_default`.
pub fn get_quic_task_runner(
    features: &FeatureList,
    priority: RequestPriority,
    current_default: &Rc<TaskQueue>,
    histograms: &Histograms,
) -> Rc<TaskQueue> {
    if features.is_enabled(&NET_TASK_SCHEDULER_QUIC) {
        return get_task_runner(priority, current_default, histograms);
    }
    current_default.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_network_error_logging_s1::task_runner::{
        set_is_net_task_scheduler_thread, with_task_runner_globals,
    };

    fn feature_list(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&NET_TASK_SCHEDULER_QUIC, enabled);
        features
    }

    #[test]
    fn get_task_runner_respects_feature_flag() {
        for enabled in [false, true] {
            let features = feature_list(enabled);
            let histograms = Histograms::default();
            let current_default = Rc::new(TaskQueue::default());
            if enabled {
                set_is_net_task_scheduler_thread(true);
                let highest = Rc::new(TaskQueue::default());
                let lowest = Rc::new(TaskQueue::default());
                with_task_runner_globals(|globals| {
                    globals.task_runners[RequestPriority::Highest as usize] = Some(highest.clone());
                    globals.task_runners[RequestPriority::Lowest as usize] = Some(lowest.clone());
                });
                let got_highest = get_quic_task_runner(
                    &features,
                    RequestPriority::Highest,
                    &current_default,
                    &histograms,
                );
                let got_lowest = get_quic_task_runner(
                    &features,
                    RequestPriority::Lowest,
                    &current_default,
                    &histograms,
                );
                assert!(Rc::ptr_eq(&got_highest, &highest));
                assert!(Rc::ptr_eq(&got_lowest, &lowest));
                assert!(!Rc::ptr_eq(&got_highest, &got_lowest));
            } else {
                let got_highest = get_quic_task_runner(
                    &features,
                    RequestPriority::Highest,
                    &current_default,
                    &histograms,
                );
                let got_lowest = get_quic_task_runner(
                    &features,
                    RequestPriority::Lowest,
                    &current_default,
                    &histograms,
                );
                assert!(Rc::ptr_eq(&got_highest, &current_default));
                assert!(Rc::ptr_eq(&got_lowest, &current_default));
            }
        }
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/pending_operations_unittest.cc`.

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;

use crate::pending_operations::PendingOperations;

/// The test environment of the C++ test: a queue with mock time, and the
/// histograms that the operations record to.
fn setup() -> (TaskQueue, Histograms) {
    (TaskQueue::default(), Histograms::default())
}

#[test]
fn operation_timing() {
    let (queue, histograms) = setup();
    let uma_prefix = "Media.PendingOperations.";
    let operation = "init";
    let init_delay = TimeDelta::from_secs(2);

    let pending_operations = PendingOperations::new(uma_prefix, queue.clone(), histograms.clone());
    let init_id = pending_operations.start(operation);
    assert_eq!(pending_operations.get_pending_ops_for_test().len(), 1);

    queue.fast_forward_by(init_delay);
    pending_operations.complete(init_id);

    // No pending operations.
    assert!(pending_operations.get_pending_ops_for_test().is_empty());
    // UMA histogram emitted.
    assert_eq!(
        histograms.samples(&format!("{uma_prefix}{operation}")),
        vec![init_delay.in_micros()]
    );
}

#[test]
fn operation_timeout() {
    let (queue, histograms) = setup();
    let uma_prefix = "Media.PendingOperations.";
    let operation = "read";
    let long_timeout = TimeDelta::from_hours(1);
    // Current setting of the pending operation timeout.
    let pending_operation_timeout = TimeDelta::from_secs(30);

    let pending_operations = PendingOperations::new(uma_prefix, queue.clone(), histograms.clone());
    pending_operations.start(operation);
    assert_eq!(pending_operations.get_pending_ops_for_test().len(), 1);

    queue.fast_forward_by(long_timeout);

    // No pending operations.
    assert!(pending_operations.get_pending_ops_for_test().is_empty());
    // UMA histogram emitted, operation reported as timeout.
    assert_eq!(
        histograms.samples(&format!("{uma_prefix}{operation}")),
        vec![pending_operation_timeout.in_micros()]
    );
}

/// A list of operations named after their start and stop time.
struct SimulatedOperation {
    name: &'static str,
    start_time: TimeDelta,
    stop_time: TimeDelta,
    id: i32,
}

#[test]
fn nested_operation() {
    let (queue, histograms) = setup();
    let uma_prefix = "Media.PendingOperations.";
    let pending_operations = PendingOperations::new(uma_prefix, queue.clone(), histograms.clone());

    let ms = TimeDelta::from_millis;
    let mut operations = [
        SimulatedOperation {
            name: "0_10",
            start_time: ms(0),
            stop_time: ms(10),
            id: 0,
        },
        SimulatedOperation {
            name: "5_15",
            start_time: ms(5),
            stop_time: ms(15),
            id: 0,
        },
        SimulatedOperation {
            name: "6_30",
            start_time: ms(6),
            stop_time: ms(30),
            id: 0,
        },
        SimulatedOperation {
            name: "10_12",
            start_time: ms(10),
            stop_time: ms(12),
            id: 0,
        },
        SimulatedOperation {
            name: "20_27",
            start_time: ms(20),
            stop_time: ms(27),
            id: 0,
        },
        SimulatedOperation {
            name: "5_80",
            start_time: ms(5),
            stop_time: ms(80),
            id: 0,
        },
        SimulatedOperation {
            name: "30_60",
            start_time: ms(30),
            stop_time: ms(60),
            id: 0,
        },
        SimulatedOperation {
            name: "25_90",
            start_time: ms(25),
            stop_time: ms(90),
            id: 0,
        },
    ];

    let mut expected_pending_operations: usize = 0;

    // Run a loop from 0 to 100 ms.
    let tick_length = TimeDelta::from_millis(1);
    let mut elapsed_time = TimeDelta::ZERO;
    while elapsed_time < TimeDelta::from_millis(100) {
        // Start/Complete each operation if the elapsed time has reached the
        // corresponding start/stop time.
        for operation in operations.iter_mut() {
            if operation.start_time == elapsed_time {
                operation.id = pending_operations.start(operation.name);
                expected_pending_operations += 1;
            }
            if operation.stop_time == elapsed_time {
                pending_operations.complete(operation.id);
                expected_pending_operations -= 1;
            }
        }
        assert_eq!(
            pending_operations.get_pending_ops_for_test().len(),
            expected_pending_operations
        );
        queue.fast_forward_by(tick_length);
        elapsed_time += tick_length;
    }

    for operation in &operations {
        assert_eq!(
            histograms.samples(&format!("{uma_prefix}{}", operation.name)),
            vec![(operation.stop_time - operation.start_time).in_micros()]
        );
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;

use super::*;

struct Fixture {
    queue: Rc<TaskQueue>,
    batch_sizes: Rc<RefCell<Vec<usize>>>,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: Rc::new(TaskQueue::default()),
            batch_sizes: Rc::new(RefCell::new(Vec::new())),
            histograms: Histograms::default(),
        }
    }

    fn make_batcher(&self) -> HostReceiverBatcher<u32> {
        let batch_sizes = Rc::clone(&self.batch_sizes);
        let runner: Rc<dyn SequencedTaskRunner> = self.queue.clone();
        HostReceiverBatcher::new(
            Box::new(move |receivers: Vec<u32>| {
                batch_sizes.borrow_mut().push(receivers.len());
            }),
            runner,
            self.histograms.clone(),
        )
    }
}

/// Receivers added before the flush task runs are coalesced into one batch.
#[test]
fn coalesces_burst() {
    let fixture = Fixture::new();
    let batcher = fixture.make_batcher();
    batcher.add_receiver(1);
    batcher.add_receiver(2);
    batcher.add_receiver(3);

    // Nothing is sent until the posted flush runs.
    assert!(fixture.batch_sizes.borrow().is_empty());
    fixture.queue.run_until_idle();

    assert_eq!(*fixture.batch_sizes.borrow(), vec![3]);
    assert_eq!(fixture.histograms.samples(BATCH_SIZE_HISTOGRAM), vec![3]);
}

/// Receivers added in separate task turns flush as separate batches.
#[test]
fn separate_turns_separate_batches() {
    let fixture = Fixture::new();
    let batcher = fixture.make_batcher();
    batcher.add_receiver(1);
    fixture.queue.run_until_idle();
    assert_eq!(*fixture.batch_sizes.borrow(), vec![1]);

    batcher.add_receiver(2);
    batcher.add_receiver(3);
    fixture.queue.run_until_idle();

    assert_eq!(*fixture.batch_sizes.borrow(), vec![1, 2]);
    assert_eq!(fixture.histograms.total(BATCH_SIZE_HISTOGRAM), 2);
    assert_eq!(fixture.histograms.count(BATCH_SIZE_HISTOGRAM, 1), 1);
    assert_eq!(fixture.histograms.count(BATCH_SIZE_HISTOGRAM, 2), 1);
}

/// `Clear()` drops buffered receivers. The pending flush then sends nothing.
#[test]
fn clear_drops_pending() {
    let fixture = Fixture::new();
    let batcher = fixture.make_batcher();
    batcher.add_receiver(1);
    batcher.add_receiver(2);
    batcher.clear();

    // The flush was already posted, before `clear()`. Running the queue drains
    // it, and it sends nothing.
    fixture.queue.run_until_idle();

    assert!(fixture.batch_sizes.borrow().is_empty());
    assert_eq!(fixture.histograms.total(BATCH_SIZE_HISTOGRAM), 0);
}

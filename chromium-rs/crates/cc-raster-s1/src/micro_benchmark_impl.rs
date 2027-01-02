// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/benchmarks/micro_benchmark_impl.h` and `.cc`.

use chromium_base::task::RemotePoster;
use chromium_base::value::Dict;

/// `MicroBenchmarkImpl::DoneCallback`: runs on the origin thread with the result.
pub type DoneCallback = Box<dyn FnOnce(Dict) + Send>;

/// The virtual methods of `MicroBenchmarkImpl`. A benchmark overrides the ones it
/// needs. The defaults do nothing, as in the base class.
///
/// The layer types are generic, because the layer tree implementation is not in
/// this crate.
pub trait MicroBenchmarkImplHooks {
    /// `DidCompleteCommit(LayerTreeHostImpl*)`.
    fn did_complete_commit<Host: ?Sized>(&mut self, _host: &mut Host) {}

    /// `RunOnLayer(LayerImpl*)`.
    fn run_on_layer<Layer: ?Sized>(&mut self, _layer: &mut Layer) {}

    /// `RunOnLayer(PictureLayerImpl*)`.
    fn run_on_picture_layer<PictureLayer: ?Sized>(&mut self, _layer: &mut PictureLayer) {}
}

/// `cc::MicroBenchmarkImpl`: the state of a micro benchmark that runs in the
/// compositor. Its result is posted back to the origin thread.
pub struct MicroBenchmarkImpl {
    callback: Option<DoneCallback>,
    is_done: bool,
    origin_task_runner: RemotePoster,
}

impl MicroBenchmarkImpl {
    /// `MicroBenchmarkImpl(callback, origin_task_runner)`.
    pub fn new(callback: DoneCallback, origin_task_runner: RemotePoster) -> Self {
        Self {
            callback: Some(callback),
            is_done: false,
            origin_task_runner,
        }
    }

    /// `IsDone()`.
    pub fn is_done(&self) -> bool {
        self.is_done
    }

    /// `NotifyDone(result)`: posts the callback with `result` to the origin
    /// thread, and marks the benchmark as done.
    ///
    /// # Panics
    ///
    /// Panics if the benchmark was already notified, because the callback has
    /// been given away.
    pub fn notify_done(&mut self, result: Dict) {
        let Some(callback) = self.callback.take() else {
            panic!("CHECK failed: NotifyDone called twice");
        };
        self.origin_task_runner.post(move || callback(result));
        self.is_done = true;
    }
}

impl MicroBenchmarkImplHooks for MicroBenchmarkImpl {}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::value::Value;
    use std::sync::mpsc;

    #[test]
    fn notify_done_posts_the_result_to_the_origin() {
        let queue = TaskQueue::default();
        let (sender, receiver) = mpsc::channel();
        let callback: DoneCallback = Box::new(move |result| {
            let _ = sender.send(result);
        });
        let mut benchmark = MicroBenchmarkImpl::new(callback, queue.remote_poster());
        assert!(!benchmark.is_done());
        let mut result = Dict::new();
        result.insert("fps".to_string(), Value::Double(60.0));
        benchmark.notify_done(result.clone());
        assert!(benchmark.is_done());
        assert!(queue.run_until_remote_task(std::time::Duration::from_secs(5)));
        queue.run_until_idle();
        assert_eq!(receiver.try_recv().ok(), Some(result));
    }

    #[test]
    fn hooks_do_nothing_by_default() {
        let queue = TaskQueue::default();
        let (sender, _receiver) = mpsc::channel::<Dict>();
        let mut benchmark = MicroBenchmarkImpl::new(
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
            queue.remote_poster(),
        );
        let mut host = 1;
        benchmark.did_complete_commit(&mut host);
        let mut layer = 2;
        benchmark.run_on_layer(&mut layer);
        benchmark.run_on_picture_layer(&mut layer);
        assert!(!benchmark.is_done());
    }
}

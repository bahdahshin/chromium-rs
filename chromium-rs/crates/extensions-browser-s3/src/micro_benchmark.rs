// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/benchmarks/micro_benchmark.{h,cc}`.
//!
//! The C++ class is a base class with virtual methods. Here the state is
//! [`MicroBenchmark`], and the virtual methods are the default methods of
//! [`MicroBenchmarkBehavior`]. A subclass implements `base` and `base_mut`,
//! and overrides the methods it needs. The types that come from the compositor
//! (`LayerTreeHost`, `PictureLayer`, `MicroBenchmarkImpl`) are associated types.

use chromium_base::task::TaskQueue;
use chromium_base::value::Dict;

/// The callback that gets the result of a benchmark.
pub type DoneCallback = Box<dyn FnOnce(Dict)>;

/// The state of a micro benchmark.
pub struct MicroBenchmark {
    // `None` once the callback has run.
    callback: Option<DoneCallback>,
    is_done: bool,
    processed_for_benchmark_impl: bool,
    id: i32,
}

impl MicroBenchmark {
    /// The callback is run once, when the benchmark is done.
    pub fn new(callback: DoneCallback) -> Self {
        Self {
            callback: Some(callback),
            is_done: false,
            processed_for_benchmark_impl: false,
            id: 0,
        }
    }

    pub fn is_done(&self) -> bool {
        self.is_done
    }

    pub fn id(&self) -> i32 {
        self.id
    }

    pub fn set_id(&mut self, id: i32) {
        self.id = id;
    }

    pub fn processed_for_benchmark_impl(&self) -> bool {
        self.processed_for_benchmark_impl
    }

    /// `NotifyDone`: runs the callback with `result` and marks the benchmark
    /// as done.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run.
    pub fn notify_done(&mut self, result: Dict) {
        let callback = self.callback.take();
        assert!(
            callback.is_some(),
            "MicroBenchmark::notify_done called twice"
        );
        if let Some(callback) = callback {
            callback(result);
        }
        self.is_done = true;
    }
}

/// The virtual methods of `MicroBenchmark`, with the C++ default bodies.
pub trait MicroBenchmarkBehavior {
    /// `LayerTreeHost` in the compositor.
    type LayerTreeHost: ?Sized;
    /// `PictureLayer` in the compositor.
    type PictureLayer: ?Sized;
    /// `MicroBenchmarkImpl`, the part that runs on the impl thread.
    type Impl: ?Sized;

    /// The state of the benchmark.
    fn base(&self) -> &MicroBenchmark;

    /// The state of the benchmark, for changing it.
    fn base_mut(&mut self) -> &mut MicroBenchmark;

    fn did_update_layers(&mut self, _layer_tree_host: &mut Self::LayerTreeHost) {}

    fn run_on_layer(&mut self, _layer: &mut Self::PictureLayer) {}

    /// Returns true if the message was handled.
    fn process_message(&mut self, _message: Dict) -> bool {
        false
    }

    /// `CreateBenchmarkImpl`: the base class returns no impl.
    fn create_benchmark_impl(&mut self, _origin_task_runner: TaskQueue) -> Option<Box<Self::Impl>> {
        None
    }

    /// `GetBenchmarkImpl`. It may be called once for each benchmark.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if it was already called, as the C++ `DCHECK`
    /// does.
    fn get_benchmark_impl(&mut self, origin_task_runner: TaskQueue) -> Option<Box<Self::Impl>> {
        let base = self.base_mut();
        debug_assert!(
            !base.processed_for_benchmark_impl,
            "get_benchmark_impl called twice"
        );
        base.processed_for_benchmark_impl = true;
        self.create_benchmark_impl(origin_task_runner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Plain {
        base: MicroBenchmark,
    }

    impl MicroBenchmarkBehavior for Plain {
        type LayerTreeHost = ();
        type PictureLayer = ();
        type Impl = ();

        fn base(&self) -> &MicroBenchmark {
            &self.base
        }

        fn base_mut(&mut self) -> &mut MicroBenchmark {
            &mut self.base
        }
    }

    // A benchmark that reports the message it got, and finishes with it.
    struct Echo {
        base: MicroBenchmark,
    }

    impl MicroBenchmarkBehavior for Echo {
        type LayerTreeHost = ();
        type PictureLayer = ();
        type Impl = ();

        fn base(&self) -> &MicroBenchmark {
            &self.base
        }

        fn base_mut(&mut self) -> &mut MicroBenchmark {
            &mut self.base
        }

        fn process_message(&mut self, message: Dict) -> bool {
            self.base.notify_done(message);
            true
        }
    }

    fn recording_callback() -> (DoneCallback, Rc<RefCell<Vec<Dict>>>) {
        let results = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&results);
        (
            Box::new(move |dict: Dict| sink.borrow_mut().push(dict)),
            results,
        )
    }

    #[test]
    fn starts_not_done_with_id_zero() {
        let (callback, _results) = recording_callback();
        let mut benchmark = MicroBenchmark::new(callback);
        assert!(!benchmark.is_done());
        assert_eq!(0, benchmark.id());
        benchmark.set_id(5);
        assert_eq!(5, benchmark.id());
        assert!(!benchmark.processed_for_benchmark_impl());
    }

    #[test]
    fn base_does_not_handle_messages() {
        let (callback, results) = recording_callback();
        let mut plain = Plain {
            base: MicroBenchmark::new(callback),
        };
        assert!(!plain.process_message(Dict::new()));
        assert!(results.borrow().is_empty());
        assert!(!plain.base().is_done());
    }

    #[test]
    fn notify_done_runs_the_callback_once() {
        let (callback, results) = recording_callback();
        let mut echo = Echo {
            base: MicroBenchmark::new(callback),
        };
        let mut message = Dict::new();
        message.insert("answer".to_string(), chromium_base::value::Value::Int(42));
        assert!(echo.process_message(message.clone()));
        assert!(echo.base().is_done());
        assert_eq!(vec![message], *results.borrow());
    }

    #[test]
    fn get_benchmark_impl_base_returns_none_and_marks_processed() {
        let (callback, _results) = recording_callback();
        let mut plain = Plain {
            base: MicroBenchmark::new(callback),
        };
        let queue = TaskQueue::default();
        assert!(plain.get_benchmark_impl(queue.clone()).is_none());
        assert!(plain.base().processed_for_benchmark_impl());
    }

    #[test]
    #[should_panic]
    fn get_benchmark_impl_twice_panics() {
        let (callback, _results) = recording_callback();
        let mut plain = Plain {
            base: MicroBenchmark::new(callback),
        };
        let queue = TaskQueue::default();
        let _ = plain.get_benchmark_impl(queue.clone());
        let _ = plain.get_benchmark_impl(queue);
    }
}

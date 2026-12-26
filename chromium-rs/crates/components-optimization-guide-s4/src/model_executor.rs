// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/model_executor.h`.
//!
//! The C++ class is a template with only pure virtual methods and one weak
//! pointer factory, so it is a trait. The weak pointer is the `Weak` that the
//! implementation hands out.

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

/// `optimization_guide::ModelExecutor<OutputType, InputType>`.
///
/// `ConstRefInputVector` of C++ is `&[InputType]` here.
pub trait ModelExecutor<OutputType, InputType> {
    /// Moves the executor to the execution thread and initializes it.
    #[allow(clippy::too_many_arguments)]
    fn initialize_and_move_to_execution_thread(
        &mut self,
        model_inference_timeout: Option<TimeDelta>,
        optimization_target: OptimizationTarget,
        model_loading_task_runner: chromium_base::task::TaskQueue,
        execution_task_runner: chromium_base::task::TaskQueue,
        reply_task_runner: chromium_base::task::TaskQueue,
    );

    /// `UpdateModelFile`. `None` is a nullopt `optional_ref`.
    fn update_model_file(&mut self, file_path: Option<&PathBuf>);

    /// `UnloadModel`.
    fn unload_model(&mut self);

    /// `SetShouldUnloadModelOnComplete`.
    fn set_should_unload_model_on_complete(&mut self, should_auto_unload: bool);

    /// `SetShouldPreloadModel`.
    fn set_should_preload_model(&mut self, should_preload_model: bool);

    /// `SendForExecution`. The callback runs with the output, or `None`.
    fn send_for_execution(
        &mut self,
        callback_on_complete: Box<dyn FnOnce(Option<OutputType>)>,
        start_time: TimeTicks,
        input: InputType,
    );

    /// `SendForBatchExecution`.
    fn send_for_batch_execution(
        &mut self,
        callback_on_complete: Box<dyn FnOnce(Vec<Option<OutputType>>)>,
        start_time: TimeTicks,
        inputs: &[InputType],
    );

    /// `SendForBatchExecutionSync`.
    fn send_for_batch_execution_sync(&mut self, inputs: &[InputType]) -> Vec<Option<OutputType>>;

    /// `GetWeakPtrForExecutionThread`. The implementation lives in an `Rc`,
    /// which is the owner that a C++ `WeakPtrFactory` points at.
    fn get_weak_ptr_for_execution_thread(this: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(this)
    }
}

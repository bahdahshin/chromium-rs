// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/feature_processor_state.{h,cc}`.
//!
//! `FeatureProcessorState` holds what one run of feature processing needs: the
//! processors that wait to run, the tensors they produced and the callback
//! that receives the result.
//!
//! The C++ `base::WeakPtr` is `Weak<RefCell<FeatureProcessorState>>`. The state
//! is shared with `Rc<RefCell<_>>` by [`FeatureProcessorState::into_shared`];
//! [`FeatureProcessorState::get_weak_ptr`] takes that `Rc`, since a weak pointer
//! can only be made from a shared owner.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_history_s1::input_context::InputContext;
use components_segmentation_platform_s1::internal::database::ukm_types::IndexedTensors;
use components_segmentation_platform_s1::public::trigger::FeatureProcessorStateId;
use components_segmentation_platform_s1::public::types::processed_value::ProcessedValueType;
use components_segmentation_platform_s2::internal::execution::processing::query_processor::QueryProcessor;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    validate_indexed_tensors, ValidationResult,
};
use components_segmentation_platform_s6::segmentation_platform::internal::stats::{
    self, FeatureProcessingError,
};

use crate::feature_list_query_processor::{DataType, FeatureProcessorCallback};

/// `FeatureProcessorState`: the state that is kept while the metadata of a
/// model is processed.
pub struct FeatureProcessorState {
    /// `id_`.
    id: FeatureProcessorStateId,
    /// `prediction_time_`.
    prediction_time: Time,
    /// `observation_time_`.
    observation_time: Time,
    /// `bucket_duration_`.
    bucket_duration: TimeDelta,
    /// `segment_id_`.
    segment_id: SegmentId,
    /// `input_context_`. `None` when the C++ scoped_refptr is null.
    input_context: Option<Rc<InputContext>>,
    /// `in_processors_`.
    in_processors: VecDeque<Box<dyn QueryProcessor>>,
    /// `out_processors_`.
    out_processors: VecDeque<Box<dyn QueryProcessor>>,
    /// `input_tensor_`.
    input_tensor: IndexedTensors,
    /// `output_tensor_`.
    output_tensor: IndexedTensors,
    /// `error_`.
    error: bool,
    /// `callback_`. `None` when the C++ callback is null, or after it ran.
    callback: Option<FeatureProcessorCallback>,
}

/// `base::Time::Now()`, taken from the system clock as the other ports do.
fn time_now() -> Time {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// Merges the tensors into one vector, the way `MergeTensors` does, and
/// returns the error message when the merge failed. The vector is what was
/// merged before the failure, as in the C++.
fn merge(tensor: &IndexedTensors) -> (Vec<f32>, Option<String>) {
    let mut result = Vec::new();
    if validate_indexed_tensors(tensor, tensor.len()) != ValidationResult::ValidationSuccess {
        // Since the state does not know the expected size, a tensor that is
        // missing from the end of the indexed tensor is not caught here.
        return (result, Some(String::new()));
    }
    for i in 0..tensor.len() {
        // The validation above made sure that every index below the length is
        // a key, so the lookup finds a tensor.
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let key = i as i32;
        let Some(values) = tensor.get(&key) else {
            return (result, Some(String::new()));
        };
        for value in values {
            match value.r#type {
                ProcessedValueType::Bool => result.push(if value.bool_val { 1.0 } else { 0.0 }),
                ProcessedValueType::Int => result.push(value.int_val as f32),
                ProcessedValueType::Double => result.push(value.double_val as f32),
                ProcessedValueType::Int64 => result.push(value.int64_val as f32),
                ProcessedValueType::Float => result.push(value.float_val),
                other => {
                    let message = format!("Expected float compatible but found {}", other as i32);
                    return (result, Some(message));
                }
            }
        }
    }
    (result, None)
}

impl Default for FeatureProcessorState {
    /// The default state, as [`FeatureProcessorState::new`] gives.
    fn default() -> Self {
        Self::new()
    }
}

impl FeatureProcessorState {
    /// `FeatureProcessorState()`: the default state. Its prediction time is
    /// the current time, its segment is `OPTIMIZATION_TARGET_UNKNOWN` and it has
    /// no callback or input context.
    pub fn new() -> Self {
        Self {
            id: FeatureProcessorStateId::default(),
            prediction_time: time_now(),
            observation_time: Time::default(),
            bucket_duration: TimeDelta::default(),
            segment_id: SegmentId::OPTIMIZATION_TARGET_UNKNOWN,
            input_context: None,
            in_processors: VecDeque::new(),
            out_processors: VecDeque::new(),
            input_tensor: IndexedTensors::new(),
            output_tensor: IndexedTensors::new(),
            error: false,
            callback: None,
        }
    }

    /// `FeatureProcessorState(id, prediction_time, observation_time,
    /// bucket_duration, segment_id, input_context, callback)`.
    pub fn with_fields(
        id: FeatureProcessorStateId,
        prediction_time: Time,
        observation_time: Time,
        bucket_duration: TimeDelta,
        segment_id: SegmentId,
        input_context: Option<Rc<InputContext>>,
        callback: FeatureProcessorCallback,
    ) -> Self {
        Self {
            id,
            prediction_time,
            observation_time,
            bucket_duration,
            segment_id,
            input_context,
            in_processors: VecDeque::new(),
            out_processors: VecDeque::new(),
            input_tensor: IndexedTensors::new(),
            output_tensor: IndexedTensors::new(),
            error: false,
            callback: Some(callback),
        }
    }

    /// Moves the state into a shared owner, for the weak pointers of
    /// [`FeatureProcessorState::get_weak_ptr`].
    pub fn into_shared(self) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(self))
    }

    /// `GetWeakPtr()`: a weak pointer to the state, which stops giving the
    /// state when its last shared owner is dropped.
    pub fn get_weak_ptr(state: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(state)
    }

    /// `id()`.
    pub fn id(&self) -> FeatureProcessorStateId {
        self.id
    }

    /// `bucket_duration()`.
    pub fn bucket_duration(&self) -> TimeDelta {
        self.bucket_duration
    }

    /// `prediction_time()`.
    pub fn prediction_time(&self) -> Time {
        self.prediction_time
    }

    /// `observation_time()`.
    pub fn observation_time(&self) -> Time {
        self.observation_time
    }

    /// `segment_id()`.
    pub fn segment_id(&self) -> SegmentId {
        self.segment_id
    }

    /// `error()`.
    pub fn error(&self) -> bool {
        self.error
    }

    /// `input_context()`. The shared context, or `None` when there is none.
    pub fn input_context(&self) -> Option<Rc<InputContext>> {
        self.input_context.clone()
    }

    /// `PopNextProcessor()`: the output processors come first, then the input
    /// processors. The flag is `true` for an input processor.
    pub fn pop_next_processor(&mut self) -> Option<(Box<dyn QueryProcessor>, bool)> {
        if let Some(processor) = self.out_processors.pop_front() {
            Some((processor, false))
        } else {
            self.in_processors
                .pop_front()
                .map(|processor| (processor, true))
        }
    }

    /// `AppendProcessor(processor, type)`: input processors wait in the input
    /// queue, output processors in the output queue.
    pub fn append_processor(&mut self, processor: Box<dyn QueryProcessor>, data_type: DataType) {
        match data_type {
            DataType::InputUma | DataType::InputUkm | DataType::InputCustom => {
                self.in_processors.push_back(processor);
            }
            DataType::OutputUma => self.out_processors.push_back(processor),
        }
    }

    /// `AppendIndexedTensors(result, is_input)`: stores each tensor by its
    /// index, and replaces a tensor that has the same index.
    pub fn append_indexed_tensors(&mut self, result: &IndexedTensors, is_input: bool) {
        let target = if is_input {
            &mut self.input_tensor
        } else {
            &mut self.output_tensor
        };
        for (index, tensor) in result {
            target.insert(*index, tensor.clone());
        }
    }

    /// `OnFinishProcessing()`: merges the tensors, unless there was an error,
    /// and posts the callback to `task_queue`, which is the current sequence.
    /// The callback gets the error flag as it is after the merge.
    ///
    /// The C++ posts a null callback when the state has none. Here nothing is
    /// posted in that case.
    pub fn on_finish_processing(&mut self, task_queue: &TaskQueue) {
        let mut input = Vec::new();
        let mut output = Vec::new();
        if !self.error {
            input = self.merge_tensors(true);
            output = self.merge_tensors(false);
            stats::record_feature_processing_error(
                self.segment_id,
                FeatureProcessingError::Success,
            );
        }
        let error = self.error;
        if let Some(callback) = self.callback.take() {
            task_queue.post(move || callback(error, input, output));
        }
    }

    /// `SetError(error, message)`: records the error, sets the error flag and
    /// drops the input tensors. The C++ also logs the message with `LOG(ERROR)`,
    /// which is not written here.
    pub fn set_error(&mut self, error: FeatureProcessingError, _message: &str) {
        stats::record_feature_processing_error(self.segment_id, error);
        self.error = true;
        self.input_tensor.clear();
    }

    /// `set_input_context_for_testing(input_context)`.
    pub fn set_input_context_for_testing(&mut self, input_context: Option<Rc<InputContext>>) {
        self.input_context = input_context;
    }

    /// `MergeTensors`: the input or the output tensors, merged. A failed merge
    /// sets the error with `kResultTensorError`.
    fn merge_tensors(&mut self, is_input: bool) -> Vec<f32> {
        let (result, failure) = if is_input {
            merge(&self.input_tensor)
        } else {
            merge(&self.output_tensor)
        };
        if let Some(message) = failure {
            self.set_error(FeatureProcessingError::ResultTensorError, &message);
        }
        result
    }
}

impl components_segmentation_platform_s1::public::input_delegate::FeatureProcessorState
    for FeatureProcessorState
{
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use components_segmentation_platform_s1::public::model_provider::{Request, Response};

    use components_segmentation_platform_s1::internal::database::ukm_types::IndexedTensors;
    use components_segmentation_platform_s1::public::constants::segment_id_to_histogram_variant;
    use components_segmentation_platform_s1::public::types::processed_value::ProcessedValue;
    use components_segmentation_platform_s2::internal::execution::processing::query_processor::QueryProcessorCallback;
    use components_segmentation_platform_s6::segmentation_platform::internal::stats::histograms;

    /// A processor that writes its label to a log when it runs, and passes no
    /// tensors back.
    struct Tag {
        label: &'static str,
        log: Rc<RefCell<Vec<&'static str>>>,
    }

    impl QueryProcessor for Tag {
        fn process(
            &mut self,
            _feature_processor_state: &mut dyn components_segmentation_platform_s1::public::input_delegate::FeatureProcessorState,
            callback: QueryProcessorCallback,
        ) {
            self.log.borrow_mut().push(self.label);
            callback(IndexedTensors::new());
        }
    }

    /// The result that a callback of the state received.
    type Received = Rc<RefCell<Option<(bool, Request, Response)>>>;

    fn callback_into(received: &Received) -> FeatureProcessorCallback {
        let sink = received.clone();
        Box::new(move |error, input, output| {
            *sink.borrow_mut() = Some((error, input, output));
        })
    }

    fn tensor(values: Vec<ProcessedValue>) -> Vec<ProcessedValue> {
        values
    }

    /// The result of the callback, which must have run.
    fn result_of(received: &Received) -> (bool, Request, Response) {
        received.borrow_mut().take().expect("the callback ran once")
    }

    /// The histogram name of the feature processing errors of `segment_id`.
    fn error_histogram(segment_id: SegmentId) -> String {
        format!(
            "SegmentationPlatform.FeatureProcessing.Error.{}",
            segment_id_to_histogram_variant(segment_id)
        )
    }

    fn state_with_callback(received: &Received) -> FeatureProcessorState {
        FeatureProcessorState::with_fields(
            FeatureProcessorStateId::from_unsafe_value(7),
            Time::UNIX_EPOCH + TimeDelta::from_days(1),
            Time::UNIX_EPOCH + TimeDelta::from_days(2),
            TimeDelta::from_days(3),
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
            None,
            callback_into(received),
        )
    }

    #[test]
    fn default_state_has_no_callback_and_no_error() {
        let state = FeatureProcessorState::new();
        assert!(!state.error());
        assert_eq!(state.id(), FeatureProcessorStateId::default());
        assert_eq!(state.bucket_duration(), TimeDelta::default());
        assert_eq!(state.observation_time(), Time::default());
        assert_eq!(state.segment_id(), SegmentId::OPTIMIZATION_TARGET_UNKNOWN);
        assert!(state.input_context().is_none());
        assert!(!state.prediction_time().is_null());
    }

    #[test]
    fn fields_are_kept() {
        let received = Rc::new(RefCell::new(None));
        let state = state_with_callback(&received);
        assert_eq!(state.id(), FeatureProcessorStateId::from_unsafe_value(7));
        assert_eq!(
            state.prediction_time(),
            Time::UNIX_EPOCH + TimeDelta::from_days(1)
        );
        assert_eq!(
            state.observation_time(),
            Time::UNIX_EPOCH + TimeDelta::from_days(2)
        );
        assert_eq!(state.bucket_duration(), TimeDelta::from_days(3));
        assert_eq!(
            state.segment_id(),
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB
        );
    }

    #[test]
    fn output_processors_run_before_input_processors() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let tag = |label| {
            Box::new(Tag {
                label,
                log: log.clone(),
            }) as Box<dyn QueryProcessor>
        };
        let received = Rc::new(RefCell::new(None));
        let mut state = state_with_callback(&received);
        state.append_processor(tag("in-uma"), DataType::InputUma);
        state.append_processor(tag("out"), DataType::OutputUma);
        state.append_processor(tag("in-ukm"), DataType::InputUkm);
        state.append_processor(tag("in-custom"), DataType::InputCustom);

        let mut order = Vec::new();
        while let Some((mut processor, is_input)) = state.pop_next_processor() {
            order.push(is_input);
            processor.process(&mut state, Box::new(|_| {}));
        }
        assert_eq!(order, vec![false, true, true, true]);
        assert_eq!(*log.borrow(), vec!["out", "in-uma", "in-ukm", "in-custom"]);
        assert!(state.pop_next_processor().is_none());
    }

    #[test]
    fn appended_tensors_replace_the_same_index() {
        let received = Rc::new(RefCell::new(None));
        let mut state = state_with_callback(&received);
        let mut first = IndexedTensors::new();
        first.insert(0, tensor(vec![ProcessedValue::from(1_i32)]));
        state.append_indexed_tensors(&first, true);
        let mut second = IndexedTensors::new();
        second.insert(0, tensor(vec![ProcessedValue::from(2_i32)]));
        state.append_indexed_tensors(&second, true);
        // The output tensors are kept apart from the input tensors.
        state.append_indexed_tensors(&first, false);

        let task_queue = TaskQueue::default();
        state.on_finish_processing(&task_queue);
        task_queue.run_until_idle();
        let (error, input, output) = result_of(&received);
        assert!(!error);
        assert_eq!(input, vec![2.0]);
        assert_eq!(output, vec![1.0]);
    }

    #[test]
    fn set_error_records_the_error_and_drops_inputs() {
        let received = Rc::new(RefCell::new(None));
        let mut state = state_with_callback(&received);
        let mut inputs = IndexedTensors::new();
        inputs.insert(0, tensor(vec![ProcessedValue::from(1.5_f32)]));
        state.append_indexed_tensors(&inputs, true);
        state.set_error(FeatureProcessingError::SqlQueryRunError, "boom");
        assert!(state.error());

        let segment = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
        assert_eq!(
            histograms().samples(&error_histogram(segment)),
            vec![FeatureProcessingError::SqlQueryRunError as i64]
        );

        let task_queue = TaskQueue::default();
        state.on_finish_processing(&task_queue);
        task_queue.run_until_idle();
        let (error, input, output) = result_of(&received);
        assert!(error);
        assert!(input.is_empty());
        assert!(output.is_empty());
        // Success is not recorded after an error.
        assert_eq!(
            histograms().count(
                &error_histogram(segment),
                FeatureProcessingError::Success as i64
            ),
            0
        );
    }

    #[test]
    fn merges_every_type_in_index_order() {
        let received = Rc::new(RefCell::new(None));
        let mut state = state_with_callback(&received);
        let mut inputs = IndexedTensors::new();
        inputs.insert(
            0,
            tensor(vec![
                ProcessedValue::from_float(1.5),
                ProcessedValue::from(true),
            ]),
        );
        inputs.insert(
            1,
            tensor(vec![
                ProcessedValue::from(3_i32),
                ProcessedValue::from(10_i64),
                ProcessedValue::from(0.25_f64),
            ]),
        );
        state.append_indexed_tensors(&inputs, true);
        let mut outputs = IndexedTensors::new();
        outputs.insert(0, tensor(vec![ProcessedValue::from(false)]));
        state.append_indexed_tensors(&outputs, false);

        let task_queue = TaskQueue::default();
        state.on_finish_processing(&task_queue);
        task_queue.run_until_idle();
        let (error, input, output) = result_of(&received);
        assert!(!error);
        assert_eq!(input, vec![1.5, 1.0, 3.0, 10.0, 0.25]);
        assert_eq!(output, vec![0.0]);
        let segment = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
        assert_eq!(
            histograms().samples(&error_histogram(segment)),
            vec![FeatureProcessingError::Success as i64]
        );
    }

    #[test]
    fn missing_index_is_a_result_tensor_error() {
        let received = Rc::new(RefCell::new(None));
        let mut state = state_with_callback(&received);
        let mut inputs = IndexedTensors::new();
        inputs.insert(0, tensor(vec![ProcessedValue::from(1_i32)]));
        inputs.insert(2, tensor(vec![ProcessedValue::from(2_i32)]));
        state.append_indexed_tensors(&inputs, true);
        let mut outputs = IndexedTensors::new();
        outputs.insert(0, tensor(vec![ProcessedValue::from(5_i32)]));
        state.append_indexed_tensors(&outputs, false);

        let task_queue = TaskQueue::default();
        state.on_finish_processing(&task_queue);
        task_queue.run_until_idle();
        let (error, input, output) = result_of(&received);
        assert!(error);
        assert!(input.is_empty());
        // The output is merged after the failed input, as in the C++.
        assert_eq!(output, vec![5.0]);
        let segment = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
        assert_eq!(
            histograms().count(
                &error_histogram(segment),
                FeatureProcessingError::ResultTensorError as i64
            ),
            1
        );
    }

    #[test]
    fn non_numeric_value_keeps_the_values_before_it() {
        let received = Rc::new(RefCell::new(None));
        let mut state = state_with_callback(&received);
        let mut inputs = IndexedTensors::new();
        inputs.insert(
            0,
            tensor(vec![
                ProcessedValue::from(1_i32),
                ProcessedValue::from("text"),
                ProcessedValue::from(2_i32),
            ]),
        );
        state.append_indexed_tensors(&inputs, true);

        let task_queue = TaskQueue::default();
        state.on_finish_processing(&task_queue);
        task_queue.run_until_idle();
        let (error, input, _output) = result_of(&received);
        assert!(error);
        assert_eq!(input, vec![1.0]);
    }

    #[test]
    fn callback_runs_once() {
        let runs = Rc::new(Cell::new(0));
        let counter = runs.clone();
        let mut state = FeatureProcessorState::with_fields(
            FeatureProcessorStateId::default(),
            Time::default(),
            Time::default(),
            TimeDelta::default(),
            SegmentId::OPTIMIZATION_TARGET_UNKNOWN,
            None,
            Box::new(move |_, _, _| counter.set(counter.get() + 1)),
        );
        let task_queue = TaskQueue::default();
        state.on_finish_processing(&task_queue);
        state.on_finish_processing(&task_queue);
        task_queue.run_until_idle();
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn weak_pointer_stops_after_the_owner_is_dropped() {
        let shared = FeatureProcessorState::new().into_shared();
        let weak = FeatureProcessorState::get_weak_ptr(&shared);
        assert!(weak.upgrade().is_some());
        drop(shared);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn input_context_is_shared_and_can_be_set_for_testing() {
        let context = Rc::new(InputContext::default());
        let mut state = FeatureProcessorState::new();
        assert!(state.input_context().is_none());
        state.set_input_context_for_testing(Some(context.clone()));
        let got = state.input_context();
        assert!(got.is_some_and(|got| Rc::ptr_eq(&got, &context)));
        state.set_input_context_for_testing(None);
        assert!(state.input_context().is_none());
    }
}

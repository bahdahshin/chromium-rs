// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/input_delegate.h` and
//! `input_delegate.cc`.

use std::collections::BTreeMap;

use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput, CustomInput_FillPolicy,
};

use crate::public::types::processed_value::Tensor;

/// `processing::FeatureProcessorState`. The class is not in this slice: it is
/// the state of the query processor, which implements this trait. The input
/// delegates only pass it on.
pub trait FeatureProcessorState {}

/// The callback of `InputDelegate::Process`: `(error, tensor)`. Runs once.
pub type ProcessedCallback = Box<dyn FnOnce(bool, Tensor)>;

/// `InputDelegate`: provides inputs to the query processor that computes input
/// and output features.
pub trait InputDelegate {
    /// Processes `input` and returns the result via `callback`. Reports an error
    /// if the processing failed. On success, the number of values in the tensor
    /// is `input.tensor_length()`.
    fn process(
        &self,
        input: &CustomInput,
        feature_processor_state: &mut dyn FeatureProcessorState,
        callback: ProcessedCallback,
    );
}

/// `InputDelegateHolder`: the input delegates used by the platform, one for
/// each fill policy.
#[derive(Default)]
pub struct InputDelegateHolder {
    input_delegates: BTreeMap<CustomInput_FillPolicy, Box<dyn InputDelegate>>,
}

impl InputDelegateHolder {
    /// `InputDelegateHolder::GetDelegate`: the delegate of `policy`, if any.
    pub fn get_delegate(&self, policy: CustomInput_FillPolicy) -> Option<&dyn InputDelegate> {
        self.input_delegates
            .get(&policy)
            .map(|delegate| delegate.as_ref())
    }

    /// `InputDelegateHolder::SetDelegate`. The C++ DCHECKs that there is no
    /// delegate yet and then replaces any delegate of `policy`.
    pub fn set_delegate(
        &mut self,
        policy: CustomInput_FillPolicy,
        delegate: Box<dyn InputDelegate>,
    ) {
        debug_assert!(!self.input_delegates.contains_key(&policy));
        self.input_delegates.insert(policy, delegate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoopDelegate;

    impl InputDelegate for NoopDelegate {
        fn process(
            &self,
            _input: &CustomInput,
            _feature_processor_state: &mut dyn FeatureProcessorState,
            callback: ProcessedCallback,
        ) {
            callback(false, Vec::new());
        }
    }

    struct NoState;
    impl FeatureProcessorState for NoState {}

    #[test]
    fn holder_returns_the_delegate_of_a_policy() {
        let mut holder = InputDelegateHolder::default();
        let policy = CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT;
        assert!(holder.get_delegate(policy).is_none());
        holder.set_delegate(policy, Box::new(NoopDelegate));
        let delegate = holder.get_delegate(policy);
        assert!(delegate.is_some());
        let input = CustomInput::default();
        let mut state = NoState;
        let result = std::rc::Rc::new(std::cell::Cell::new(None));
        let sink = result.clone();
        if let Some(delegate) = delegate {
            delegate.process(
                &input,
                &mut state,
                Box::new(move |error, tensor| sink.set(Some((error, tensor.len())))),
            );
        }
        assert_eq!(result.get(), Some((false, 0)));
        assert!(holder
            .get_delegate(CustomInput_FillPolicy::FILL_PREDICTION_TIME)
            .is_none());
    }
}

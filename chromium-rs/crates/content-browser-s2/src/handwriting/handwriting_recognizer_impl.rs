// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/handwriting/handwriting_recognizer_impl.{h,cc}`.
//!
//! The `handwriting::mojom` types are not in `chromium-mojom`, so the
//! mojom names and variants used here are stand-ins.

use chromium_mojom::bindings::PendingRemote;

/// `handwriting::mojom::CreateHandwritingRecognizerResult`, the value used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateHandwritingRecognizerResult {
    NotSupported,
}

/// `handwriting::mojom::HandwritingModelConstraint`: carries the model
/// languages. The constraint is not read, since nothing is predicted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandwritingModelConstraint {
    pub languages: Vec<String>,
}

/// `handwriting::mojom::HandwritingStroke`: a stroke of points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HandwritingStroke {
    pub points: Vec<(f32, f32)>,
}

/// `handwriting::mojom::HandwritingHints`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HandwritingHints {
    pub recognition_type: Option<String>,
}

/// `handwriting::mojom::HandwritingPrediction`: one predicted text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandwritingPrediction {
    pub text: String,
}

/// `handwriting::mojom::HandwritingRecognizer`, the interface.
pub trait HandwritingRecognizer {
    /// `GetPrediction(strokes, hints, callback)`: replies with `None` when no
    /// prediction is made.
    fn get_prediction(
        &self,
        strokes: Vec<HandwritingStroke>,
        hints: Box<HandwritingHints>,
        callback: Box<dyn FnOnce(Option<Box<HandwritingPrediction>>)>,
    );
}

/// `handwriting::mojom::HandwritingRecognitionService::
/// CreateHandwritingRecognizerCallback`. The remote is `None` for a null
/// remote (`mojo::NullRemote()`).
pub type CreateHandwritingRecognizerCallback = Box<
    dyn FnOnce(CreateHandwritingRecognizerResult, Option<PendingRemote<dyn HandwritingRecognizer>>),
>;

/// `content::HandwritingRecognizerImpl`: the default recognizer, which makes
/// no predictions.
#[derive(Debug, Default)]
pub struct HandwritingRecognizerImpl;

impl HandwritingRecognizerImpl {
    /// `HandwritingRecognizerImpl::Create(model_constraint, callback)`: the
    /// default implementation does not support any model.
    pub fn create(
        _model_constraint: HandwritingModelConstraint,
        callback: CreateHandwritingRecognizerCallback,
    ) {
        callback(CreateHandwritingRecognizerResult::NotSupported, None);
    }

    /// The protected constructor `HandwritingRecognizerImpl()`.
    pub fn new() -> Self {
        Self
    }
}

impl HandwritingRecognizer for HandwritingRecognizerImpl {
    /// `GetPrediction`: does not return any prediction.
    fn get_prediction(
        &self,
        _strokes: Vec<HandwritingStroke>,
        _hints: Box<HandwritingHints>,
        callback: Box<dyn FnOnce(Option<Box<HandwritingPrediction>>)>,
    ) {
        callback(None);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn create_reports_not_supported_and_no_remote() {
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        HandwritingRecognizerImpl::create(
            HandwritingModelConstraint::default(),
            Box::new(move |status, remote| {
                *sink.borrow_mut() = Some((status, remote.is_none()));
            }),
        );
        assert_eq!(
            *result.borrow(),
            Some((CreateHandwritingRecognizerResult::NotSupported, true))
        );
    }

    #[test]
    fn get_prediction_returns_no_prediction() {
        let recognizer = HandwritingRecognizerImpl::new();
        let seen = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        recognizer.get_prediction(
            vec![HandwritingStroke::default()],
            Box::new(HandwritingHints::default()),
            Box::new(move |prediction| {
                *sink.borrow_mut() = Some(prediction.is_none());
            }),
        );
        assert_eq!(*seen.borrow(), Some(true));
    }
}

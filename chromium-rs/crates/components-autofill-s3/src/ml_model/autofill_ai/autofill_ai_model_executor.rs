// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ml_model/autofill_ai/autofill_ai_model_executor.h`.

use std::rc::Weak;

use components_feature_engagement_s1::keyed_service::KeyedService;

use crate::unique_ids::FormGlobalId;

/// `AutofillAiModelExecutor`: runs the model that predicts the fields of a
/// form, and writes the predictions into a cache.
///
/// The form and the annotated page content are associated types, because
/// `FormData` and the proto of the annotated page content are not in this
/// crate.
pub trait AutofillAiModelExecutor: KeyedService {
    /// `FormData` in C++.
    type FormData;
    /// `optimization_guide::proto::AnnotatedPageContent` in C++.
    type AnnotatedPageContent;

    /// Retrieves predictions for `form_data` and writes them into the cache
    /// once the model execution completes. Errors during model execution also
    /// lead to cache writes, but with empty values. If there is already an
    /// ongoing cache request for a form of the same signature, the model is not
    /// run. If `annotated_page_content` is set, it includes it in its upload to
    /// the model.
    fn get_predictions(
        &mut self,
        form_data: Self::FormData,
        on_model_executed: Box<dyn FnOnce(&FormGlobalId)>,
        annotated_page_content: Option<Self::AnnotatedPageContent>,
    );

    /// `GetWeakPtr()`. Implementations that hand out weak pointers keep the
    /// `Rc` they were created from. This is not callable on a trait object.
    fn get_weak_ptr(&self) -> Weak<Self>
    where
        Self: Sized;
}

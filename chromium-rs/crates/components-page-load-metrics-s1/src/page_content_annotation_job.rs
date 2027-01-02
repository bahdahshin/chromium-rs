// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotation_job.{h,cc}`.
//!
//! The C++ records its histograms in the destructor with the global
//! `base::UmaHistogram*` functions. Here the job records into the `Histograms`
//! that it is given (`with_recorders`), and `new` uses a private `Histograms`
//! that nobody reads. The clock is `base::TimeTicks::Now()` in the C++, and a
//! `Clock` here.

use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_critical_actions_s1::page_content_annotation_type::{
    annotation_type_to_string, AnnotationType,
};
use components_critical_actions_s1::page_content_annotations_common::{
    BatchAnnotationCallback, BatchAnnotationResult,
};

use crate::time_weighted_univariate_stats::default_tick_clock;

/// `AnnotationTypeToString` as used by the histogram names. The C++ has
/// `NOTREACHED()` for the deprecated types.
fn type_name(annotation_type: AnnotationType) -> &'static str {
    annotation_type_to_string(annotation_type)
        .unwrap_or_else(|| panic!("NOTREACHED: annotation type has no name"))
}

/// A single page content annotation job with all request and response data
/// throughout the progression of the model execution. It can contain one or more
/// inputs to be annotated, specified by the AnnotationType. This is a data
/// container that matches the I/O of a single call to the PCA Service.
pub struct PageContentAnnotationJob {
    /// Run with `results` when `on_complete` is called. `None` is a null
    /// callback.
    on_complete_callback: Option<BatchAnnotationCallback>,

    /// The requested annotation type.
    type_: AnnotationType,

    /// This is filled with all of the passed inputs in the ctor, then slowly
    /// drained from the beginning to end by `get_next_input`.
    inputs: VecDeque<String>,

    /// Filled by `post_new_result` with the complete annotations, specified by
    /// `type_`.
    results: Vec<BatchAnnotationResult>,

    /// The time the job was constructed.
    job_creation_time: TimeTicks,

    /// Set when `get_next_input` is called for the first time.
    job_execution_start_time: Option<TimeTicks>,

    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

impl PageContentAnnotationJob {
    /// `PageContentAnnotationJob(on_complete_callback, inputs, type)`. A `None`
    /// callback is a null callback. The time is read from the system clock,
    /// and the histograms go to a `Histograms` that is not read.
    pub fn new(
        on_complete_callback: Option<BatchAnnotationCallback>,
        inputs: &[String],
        annotation_type: AnnotationType,
    ) -> Self {
        Self::with_recorders(
            on_complete_callback,
            inputs,
            annotation_type,
            default_tick_clock(),
            Histograms::default(),
        )
    }

    /// The same as `new`, with the clock and the histograms that the job uses.
    pub fn with_recorders(
        on_complete_callback: Option<BatchAnnotationCallback>,
        inputs: &[String],
        annotation_type: AnnotationType,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        debug_assert!(!inputs.is_empty());

        let job_creation_time = clock.now_ticks();
        // Allow the results to be populated in any order by filling the output
        // vector with placeholder objects.
        let results = inputs
            .iter()
            .map(|_| BatchAnnotationResult::create_empty_annotations_result(""))
            .collect();

        Self {
            on_complete_callback,
            type_: annotation_type,
            inputs: inputs.iter().cloned().collect(),
            results,
            job_creation_time,
            job_execution_start_time: None,
            clock,
            histograms,
        }
    }

    /// `type()`: the requested annotation type.
    pub fn r#type(&self) -> AnnotationType {
        self.type_
    }

    /// Consumes every input, posting new results with `None` outputs.
    pub fn fill_with_null_outputs(&mut self) {
        let remaining = self.count_of_remaining_non_null_inputs();
        for i in 0..remaining {
            let Some(input) = self.get_next_input() else {
                break;
            };
            match self.r#type() {
                AnnotationType::ContentVisibility => {
                    self.post_new_result(
                        BatchAnnotationResult::create_content_visibility_result(&input, None),
                        i,
                    );
                }
                AnnotationType::CategoryClassifier
                | AnnotationType::DeprecatedTextEmbedding
                | AnnotationType::DeprecatedPageEntities
                | AnnotationType::Unknown => {
                    panic!("NOTREACHED: no null output for this annotation type");
                }
            }
        }
    }

    /// Called when the Job has finished executing to call `on_complete_callback`.
    pub fn on_complete(&mut self) {
        debug_assert!(self.inputs.is_empty());
        let Some(callback) = self.on_complete_callback.take() else {
            panic!("NOTREACHED: the job has no callback to run");
        };

        callback(&self.results);
    }

    /// Returns the next input to be annotated, effectively "draining" the
    /// `inputs` queue. Guaranteed to be non-null for the next
    /// `count_of_remaining_non_null_inputs` number of calls.
    pub fn get_next_input(&mut self) -> Option<String> {
        if self.job_execution_start_time.is_none() {
            self.job_execution_start_time = Some(self.clock.now_ticks());
        }

        self.inputs.pop_front()
    }

    /// The count of remaining inputs. `get_next_input` can be called this many
    /// times without return `None`.
    pub fn count_of_remaining_non_null_inputs(&self) -> usize {
        self.inputs.len()
    }

    /// Posts a new result after an execution has completed for the given input
    /// `index`.
    pub fn post_new_result(&mut self, result: BatchAnnotationResult, index: usize) {
        debug_assert!(index < self.results.len());
        if let Some(slot) = self.results.get_mut(index) {
            *slot = result;
        }
    }

    /// Returns true if any element of `results` was a successful execution. We
    /// expect that if one result is successful, many more will be as well.
    pub fn had_any_success(&self) -> bool {
        for result in &self.results {
            if result.annotation_type() == AnnotationType::ContentVisibility
                && result.visibility_score().is_some()
            {
                return true;
            }
            if result.annotation_type() == AnnotationType::CategoryClassifier {
                // Category classifier is not supported for batch annotation yet.
                panic!("NOTREACHED: category classifier is not supported for batch annotation");
            }
        }
        false
    }
}

impl Drop for PageContentAnnotationJob {
    fn drop(&mut self) {
        let Some(start) = self.job_execution_start_time else {
            return;
        };

        let job_scheduling_wait_time: TimeDelta = start - self.job_creation_time;
        let job_exec_time: TimeDelta = self.clock.now_ticks() - start;
        let name = type_name(self.r#type());

        self.histograms.record(
            &format!("OptimizationGuide.PageContentAnnotations.JobExecutionTime.{name}"),
            job_exec_time.in_millis(),
        );

        self.histograms.record(
            &format!("OptimizationGuide.PageContentAnnotations.JobScheduleTime.{name}"),
            job_scheduling_wait_time.in_millis(),
        );

        self.histograms.record(
            &format!("OptimizationGuide.PageContentAnnotations.BatchSuccess.{name}"),
            i64::from(self.had_any_success()),
        );
    }
}

#[cfg(test)]
mod tests;

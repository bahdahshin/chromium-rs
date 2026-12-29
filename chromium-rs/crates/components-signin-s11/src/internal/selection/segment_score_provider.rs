// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/selection/segment_score_provider.{h,cc}`.
//!
//! The C++ `SegmentScoreProviderImpl` holds a raw pointer to the
//! `SegmentInfoDatabase`. Here the provider borrows the database through the
//! [`SegmentInfoSource`] trait, which [`SegmentInfoDatabase`] implements. The
//! provider uses the database only in [`SegmentScoreProvider::initialize`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::public::model_provider::Response;
use components_segmentation_platform_s6::segmentation_platform::internal::database::segment_info_database::{
    MultipleSegmentInfoCallback, SegmentInfoDatabase, SegmentInfoList, SegmentInfoProtoDb,
};

/// `SegmentScore`: the result of a single segment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SegmentScore {
    /// Raw scores from the model. `None` when there is no result.
    pub scores: Option<Response>,
}

/// `SegmentScoreProvider::SegmentScoreCallback`.
pub type SegmentScoreCallback = Box<dyn FnOnce(SegmentScore)>;

/// The part of `SegmentInfoDatabase` that the provider reads.
pub trait SegmentInfoSource {
    /// `SegmentInfoDatabase::GetSegmentInfoForSegments`. The callback gets the
    /// infos of the segments that are in the database.
    fn get_segment_info_for_segments(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
        callback: MultipleSegmentInfoCallback,
    );
}

impl<D: SegmentInfoProtoDb + 'static> SegmentInfoSource for SegmentInfoDatabase<D> {
    fn get_segment_info_for_segments(
        &self,
        segment_ids: &BTreeSet<SegmentId>,
        callback: MultipleSegmentInfoCallback,
    ) {
        SegmentInfoDatabase::get_segment_info_for_segments(self, segment_ids, callback);
    }
}

/// `SegmentScoreProvider`: gives the scores of the segments from the last
/// session. The results are read from the database on startup and not changed
/// during the current session.
pub trait SegmentScoreProvider {
    /// `SegmentScoreProvider::Initialize`. Reads the results from the database
    /// into memory, then runs `callback`. Must be called before
    /// [`SegmentScoreProvider::get_segment_score`].
    fn initialize(&self, callback: Box<dyn FnOnce()>);

    /// `SegmentScoreProvider::GetSegmentScore`. Returns the score from the last
    /// session, as a callback that runs on `task_runner`.
    fn get_segment_score(
        &self,
        segment_id: SegmentId,
        callback: SegmentScoreCallback,
        task_runner: &TaskQueue,
    );
}

/// The state that the database callback fills in.
#[derive(Default)]
struct State {
    /// `scores_last_session_`: model scores that are read from the database on
    /// startup.
    scores_last_session: BTreeMap<SegmentId, Response>,
    /// `initialized_`: whether `initialize` has read the database.
    initialized: bool,
}

/// `SegmentScoreProviderImpl`.
pub struct SegmentScoreProviderImpl<'a, S: SegmentInfoSource + ?Sized> {
    /// `segment_database_`.
    segment_database: &'a S,
    /// `segment_ids_`: the segments to read.
    segment_ids: BTreeSet<SegmentId>,
    state: Rc<RefCell<State>>,
}

impl<'a, S: SegmentInfoSource + ?Sized> SegmentScoreProviderImpl<'a, S> {
    /// `SegmentScoreProviderImpl::SegmentScoreProviderImpl`.
    pub fn new(segment_database: &'a S, segment_ids: BTreeSet<SegmentId>) -> Self {
        SegmentScoreProviderImpl {
            segment_database,
            segment_ids,
            state: Rc::new(RefCell::new(State::default())),
        }
    }

    /// `SegmentScoreProviderImpl::ReadScoresFromLastSession`: reads the
    /// results of the last session into memory, then runs `callback`.
    fn read_scores_from_last_session(
        state: &Rc<RefCell<State>>,
        callback: Box<dyn FnOnce()>,
        all_segments: SegmentInfoList,
    ) {
        {
            let mut state = state.borrow_mut();
            // Read results from last session to memory.
            for (id, info) in all_segments {
                Self::read_one(&mut state, id, &info);
            }
            state.initialized = true;
        }
        // The callback runs after the borrow ends, as it may call back in.
        callback();
    }

    /// Stores the scores of one segment, if it has a prediction result. The
    /// first entry of a segment wins, as with `std::map::emplace`.
    fn read_one(state: &mut State, id: SegmentId, info: &SegmentInfo) {
        let Some(prediction_result) = info.prediction_result.as_ref() else {
            return;
        };
        state
            .scores_last_session
            .entry(id)
            .or_insert_with(|| prediction_result.result.clone());
    }
}

impl<'a, S: SegmentInfoSource + ?Sized> SegmentScoreProvider for SegmentScoreProviderImpl<'a, S> {
    fn initialize(&self, callback: Box<dyn FnOnce()>) {
        // The C++ binds the weak pointer of the provider: if the provider is
        // gone, the callback is dropped without running.
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        self.segment_database.get_segment_info_for_segments(
            &self.segment_ids,
            Box::new(move |all_segments| {
                if let Some(state) = weak.upgrade() {
                    SegmentScoreProviderImpl::<S>::read_scores_from_last_session(
                        &state,
                        callback,
                        all_segments,
                    );
                }
            }),
        );
    }

    fn get_segment_score(
        &self,
        segment_id: SegmentId,
        callback: SegmentScoreCallback,
        task_runner: &TaskQueue,
    ) {
        let state = self.state.borrow();
        debug_assert!(state.initialized, "initialize must run first");
        let result = SegmentScore {
            scores: state.scores_last_session.get(&segment_id).cloned(),
        };
        drop(state);
        task_runner.post(move || callback(result));
    }
}

/// `SegmentScoreProvider::Create`.
pub fn create_segment_score_provider<'a, S: SegmentInfoSource + ?Sized>(
    segment_database: &'a S,
    segment_ids: BTreeSet<SegmentId>,
) -> Box<dyn SegmentScoreProvider + 'a> {
    Box::new(SegmentScoreProviderImpl::new(segment_database, segment_ids))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;

    const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
    const VOICE_SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE;

    /// A fake of the segment info database: it keeps the infos in memory.
    #[derive(Default)]
    struct FakeSegmentInfoSource {
        infos: RefCell<Vec<(SegmentId, SegmentInfo)>>,
    }

    impl FakeSegmentInfoSource {
        /// Stores a prediction result for `segment_id`, as `AddPredictionResult`.
        fn add_prediction_result(&self, segment_id: SegmentId, result: f32) {
            let info = SegmentInfo {
                segment_id: Some(segment_id),
                prediction_result: Some(PredictionResult {
                    result: vec![result],
                    ..PredictionResult::default()
                }),
                ..SegmentInfo::default()
            };
            self.infos.borrow_mut().push((segment_id, info));
        }
    }

    impl SegmentInfoSource for FakeSegmentInfoSource {
        fn get_segment_info_for_segments(
            &self,
            segment_ids: &BTreeSet<SegmentId>,
            callback: MultipleSegmentInfoCallback,
        ) {
            let found: SegmentInfoList = self
                .infos
                .borrow()
                .iter()
                .filter(|(id, _)| segment_ids.contains(id))
                .cloned()
                .collect();
            callback(found);
        }
    }

    /// Runs `initialize`, then `get_segment_score`, and returns the score.
    fn get_score(
        provider: &dyn SegmentScoreProvider,
        queue: &TaskQueue,
        segment_id: SegmentId,
    ) -> SegmentScore {
        let result: Rc<RefCell<Option<SegmentScore>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        provider.get_segment_score(
            segment_id,
            Box::new(move |score| *sink.borrow_mut() = Some(score)),
            queue,
        );
        queue.run_until_idle();
        let taken = result.borrow_mut().take();
        taken.expect("the callback ran")
    }

    #[test]
    fn get_segment_score() {
        let source = FakeSegmentInfoSource::default();
        source.add_prediction_result(SEGMENT_ID, 0.6);
        let queue = TaskQueue::default();
        let provider = create_segment_score_provider(&source, BTreeSet::from([SEGMENT_ID]));

        let initialized = Rc::new(Cell::new(false));
        let flag = initialized.clone();
        provider.initialize(Box::new(move || flag.set(true)));
        queue.run_until_idle();
        assert!(initialized.get());

        // Returns results from last session.
        let expected = SegmentScore {
            scores: Some(vec![0.6]),
        };
        assert_eq!(get_score(provider.as_ref(), &queue, SEGMENT_ID), expected);

        // Updating the scores in the current session doesn't affect the get call.
        source.add_prediction_result(SEGMENT_ID, 0.8);
        assert_eq!(get_score(provider.as_ref(), &queue, SEGMENT_ID), expected);

        // Returns empty results when called on a segment with no scores.
        assert_eq!(
            get_score(provider.as_ref(), &queue, VOICE_SEGMENT_ID),
            SegmentScore::default()
        );
    }

    #[test]
    fn first_entry_of_a_segment_wins() {
        let source = FakeSegmentInfoSource::default();
        source.add_prediction_result(SEGMENT_ID, 0.1);
        source.add_prediction_result(SEGMENT_ID, 0.9);
        let queue = TaskQueue::default();
        let provider = create_segment_score_provider(&source, BTreeSet::from([SEGMENT_ID]));
        provider.initialize(Box::new(|| {}));
        queue.run_until_idle();
        assert_eq!(
            get_score(provider.as_ref(), &queue, SEGMENT_ID).scores,
            Some(vec![0.1])
        );
    }

    #[test]
    fn initialize_runs_callback_after_the_read() {
        let source = FakeSegmentInfoSource::default();
        source.add_prediction_result(SEGMENT_ID, 0.6);
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        {
            let provider = SegmentScoreProviderImpl::new(&source, BTreeSet::from([SEGMENT_ID]));
            provider.initialize(Box::new(move || flag.set(true)));
        }
        // The fake answers synchronously inside `initialize`, while the
        // provider is alive, so the callback ran before the provider was
        // dropped.
        assert!(ran.get());
    }
}

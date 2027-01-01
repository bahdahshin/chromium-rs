// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/performance_manager/public/priority/max_vote_aggregator.h
// and of components/performance_manager/priority/max_vote_aggregator.cc.
//
// The C++ heap of votes is an ordered set here. The order of `StampedVote` is
// total, because every vote id is used once, so the top vote is the same.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use components_domain_reliability_s2::voting;

use crate::priority::{Priority, Vote, VoteContext, VoterId, VotingChannel, VotingChannelFactory};

/// The handles of graph nodes that votes are cast on. A handle stands for a
/// `FrameNode*`, `WorkerNode*`, `PageNode*` or `ProcessNode*` of the C++ code.
pub trait NodeHandle: Copy + Ord + Hash + std::fmt::Debug + 'static {}

impl<T: Copy + Ord + Hash + std::fmt::Debug + 'static> NodeHandle for T {}

/// `MaxVoteAggregator::Observer`. The methods have empty default bodies, as
/// in C++. `vote` is `None` when the last vote for the node is removed.
pub trait MaxVoteObserver<Frame, Worker, Page, Process> {
    /// `OnFrameTopVoteChanged`.
    fn on_frame_top_vote_changed(
        &self,
        _frame: Frame,
        _vote: Option<&Vote<Frame, Worker, Page, Process>>,
    ) {
    }

    /// `OnWorkerTopVoteChanged`.
    fn on_worker_top_vote_changed(
        &self,
        _worker: Worker,
        _vote: Option<&Vote<Frame, Worker, Page, Process>>,
    ) {
    }

    /// `OnPageTopVoteChanged`.
    fn on_page_top_vote_changed(
        &self,
        _page: Page,
        _vote: Option<&Vote<Frame, Worker, Page, Process>>,
    ) {
    }

    /// `OnProcessTopVoteChanged`.
    fn on_process_top_vote_changed(
        &self,
        _process: Process,
        _vote: Option<&Vote<Frame, Worker, Page, Process>>,
    ) {
    }
}

/// `MaxVoteAggregator::StampedVote`: a vote with a serial number, so that votes
/// are ordered by value, and then by the order in which they were received.
struct StampedVote<Frame, Worker, Page, Process> {
    vote: Vote<Frame, Worker, Page, Process>,
    vote_id: u32,
}

impl<Frame, Worker, Page, Process> Clone for StampedVote<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    fn clone(&self) -> Self {
        Self {
            vote: self.vote.clone(),
            vote_id: self.vote_id,
        }
    }
}

impl<Frame, Worker, Page, Process> Ord for StampedVote<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    /// `operator<`. Higher vote ids are of lower priority.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.vote
            .value()
            .cmp(&other.vote.value())
            .then_with(|| other.vote_id.cmp(&self.vote_id))
    }
}

impl<Frame, Worker, Page, Process> PartialOrd for StampedVote<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<Frame, Worker, Page, Process> PartialEq for StampedVote<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl<Frame, Worker, Page, Process> Eq for StampedVote<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
}

/// `MaxVoteAggregator::VoteData`: the votes for one vote context.
struct VoteData<Frame, Worker, Page, Process> {
    /// The votes. The top vote is the largest one.
    votes: BTreeSet<StampedVote<Frame, Worker, Page, Process>>,
    /// The vote that each voter has in `votes`.
    handles: HashMap<VoterId, StampedVote<Frame, Worker, Page, Process>>,
}

impl<Frame, Worker, Page, Process> VoteData<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    fn new() -> Self {
        Self {
            votes: BTreeSet::new(),
            handles: HashMap::new(),
        }
    }

    /// Adds or updates the vote of `voter_id`. Returns true if the vote was
    /// added or changed, or false if the same vote was already there. An
    /// update keeps the vote id of the first vote.
    fn set_vote(
        &mut self,
        voter_id: VoterId,
        vote: &Vote<Frame, Worker, Page, Process>,
        vote_id: u32,
    ) -> bool {
        match self.handles.get(&voter_id).cloned() {
            None => {
                let stamped = StampedVote {
                    vote: vote.clone(),
                    vote_id,
                };
                self.votes.insert(stamped.clone());
                self.handles.insert(voter_id, stamped);
                true
            }
            Some(old) => {
                if old.vote == *vote {
                    return false;
                }
                self.votes.remove(&old);
                let stamped = StampedVote {
                    vote: vote.clone(),
                    vote_id: old.vote_id,
                };
                self.votes.insert(stamped.clone());
                self.handles.insert(voter_id, stamped);
                true
            }
        }
    }

    /// Removes the vote of `voter_id`, which must exist.
    ///
    /// # Panics
    ///
    /// Panics if `voter_id` has no vote here, as `CHECK` does in C++.
    fn remove_vote(&mut self, voter_id: VoterId) {
        let old = self.handles.remove(&voter_id);
        assert!(old.is_some(), "the voter has no vote in this context");
        if let Some(old) = old {
            self.votes.remove(&old);
        }
    }

    fn has_vote(&self, voter_id: VoterId) -> bool {
        self.handles.contains_key(&voter_id)
    }

    /// Returns the top vote, or `None` if there are no votes.
    fn top_vote(&self) -> Option<Vote<Frame, Worker, Page, Process>> {
        self.votes.last().map(|stamped| stamped.vote.clone())
    }
}

/// The per-context vote data of a [`MaxVoteAggregator`].
type VoteDataMap<Frame, Worker, Page, Process> =
    BTreeMap<VoteContext<Frame, Worker, Page, Process>, VoteData<Frame, Worker, Page, Process>>;

/// Aggregates the votes of any number of voters, and notifies its observers of
/// the maximum vote for each vote context. New voting channels may be issued at
/// any time.
///
/// Vote contexts are aggregated independently, so observers may cast votes on
/// other vote contexts while they are notified. A change of the top vote of a
/// vote context whose observers are being notified is a cycle, and it panics.
///
/// The aggregator refers to itself through its voting channel factory, so it is
/// used through an `Rc`, and its voting channels are issued by
/// [`MaxVoteAggregator::get_voting_channel`].
pub struct MaxVoteAggregator<
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
> {
    /// The observers, which are not owned.
    observers: ObserverList<dyn MaxVoteObserver<Frame, Worker, Page, Process>>,
    /// The vote contexts whose observers are being notified, innermost last.
    notifying_vote_contexts: RefCell<Vec<VoteContext<Frame, Worker, Page, Process>>>,
    /// Provides the voting channels to the input voters. It is created when
    /// the first channel is issued.
    voting_channel_factory: OnceCell<VotingChannelFactory<Frame, Worker, Page, Process>>,
    /// The next stamped vote id.
    next_vote_id: Cell<u32>,
    /// The received votes.
    vote_data_map: RefCell<VoteDataMap<Frame, Worker, Page, Process>>,
}

impl<Frame: NodeHandle, Worker: NodeHandle, Page: NodeHandle, Process: NodeHandle> Default
    for MaxVoteAggregator<Frame, Worker, Page, Process>
{
    fn default() -> Self {
        Self {
            observers: ObserverList::default(),
            notifying_vote_contexts: RefCell::new(Vec::new()),
            voting_channel_factory: OnceCell::new(),
            next_vote_id: Cell::new(0),
            vote_data_map: RefCell::new(BTreeMap::new()),
        }
    }
}

impl<Frame, Worker, Page, Process> MaxVoteAggregator<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    /// Creates an aggregator with no votes and no observers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Issues a voting channel, which registers a voter.
    pub fn get_voting_channel(self: &Rc<Self>) -> VotingChannel<Frame, Worker, Page, Process> {
        let factory = self.voting_channel_factory.get_or_init(|| {
            let observer: Weak<Self> = Rc::downgrade(self);
            VotingChannelFactory::new(observer)
        });
        factory.build_voting_channel()
    }

    /// Adds an observer. Observers are notified in the order they are added.
    ///
    /// # Panics
    ///
    /// Panics while observers are being notified, as `CHECK` does in C++.
    pub fn add_observer(&self, observer: &Rc<dyn MaxVoteObserver<Frame, Worker, Page, Process>>) {
        assert!(
            self.notifying_vote_contexts.borrow().is_empty(),
            "observers can't be added while being notified"
        );
        self.observers.add(observer);
    }

    /// Removes an observer.
    ///
    /// # Panics
    ///
    /// Panics while observers are being notified, as `CHECK` does in C++.
    pub fn remove_observer(
        &self,
        observer: &Rc<dyn MaxVoteObserver<Frame, Worker, Page, Process>>,
    ) {
        assert!(
            self.notifying_vote_contexts.borrow().is_empty(),
            "observers can't be removed while being notified"
        );
        self.observers.remove(observer);
    }

    /// Returns the current top vote for `vote_context`, or `None` if there are
    /// no votes for it.
    pub fn get_vote(
        &self,
        vote_context: VoteContext<Frame, Worker, Page, Process>,
    ) -> Option<Vote<Frame, Worker, Page, Process>> {
        self.vote_data_map
            .borrow()
            .get(&vote_context)
            .and_then(VoteData::top_vote)
    }

    /// Returns true if at least one vote is cast on `vote_context`.
    pub fn has_votes(&self, vote_context: VoteContext<Frame, Worker, Page, Process>) -> bool {
        // Entries are removed when their last vote is removed.
        self.vote_data_map.borrow().contains_key(&vote_context)
    }

    /// Notifies the observers that the top vote for `vote_context` changed.
    fn notify_top_vote_changed(
        &self,
        vote_context: VoteContext<Frame, Worker, Page, Process>,
        vote: Option<&Vote<Frame, Worker, Page, Process>>,
    ) {
        assert!(
            !self
                .notifying_vote_contexts
                .borrow()
                .contains(&vote_context),
            "A top vote changed while its observers were being notified, which indicates a cycle"
        );
        self.notifying_vote_contexts.borrow_mut().push(vote_context);
        // No borrow is held while an observer runs: it may cast votes.
        self.observers.notify(|observer| match vote_context {
            VoteContext::Frame(frame) => observer.on_frame_top_vote_changed(frame, vote),
            VoteContext::Worker(worker) => observer.on_worker_top_vote_changed(worker, vote),
            VoteContext::Page(page) => observer.on_page_top_vote_changed(page, vote),
            VoteContext::Process(process) => observer.on_process_top_vote_changed(process, vote),
        });
        self.notifying_vote_contexts.borrow_mut().pop();
    }
}

impl<Frame, Worker, Page, Process>
    voting::VoteObserver<VoteContext<Frame, Worker, Page, Process>, Priority>
    for MaxVoteAggregator<Frame, Worker, Page, Process>
where
    Frame: NodeHandle,
    Worker: NodeHandle,
    Page: NodeHandle,
    Process: NodeHandle,
{
    /// `OnVoteSet`. A `None` vote removes the vote of `voter_id`.
    fn on_vote_set(
        &self,
        voter_id: VoterId,
        vote_context: VoteContext<Frame, Worker, Page, Process>,
        vote: Option<&Vote<Frame, Worker, Page, Process>>,
    ) {
        // The notifications may re-enter this method for other vote contexts,
        // so no borrow of `vote_data_map` is held across them.
        let Some(vote) = vote else {
            // Vote removal.
            let (old_top_vote, new_top_vote) = {
                let mut vote_data_map = self.vote_data_map.borrow_mut();
                let Some(vote_data) = vote_data_map.get_mut(&vote_context) else {
                    return;
                };
                if !vote_data.has_vote(voter_id) {
                    return;
                }
                let old_top_vote = vote_data.top_vote();
                vote_data.remove_vote(voter_id);
                let new_top_vote = vote_data.top_vote();
                // The entry is erased before the observers are notified.
                if new_top_vote.is_none() {
                    vote_data_map.remove(&vote_context);
                }
                (old_top_vote, new_top_vote)
            };
            if old_top_vote != new_top_vote {
                self.notify_top_vote_changed(vote_context, new_top_vote.as_ref());
            }
            return;
        };

        // Vote addition or modification. The id is used even if the vote does
        // not change, as in C++.
        let vote_id = self.next_vote_id.get();
        self.next_vote_id.set(vote_id.wrapping_add(1));
        let (old_top_vote, new_top_vote) = {
            let mut vote_data_map = self.vote_data_map.borrow_mut();
            let vote_data = vote_data_map
                .entry(vote_context)
                .or_insert_with(VoteData::new);
            let old_top_vote = vote_data.top_vote();
            if !vote_data.set_vote(voter_id, vote, vote_id) {
                return;
            }
            (old_top_vote, vote_data.top_vote())
        };
        if old_top_vote != new_top_vote {
            self.notify_top_vote_changed(vote_context, new_top_vote.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    type Ctx = VoteContext<u32, u32, u32, u32>;
    type Agg = MaxVoteAggregator<u32, u32, u32, u32>;

    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<(&'static str, u32, Option<Priority>)>>,
    }

    impl MaxVoteObserver<u32, u32, u32, u32> for Recorder {
        fn on_frame_top_vote_changed(&self, frame: u32, vote: Option<&Vote<u32, u32, u32, u32>>) {
            self.calls
                .borrow_mut()
                .push(("frame", frame, vote.map(|v| v.value())));
        }

        fn on_page_top_vote_changed(&self, page: u32, vote: Option<&Vote<u32, u32, u32, u32>>) {
            self.calls
                .borrow_mut()
                .push(("page", page, vote.map(|v| v.value())));
        }
    }

    fn vote(priority: Priority) -> Vote<u32, u32, u32, u32> {
        let reason: &'static str = match priority {
            Priority::BestEffort => "best effort",
            Priority::UserVisible => "visible",
            Priority::UserBlocking => "blocking",
        };
        Vote::new(priority, reason)
    }

    /// An aggregator with a recorder observer.
    fn setup() -> (Rc<Agg>, Rc<Recorder>) {
        let aggregator = Rc::new(Agg::new());
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn MaxVoteObserver<u32, u32, u32, u32>> = recorder.clone();
        aggregator.add_observer(&observer);
        (aggregator, recorder)
    }

    fn submit(channel: &mut VotingChannel<u32, u32, u32, u32>, ctx: Ctx, priority: Priority) {
        channel.submit_vote(ctx, &vote(priority));
    }

    #[test]
    fn top_vote_is_the_maximum_of_the_voters() {
        let (aggregator, recorder) = setup();
        let mut first = aggregator.get_voting_channel();
        let mut second = aggregator.get_voting_channel();
        let ctx = VoteContext::Frame(1);
        assert!(!aggregator.has_votes(ctx));
        submit(&mut first, ctx, Priority::UserVisible);
        assert_eq!(
            aggregator.get_vote(ctx).map(|v| v.value()),
            Some(Priority::UserVisible)
        );
        submit(&mut second, ctx, Priority::UserBlocking);
        assert_eq!(
            aggregator.get_vote(ctx).map(|v| v.value()),
            Some(Priority::UserBlocking)
        );
        submit(&mut second, ctx, Priority::BestEffort);
        assert_eq!(
            aggregator.get_vote(ctx).map(|v| v.value()),
            Some(Priority::UserVisible)
        );
        assert_eq!(
            recorder.calls.borrow().as_slice(),
            &[
                ("frame", 1, Some(Priority::UserVisible)),
                ("frame", 1, Some(Priority::UserBlocking)),
                ("frame", 1, Some(Priority::UserVisible)),
            ]
        );
        first.invalidate_vote(ctx);
        second.invalidate_vote(ctx);
    }

    #[test]
    fn removing_the_last_vote_notifies_with_none() {
        let (aggregator, recorder) = setup();
        let mut channel = aggregator.get_voting_channel();
        let ctx = VoteContext::Page(3);
        submit(&mut channel, ctx, Priority::UserVisible);
        channel.invalidate_vote(ctx);
        assert!(!aggregator.has_votes(ctx));
        assert!(aggregator.get_vote(ctx).is_none());
        assert_eq!(
            recorder.calls.borrow().as_slice(),
            &[("page", 3, Some(Priority::UserVisible)), ("page", 3, None)]
        );
    }

    #[test]
    fn a_changed_vote_with_the_same_value_does_not_notify() {
        let (aggregator, recorder) = setup();
        let mut channel = aggregator.get_voting_channel();
        let ctx = VoteContext::Frame(9);
        submit(&mut channel, ctx, Priority::UserVisible);
        submit(&mut channel, ctx, Priority::UserVisible);
        assert_eq!(recorder.calls.borrow().len(), 1);
        channel.invalidate_vote(ctx);
    }

    #[test]
    fn contexts_are_aggregated_independently() {
        let (aggregator, _recorder) = setup();
        let mut channel = aggregator.get_voting_channel();
        submit(&mut channel, VoteContext::Frame(1), Priority::UserBlocking);
        submit(&mut channel, VoteContext::Frame(2), Priority::BestEffort);
        assert_eq!(
            aggregator
                .get_vote(VoteContext::Frame(2))
                .map(|v| v.value()),
            Some(Priority::BestEffort)
        );
        assert!(aggregator.get_vote(VoteContext::Process(1)).is_none());
        channel.invalidate_vote(VoteContext::Frame(1));
        channel.invalidate_vote(VoteContext::Frame(2));
    }

    #[test]
    fn equal_values_keep_the_first_vote_first() {
        let (aggregator, _recorder) = setup();
        let mut first = aggregator.get_voting_channel();
        let mut second = aggregator.get_voting_channel();
        let ctx = VoteContext::Worker(5);
        // `first` votes before `second`, so its vote is the one kept on top
        // when the values are equal.
        first.submit_vote(ctx, &Vote::new(Priority::UserVisible, "first"));
        second.submit_vote(ctx, &Vote::new(Priority::UserVisible, "second"));
        assert_eq!(
            aggregator.get_vote(ctx).and_then(|v| v.reason()),
            Some("first")
        );
        first.invalidate_vote(ctx);
        second.invalidate_vote(ctx);
    }

    #[test]
    fn removed_observers_are_not_notified() {
        let aggregator = Rc::new(Agg::new());
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn MaxVoteObserver<u32, u32, u32, u32>> = recorder.clone();
        aggregator.add_observer(&observer);
        aggregator.remove_observer(&observer);
        let mut channel = aggregator.get_voting_channel();
        submit(&mut channel, VoteContext::Frame(1), Priority::UserVisible);
        assert!(recorder.calls.borrow().is_empty());
        channel.invalidate_vote(VoteContext::Frame(1));
    }

    #[test]
    fn stamped_vote_order_prefers_the_earlier_vote_on_ties() {
        let older = StampedVote {
            vote: Vote::<u32, u32, u32, u32>::new(Priority::UserVisible, "a"),
            vote_id: 1,
        };
        let newer = StampedVote {
            vote: Vote::<u32, u32, u32, u32>::new(Priority::UserVisible, "b"),
            vote_id: 2,
        };
        assert!(newer < older);
        let higher = StampedVote {
            vote: Vote::<u32, u32, u32, u32>::new(Priority::UserBlocking, "c"),
            vote_id: 9,
        };
        assert!(older < higher);
    }
}

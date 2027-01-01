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

/// The tests of `max_vote_aggregator_unittest.cc`, with the same votes and the
/// same expected values. The vote contexts are node handles: `kVoteContext0`
/// is a frame and `kVoteContext1` a worker, and neither is dereferenced.
#[cfg(test)]
mod cpp_tests {
    use super::*;
    use std::cell::RefCell;

    type Ctx = VoteContext<u32, u32, u32, u32>;
    type Agg = MaxVoteAggregator<u32, u32, u32, u32>;
    type AggVote = Vote<u32, u32, u32, u32>;
    type Channel = VotingChannel<u32, u32, u32, u32>;

    fn vote_context0() -> Ctx {
        VoteContext::Frame(0xDEAD_BEEF)
    }

    fn vote_context1() -> Ctx {
        VoteContext::Worker(0xBAAD_F00D)
    }

    fn low_priority_vote0() -> AggVote {
        Vote::new(Priority::BestEffort, "low reason 0")
    }

    fn low_priority_vote1() -> AggVote {
        Vote::new(Priority::BestEffort, "low reason 1")
    }

    fn medium_priority_vote0() -> AggVote {
        Vote::new(Priority::UserVisible, "medium reason 0")
    }

    fn medium_priority_vote1() -> AggVote {
        Vote::new(Priority::UserVisible, "medium reason 1")
    }

    fn high_priority_vote0() -> AggVote {
        Vote::new(Priority::UserBlocking, "high reason 0")
    }

    fn high_priority_vote1() -> AggVote {
        Vote::new(Priority::UserBlocking, "high reason 1")
    }

    /// `voting::test::DummyVoteObserver`: records the votes that reach it, so
    /// that the tests can count them. `VoterId` is not `Ord`, so the votes are
    /// kept in a list.
    struct DummyVoteObserver {
        factory: OnceCell<VotingChannelFactory<u32, u32, u32, u32>>,
        votes: RefCell<Vec<(VoterId, Ctx, AggVote)>>,
    }

    impl DummyVoteObserver {
        fn new() -> Rc<Self> {
            let observer = Rc::new(Self {
                factory: OnceCell::new(),
                votes: RefCell::new(Vec::new()),
            });
            // The factory needs the observer, which exists only now.
            let weak_self: Weak<Self> = Rc::downgrade(&observer);
            let weak: Weak<dyn voting::VoteObserver<Ctx, Priority>> = weak_self;
            assert!(observer
                .factory
                .set(VotingChannelFactory::new(weak))
                .is_ok());
            observer
        }

        fn build_voting_channel(&self) -> Channel {
            self.factory
                .get()
                .map(VotingChannelFactory::build_voting_channel)
                .unwrap_or_else(|| unreachable!("the factory is set by new"))
        }

        /// `GetVoteCount`.
        fn vote_count(&self) -> usize {
            self.votes.borrow().len()
        }

        /// `HasVote(voter_id, context)`.
        fn has_vote(&self, voter_id: VoterId, context: Ctx) -> bool {
            self.votes
                .borrow()
                .iter()
                .any(|(id, ctx, _)| *id == voter_id && *ctx == context)
        }

        /// `HasVote(voter_id, context, vote)`.
        fn has_vote_with(&self, voter_id: VoterId, context: Ctx, vote: &AggVote) -> bool {
            self.votes
                .borrow()
                .iter()
                .any(|(id, ctx, recorded)| *id == voter_id && *ctx == context && recorded == vote)
        }
    }

    impl voting::VoteObserver<Ctx, Priority> for DummyVoteObserver {
        fn on_vote_set(&self, voter_id: VoterId, context: Ctx, vote: Option<&AggVote>) {
            let mut votes = self.votes.borrow_mut();
            votes.retain(|(id, ctx, _)| !(*id == voter_id && *ctx == context));
            if let Some(vote) = vote {
                votes.push((voter_id, context, vote.clone()));
            }
        }
    }

    /// `ForwardingObserver`: forwards the top votes of the aggregator to a
    /// voting channel of the dummy observer.
    struct ForwardingObserver {
        voting_channel: RefCell<Channel>,
    }

    impl ForwardingObserver {
        fn voter_id(&self) -> VoterId {
            self.voting_channel.borrow().voter_id()
        }
    }

    impl MaxVoteObserver<u32, u32, u32, u32> for ForwardingObserver {
        fn on_frame_top_vote_changed(&self, frame: u32, vote: Option<&AggVote>) {
            self.voting_channel
                .borrow_mut()
                .set_vote_optional(VoteContext::Frame(frame), vote);
        }

        fn on_worker_top_vote_changed(&self, worker: u32, vote: Option<&AggVote>) {
            self.voting_channel
                .borrow_mut()
                .set_vote_optional(VoteContext::Worker(worker), vote);
        }

        fn on_page_top_vote_changed(&self, page: u32, vote: Option<&AggVote>) {
            self.voting_channel
                .borrow_mut()
                .set_vote_optional(VoteContext::Page(page), vote);
        }

        fn on_process_top_vote_changed(&self, process: u32, vote: Option<&AggVote>) {
            self.voting_channel
                .borrow_mut()
                .set_vote_optional(VoteContext::Process(process), vote);
        }
    }

    /// `MaxVoteAggregatorTest`: an aggregator whose top votes are forwarded to
    /// `observer`. The C++ fixture removes the forwarding observer in its
    /// `TearDown`; the observer list holds its observers weakly, so that is
    /// not needed here.
    struct Fixture {
        aggregator: Rc<Agg>,
        // Declared before `observer`: the channel of the forwarding observer
        // must be returned to the factory of `observer` before that factory is
        // dropped.
        forwarding_observer: Rc<ForwardingObserver>,
        _forwarding_dyn: Rc<dyn MaxVoteObserver<u32, u32, u32, u32>>,
        observer: Rc<DummyVoteObserver>,
    }

    impl Fixture {
        fn new() -> Self {
            let aggregator = Rc::new(Agg::new());
            let observer = DummyVoteObserver::new();
            let forwarding_observer = Rc::new(ForwardingObserver {
                voting_channel: RefCell::new(observer.build_voting_channel()),
            });
            let forwarding_dyn: Rc<dyn MaxVoteObserver<u32, u32, u32, u32>> =
                forwarding_observer.clone();
            aggregator.add_observer(&forwarding_dyn);
            Self {
                aggregator,
                forwarding_observer,
                _forwarding_dyn: forwarding_dyn,
                observer,
            }
        }

        fn aggregator_voter_id(&self) -> VoterId {
            self.forwarding_observer.voter_id()
        }
    }

    /// `MaxVoteAggregatorTest.SingleVoter`: a single voter's vote is propagated
    /// upwards.
    #[test]
    fn single_voter() {
        let f = Fixture::new();
        let id = f.aggregator_voter_id();
        let mut voter0 = f.aggregator.get_voting_channel();
        assert!(!f.observer.has_vote(id, vote_context0()));

        voter0.submit_vote(vote_context0(), &low_priority_vote0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &low_priority_vote0()));

        // Change only the reason.
        voter0.change_vote(vote_context0(), &low_priority_vote1());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &low_priority_vote1()));

        // Change the priority.
        voter0.change_vote(vote_context0(), &high_priority_vote0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));

        // Add a vote for a different vote context.
        voter0.submit_vote(vote_context1(), &medium_priority_vote0());
        assert_eq!(f.observer.vote_count(), 2);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));
        assert!(f
            .observer
            .has_vote_with(id, vote_context1(), &medium_priority_vote0()));

        voter0.change_vote(vote_context1(), &high_priority_vote1());
        assert_eq!(f.observer.vote_count(), 2);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));
        assert!(f
            .observer
            .has_vote_with(id, vote_context1(), &high_priority_vote1()));

        // Invalidate the vote for the first vote context.
        voter0.invalidate_vote(vote_context0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(!f.observer.has_vote(id, vote_context0()));
        assert!(f
            .observer
            .has_vote_with(id, vote_context1(), &high_priority_vote1()));

        voter0.invalidate_vote(vote_context1());
        assert_eq!(f.observer.vote_count(), 0);
        assert!(!f.observer.has_vote(id, vote_context0()));
        assert!(!f.observer.has_vote(id, vote_context0()));
    }

    /// `MaxVoteAggregatorTest.TwoVotersOneContext`.
    #[test]
    fn two_voters_one_context() {
        let f = Fixture::new();
        let id = f.aggregator_voter_id();
        let mut voter0 = f.aggregator.get_voting_channel();
        let mut voter1 = f.aggregator.get_voting_channel();
        assert!(!f.observer.has_vote(id, vote_context0()));

        // Submit a first vote to the vote context, using the second voter to
        // test the stability.
        voter1.submit_vote(vote_context0(), &low_priority_vote1());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &low_priority_vote1()));

        // Votes are stable. Voting with the same priority but a different
        // reason does not change the upstream vote.
        voter0.submit_vote(vote_context0(), &low_priority_vote0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &low_priority_vote1()));

        // Change the vote of the first voter to a higher priority. This
        // modifies the upstream.
        voter0.change_vote(vote_context0(), &high_priority_vote0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));

        // Change the vote of the second voter to a higher priority, but still
        // lower than the first voter's vote.
        voter1.change_vote(vote_context0(), &medium_priority_vote1());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));

        // Invalidate the top vote. The second voter now dictates the top vote.
        voter0.invalidate_vote(vote_context0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &medium_priority_vote1()));

        // Invalidate the vote of the second voter. The upstream vote is
        // invalidated too.
        voter1.invalidate_vote(vote_context0());
        assert_eq!(f.observer.vote_count(), 0);
        assert!(!f.observer.has_vote(id, vote_context0()));
    }

    /// `MaxVoteAggregatorTest.TwoVotersMultipleContext`: each context is
    /// aggregated independently.
    #[test]
    fn two_voters_multiple_context() {
        let f = Fixture::new();
        let id = f.aggregator_voter_id();
        let mut voter0 = f.aggregator.get_voting_channel();
        let mut voter1 = f.aggregator.get_voting_channel();

        // Vote for vote context 0, with the first voter submitting the higher
        // priority vote.
        voter0.submit_vote(vote_context0(), &high_priority_vote0());
        voter1.submit_vote(vote_context0(), &medium_priority_vote1());

        // Vote for vote context 1, with the second voter submitting the higher
        // priority vote.
        voter0.submit_vote(vote_context1(), &low_priority_vote0());
        voter1.submit_vote(vote_context1(), &medium_priority_vote1());

        // There is an aggregated vote for each context.
        assert_eq!(f.observer.vote_count(), 2);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));
        assert!(f
            .observer
            .has_vote_with(id, vote_context1(), &medium_priority_vote1()));

        // Cleanup.
        voter0.invalidate_vote(vote_context0());
        voter0.invalidate_vote(vote_context1());
        voter1.invalidate_vote(vote_context0());
        voter1.invalidate_vote(vote_context1());
        assert_eq!(f.observer.vote_count(), 0);
    }

    /// `MaxVoteAggregatorTest.LotsOfVoters`: an arbitrary number of voters is
    /// supported.
    #[test]
    fn lots_of_voters() {
        const NUM_VOTERS: usize = 2000;
        let f = Fixture::new();
        let id = f.aggregator_voter_id();
        let mut voters: Vec<Channel> = Vec::with_capacity(NUM_VOTERS);
        for _ in 0..NUM_VOTERS {
            voters.push(f.aggregator.get_voting_channel());
        }

        for voter in voters.iter_mut() {
            voter.submit_vote(vote_context0(), &low_priority_vote0());
        }
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &low_priority_vote0()));

        // The C++ test picks a random voter. The top vote does not depend on
        // which voter changes, so a fixed one is used here.
        let chosen_voter_index = 1234;
        voters[chosen_voter_index].change_vote(vote_context0(), &high_priority_vote0());
        assert_eq!(f.observer.vote_count(), 1);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));

        // Cleanup.
        for voter in voters.iter_mut() {
            voter.invalidate_vote(vote_context0());
        }
        assert_eq!(f.observer.vote_count(), 0);
    }

    /// `MaxVoteAggregatorTest.HasVotes`.
    #[test]
    fn has_votes() {
        let f = Fixture::new();
        let mut voter0 = f.aggregator.get_voting_channel();
        let mut voter1 = f.aggregator.get_voting_channel();
        assert!(!f.aggregator.has_votes(vote_context0()));

        voter0.set_vote(vote_context0(), &low_priority_vote0());
        voter1.set_vote(vote_context0(), &high_priority_vote1());
        assert!(f.aggregator.has_votes(vote_context0()));
        assert!(!f.aggregator.has_votes(vote_context1()));

        // Still has a vote as long as one voter has a vote.
        voter1.set_vote_optional(vote_context0(), None);
        assert!(f.aggregator.has_votes(vote_context0()));

        voter0.set_vote_optional(vote_context0(), None);
        assert!(!f.aggregator.has_votes(vote_context0()));
    }

    /// `MaxVoteAggregatorTest.GetVote`.
    #[test]
    fn get_vote() {
        let f = Fixture::new();
        let mut voter0 = f.aggregator.get_voting_channel();
        let mut voter1 = f.aggregator.get_voting_channel();
        assert_eq!(f.aggregator.get_vote(vote_context0()), None);

        voter0.set_vote(vote_context0(), &low_priority_vote0());
        assert_eq!(
            f.aggregator.get_vote(vote_context0()),
            Some(low_priority_vote0())
        );

        voter1.set_vote(vote_context0(), &high_priority_vote1());
        assert_eq!(
            f.aggregator.get_vote(vote_context0()),
            Some(high_priority_vote1())
        );
        assert_eq!(f.aggregator.get_vote(vote_context1()), None);

        voter1.set_vote_optional(vote_context0(), None);
        assert_eq!(
            f.aggregator.get_vote(vote_context0()),
            Some(low_priority_vote0())
        );

        voter0.set_vote_optional(vote_context0(), None);
        assert_eq!(f.aggregator.get_vote(vote_context0()), None);
    }

    /// `LoopbackObserver`: casts `vote_to_cast` on `to_context` when the frame
    /// `from_frame` gets a top vote.
    struct LoopbackObserver {
        loopback: RefCell<Channel>,
        from_frame: u32,
        to_context: Ctx,
        vote_to_cast: AggVote,
    }

    impl MaxVoteObserver<u32, u32, u32, u32> for LoopbackObserver {
        fn on_frame_top_vote_changed(&self, frame: u32, vote: Option<&AggVote>) {
            if frame == self.from_frame {
                let vote_to_cast = vote.map(|_| &self.vote_to_cast);
                self.loopback
                    .borrow_mut()
                    .set_vote_optional(self.to_context, vote_to_cast);
            }
        }
    }

    /// `MaxVoteAggregatorTest.ReentrantVoteOnOtherContext`: an observer casts
    /// a vote on another vote context while it is notified.
    #[test]
    fn reentrant_vote_on_other_context() {
        let f = Fixture::new();
        let loopback = Rc::new(LoopbackObserver {
            loopback: RefCell::new(f.aggregator.get_voting_channel()),
            from_frame: 0xDEAD_BEEF,
            to_context: vote_context1(),
            vote_to_cast: medium_priority_vote1(),
        });
        let loopback_dyn: Rc<dyn MaxVoteObserver<u32, u32, u32, u32>> = loopback.clone();
        f.aggregator.add_observer(&loopback_dyn);
        let id = f.aggregator_voter_id();

        let mut voter0 = f.aggregator.get_voting_channel();
        voter0.set_vote(vote_context0(), &high_priority_vote0());
        assert_eq!(f.observer.vote_count(), 2);
        assert!(f
            .observer
            .has_vote_with(id, vote_context0(), &high_priority_vote0()));
        assert!(f
            .observer
            .has_vote_with(id, vote_context1(), &medium_priority_vote1()));

        voter0.set_vote_optional(vote_context0(), None);
        assert_eq!(f.observer.vote_count(), 0);
    }

    /// `MaxVoteAggregatorTest.ReentrantVoteOnSameContext`: an observer that
    /// changes the top vote of the context it is notified about is caught.
    #[test]
    fn reentrant_vote_on_same_context() {
        let f = Fixture::new();
        let loopback = Rc::new(LoopbackObserver {
            loopback: RefCell::new(f.aggregator.get_voting_channel()),
            from_frame: 0xDEAD_BEEF,
            to_context: vote_context0(),
            vote_to_cast: high_priority_vote1(),
        });
        let loopback_dyn: Rc<dyn MaxVoteObserver<u32, u32, u32, u32>> = loopback.clone();
        f.aggregator.add_observer(&loopback_dyn);

        let mut voter0 = f.aggregator.get_voting_channel();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            voter0.set_vote(vote_context0(), &low_priority_vote0());
        }));
        // The aggregator is left in the middle of a notification, so the
        // channels cannot be dropped: their drop asserts that their votes are
        // gone. They are leaked instead.
        std::mem::forget(voter0);
        std::mem::forget(loopback.loopback.replace(Channel::default()));
        // The factory of the aggregator asserts that its channels are returned,
        // so the fixture is leaked too.
        std::mem::forget(f);
        let message = match result {
            Ok(()) => None,
            Err(payload) => payload
                .downcast_ref::<&str>()
                .map(|text| text.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned()),
        };
        assert!(
            message
                .as_deref()
                .is_some_and(|message| message.contains("which indicates a cycle")),
            "unexpected result {message:?}"
        );
    }
}

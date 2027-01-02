// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/performance_manager/public/voting/voting.h.
//!
//! The four classes of the C++ header are [`Vote`], [`VoteObserver`],
//! [`VotingChannel`] and [`VotingChannelFactory`]. The observer owns the
//! factory in the C++ code, so the factory holds a `Weak` reference to the
//! observer. A channel holds the factory state through an `Rc`, so it can
//! outlive the factory. The C++ `DCHECK` that all channels are gone when the
//! factory is destroyed is a `debug_assert!` in `Drop`.
//!
//! The votes map of each channel is kept in all builds. The C++ keeps it only
//! when `DCHECK_IS_ON()`, and only checks it in those builds.
//!
//! The types are not thread-safe, as in the C++ code.

use std::cell::Cell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

/// `internal::IsNullContext`. A pointer is null when it is null. Other kinds of
/// context are never null, which is the default.
pub trait NullableContext {
    /// Returns true if the context is null.
    fn is_null_context(&self) -> bool {
        false
    }
}

impl<T: ?Sized> NullableContext for *const T {
    fn is_null_context(&self) -> bool {
        self.is_null()
    }
}

impl<T: ?Sized> NullableContext for *mut T {
    fn is_null_context(&self) -> bool {
        self.is_null()
    }
}

/// The type of a vote, with its default: the `DefaultVote` template argument
/// of `Vote` in C++.
pub trait VoteType: Clone + PartialEq {
    /// The vote of a `Vote` that is made with `Vote()`.
    const DEFAULT_VOTE: Self;
}

/// `Vote<ContextType, VoteType, DefaultVote>`: a single vote. Copyable, so it
/// can be kept in containers.
#[derive(Debug)]
pub struct Vote<C, V> {
    vote: V,
    /// `NOTE: reason must be a static string.` `None` makes the vote invalid.
    reason: Option<&'static str>,
    _context: PhantomData<fn(C)>,
}

impl<C, V: Clone> Clone for Vote<C, V> {
    fn clone(&self) -> Self {
        Self {
            vote: self.vote.clone(),
            reason: self.reason,
            _context: PhantomData,
        }
    }
}

impl<C, V: VoteType> Default for Vote<C, V> {
    /// `Vote()`: the default vote, without a reason, so it is not valid.
    fn default() -> Self {
        Self {
            vote: V::DEFAULT_VOTE,
            reason: None,
            _context: PhantomData,
        }
    }
}

impl<C, V: VoteType> Vote<C, V> {
    /// `Vote(VoteType vote, const char* reason)`.
    pub fn new(vote: V, reason: &'static str) -> Self {
        Self {
            vote,
            reason: Some(reason),
            _context: PhantomData,
        }
    }

    /// `value()`.
    pub fn value(&self) -> V {
        self.vote.clone()
    }

    /// `reason()`: the static reason, or `None` for a vote without one.
    pub fn reason(&self) -> Option<&'static str> {
        self.reason
    }

    /// `IsValid()`: a valid vote has a reason.
    pub fn is_valid(&self) -> bool {
        self.reason.is_some()
    }
}

impl<C, V: PartialEq> PartialEq for Vote<C, V> {
    /// `operator==`. The reasons are compared by their text, as `strcmp` does.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if either vote has no reason, as the C++ `DCHECK`s
    /// do.
    fn eq(&self, other: &Self) -> bool {
        debug_assert!(self.reason.is_some());
        debug_assert!(other.reason.is_some());
        self.vote == other.vote && self.reason == other.reason
    }
}

/// `VoterId<VoteImpl>`: identifies a voting channel. Zero is the null id.
///
/// The C++ id is typed by the vote type. This id is not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct VoterId(u32);

impl VoterId {
    /// `FromUnsafeValue`.
    pub fn from_unsafe_value(value: u32) -> Self {
        Self(value)
    }

    /// `is_null()`.
    pub fn is_null(&self) -> bool {
        self.0 == 0
    }

    /// The number of the id.
    pub fn value(&self) -> u32 {
        self.0
    }
}

/// `VoteObserver<VoteImpl>`: receives every vote that is set, changed or
/// removed through a channel.
pub trait VoteObserver<C, V> {
    /// `OnVoteSet`. Called when the vote for `context` is set or changed, and
    /// with `None` when it is removed. `voter_id` identifies the channel.
    fn on_vote_set(&self, voter_id: VoterId, context: C, vote: Option<&Vote<C, V>>);
}

/// The state that a factory and its channels share: `VotingChannelFactory`'s
/// members in C++.
struct FactoryState<C: 'static, V: 'static> {
    /// The observer. The C++ code keeps a raw pointer.
    observer: Weak<dyn VoteObserver<C, V>>,
    issued: Cell<usize>,
    outstanding: Cell<usize>,
}

impl<C: 'static, V: 'static> FactoryState<C, V> {
    /// `OnVotingChannelDestroyed`.
    fn on_voting_channel_destroyed(&self) {
        let outstanding = self.outstanding.get();
        debug_assert!(outstanding > 0);
        self.outstanding.set(outstanding.saturating_sub(1));
    }

    /// `GetObserver`: the observer, if it is still alive.
    fn observer(&self) -> Option<Rc<dyn VoteObserver<C, V>>> {
        self.observer.upgrade()
    }
}

/// `VotingChannelFactory<VoteImpl>`: issues channels that route votes to an
/// observer. Owned by the observer.
pub struct VotingChannelFactory<C: 'static, V: 'static> {
    state: Rc<FactoryState<C, V>>,
}

impl<C: 'static, V: 'static> VotingChannelFactory<C, V> {
    /// `VotingChannelFactory(VoteObserver* observer)`. The observer must be
    /// alive when votes are set.
    pub fn new(observer: Weak<dyn VoteObserver<C, V>>) -> Self {
        debug_assert!(observer.strong_count() > 0);
        Self {
            state: Rc::new(FactoryState {
                observer,
                issued: Cell::new(0),
                outstanding: Cell::new(0),
            }),
        }
    }

    /// `BuildVotingChannel()`. Voter ids start at 1.
    pub fn build_voting_channel(&self) -> VotingChannel<C, V> {
        self.state.outstanding.set(self.state.outstanding.get() + 1);
        let issued = self.state.issued.get() + 1;
        self.state.issued.set(issued);
        // The C++ code converts the count to a 32-bit id, and so does this.
        let voter_id = VoterId::from_unsafe_value(issued as u32);
        debug_assert!(!voter_id.is_null());
        VotingChannel::new_for_factory(Rc::clone(&self.state), voter_id)
    }

    /// `voting_channels_issued()`.
    pub fn voting_channels_issued(&self) -> usize {
        self.state.issued.get()
    }

    /// `voting_channels_outstanding()`.
    pub fn voting_channels_outstanding(&self) -> usize {
        self.state.outstanding.get()
    }
}

impl<C: 'static, V: 'static> Drop for VotingChannelFactory<C, V> {
    /// `~VotingChannelFactory`. Every channel must be gone before the factory.
    fn drop(&mut self) {
        debug_assert_eq!(self.state.outstanding.get(), 0);
    }
}

/// `VotingChannel<VoteImpl>`: the channel a voter uses to set its votes. It is
/// not copyable, and it must be reset or dropped before its factory.
pub struct VotingChannel<C: 'static, V: 'static> {
    /// The factory that issued the channel. `None` for an invalid channel.
    factory: Option<Rc<FactoryState<C, V>>>,
    voter_id: VoterId,
    /// The votes that are set and not yet invalidated, by context.
    votes: Vec<(C, Vote<C, V>)>,
}

impl<C: 'static, V: 'static> Default for VotingChannel<C, V> {
    /// `VotingChannel()`: a channel that is not valid.
    fn default() -> Self {
        Self {
            factory: None,
            voter_id: VoterId::default(),
            votes: Vec::new(),
        }
    }
}

impl<C: 'static, V: 'static> VotingChannel<C, V> {
    /// `VotingChannel(PassKey, factory, voter_id)`. Only the factory makes
    /// channels.
    fn new_for_factory(factory: Rc<FactoryState<C, V>>, voter_id: VoterId) -> Self {
        Self {
            factory: Some(factory),
            voter_id,
            votes: Vec::new(),
        }
    }

    /// `IsValid()`: the channel has a factory and a voter id.
    pub fn is_valid(&self) -> bool {
        self.factory.is_some() && !self.voter_id.is_null()
    }

    /// `voter_id()`.
    pub fn voter_id(&self) -> VoterId {
        self.voter_id
    }

    /// `Reset()`: gives the channel back to its factory. The channel is then
    /// not valid. Does nothing for a channel that is not valid.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if a vote is still set, as the C++ `DCHECK` does.
    pub fn reset(&mut self) {
        let Some(factory) = self.factory.take() else {
            return;
        };
        debug_assert!(!self.voter_id.is_null());
        factory.on_voting_channel_destroyed();
        self.voter_id = VoterId::default();
        debug_assert!(self.votes.is_empty());
    }

    /// `Take(VotingChannel&& rhs)`: resets this channel, then takes the state
    /// of `rhs`, which becomes invalid. The C++ move operations use it.
    pub fn take(&mut self, rhs: &mut Self) {
        self.reset();
        self.factory = rhs.factory.take();
        self.voter_id = std::mem::take(&mut rhs.voter_id);
        self.votes = std::mem::take(&mut rhs.votes);
    }
}

impl<C: 'static, V: 'static> Drop for VotingChannel<C, V> {
    /// `~VotingChannel`.
    fn drop(&mut self) {
        self.reset();
    }
}

impl<C, V> VotingChannel<C, V>
where
    C: 'static + Clone + PartialEq + NullableContext,
    V: 'static + Clone,
{
    /// `SetVote(context, vote)`: sets or updates the vote for `context`.
    ///
    /// # Panics
    ///
    /// Panics if `context` is null, as the C++ `CHECK` does. Panics in debug
    /// builds if the channel is not valid.
    pub fn set_vote(&mut self, context: C, vote: &Vote<C, V>) {
        self.set_vote_optional(context, Some(vote));
    }

    /// `SetVote(context, optional vote)`: sets the vote for `context`, or
    /// removes it with `None`.
    ///
    /// # Panics
    ///
    /// Panics if `context` is null, as the C++ `CHECK` does. Panics in debug
    /// builds if the channel is not valid.
    pub fn set_vote_optional(&mut self, context: C, vote: Option<&Vote<C, V>>) {
        debug_assert!(self.is_valid());
        assert!(
            !context.is_null_context(),
            "the context of a vote must not be null"
        );

        match vote {
            Some(vote) => match self.votes.iter_mut().find(|entry| entry.0 == context) {
                Some(entry) => entry.1 = vote.clone(),
                None => self.votes.push((context.clone(), vote.clone())),
            },
            None => self.votes.retain(|entry| entry.0 != context),
        }

        if let Some(factory) = &self.factory {
            if let Some(observer) = factory.observer() {
                observer.on_vote_set(self.voter_id, context, vote);
            }
        }
    }

    /// `SubmitVote`, a legacy alias of `set_vote`.
    pub fn submit_vote(&mut self, context: C, vote: &Vote<C, V>) {
        self.set_vote(context, vote);
    }

    /// `ChangeVote`, a legacy alias of `set_vote`.
    pub fn change_vote(&mut self, context: C, new_vote: &Vote<C, V>) {
        self.set_vote(context, new_vote);
    }

    /// `InvalidateVote`: removes the vote for `context`.
    pub fn invalidate_vote(&mut self, context: C) {
        self.set_vote_optional(context, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A context. Zero is null, so the null check can be tested.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Ctx(u32);

    impl NullableContext for Ctx {
        fn is_null_context(&self) -> bool {
            self.0 == 0
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Priority {
        Low,
        High,
    }

    impl VoteType for Priority {
        const DEFAULT_VOTE: Self = Priority::Low;
    }

    type TestVote = Vote<Ctx, Priority>;

    /// One call of `on_vote_set`.
    #[derive(Debug, Clone, PartialEq)]
    struct Call {
        voter_id: VoterId,
        context: Ctx,
        vote: Option<TestVote>,
    }

    #[derive(Default)]
    struct RecordingObserver {
        calls: RefCell<Vec<Call>>,
    }

    impl VoteObserver<Ctx, Priority> for RecordingObserver {
        fn on_vote_set(&self, voter_id: VoterId, context: Ctx, vote: Option<&TestVote>) {
            self.calls.borrow_mut().push(Call {
                voter_id,
                context,
                vote: vote.cloned(),
            });
        }
    }

    fn make_factory(observer: &Rc<RecordingObserver>) -> VotingChannelFactory<Ctx, Priority> {
        let concrete = Rc::downgrade(observer);
        let weak: Weak<dyn VoteObserver<Ctx, Priority>> = concrete;
        VotingChannelFactory::new(weak)
    }

    #[test]
    fn vote_default_is_invalid_with_default_value() {
        let vote = TestVote::default();
        assert_eq!(vote.value(), Priority::Low);
        assert_eq!(vote.reason(), None);
        assert!(!vote.is_valid());
    }

    #[test]
    fn vote_equality_compares_value_and_reason_text() {
        let a = TestVote::new(Priority::High, "reason");
        let same = TestVote::new(Priority::High, "reason");
        assert!(a == same);
        assert!(a.is_valid());
        assert_eq!(a.reason(), Some("reason"));
        assert!(a != TestVote::new(Priority::Low, "reason"));
        assert!(a != TestVote::new(Priority::High, "other"));
    }

    #[test]
    fn null_contexts_are_detected() {
        assert!(std::ptr::null::<u8>().is_null_context());
        let byte = 1u8;
        assert!(!(&byte as *const u8).is_null_context());
    }

    #[test]
    fn voter_ids_start_at_one() {
        let observer = Rc::new(RecordingObserver::default());
        let factory = make_factory(&observer);
        let channel = factory.build_voting_channel();
        assert!(channel.is_valid());
        assert_eq!(channel.voter_id().value(), 1);
        assert_eq!(factory.voting_channels_issued(), 1);
        assert_eq!(factory.voting_channels_outstanding(), 1);
    }

    #[test]
    fn default_channel_is_invalid() {
        let channel = VotingChannel::<Ctx, Priority>::default();
        assert!(!channel.is_valid());
        assert!(channel.voter_id().is_null());
    }

    #[test]
    fn set_and_invalidate_notify_the_observer() {
        let observer = Rc::new(RecordingObserver::default());
        let factory = make_factory(&observer);
        let mut channel = factory.build_voting_channel();
        let vote = TestVote::new(Priority::High, "set");

        channel.set_vote(Ctx(5), &vote);
        channel.submit_vote(Ctx(6), &vote);
        channel.change_vote(Ctx(6), &TestVote::new(Priority::Low, "changed"));
        channel.invalidate_vote(Ctx(5));

        let calls = observer.calls.borrow();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0].context, Ctx(5));
        assert_eq!(calls[0].voter_id.value(), 1);
        assert_eq!(
            calls[0].vote.as_ref().map(TestVote::value),
            Some(Priority::High)
        );
        assert_eq!(
            calls[2].vote.as_ref().and_then(TestVote::reason),
            Some("changed")
        );
        assert_eq!(calls[3].context, Ctx(5));
        assert!(calls[3].vote.is_none());
        drop(calls);

        channel.invalidate_vote(Ctx(6));
        channel.reset();
    }

    #[test]
    fn channels_count_outstanding_and_return_on_drop() {
        let observer = Rc::new(RecordingObserver::default());
        let factory = make_factory(&observer);
        let first = factory.build_voting_channel();
        let second = factory.build_voting_channel();
        assert_eq!(second.voter_id().value(), 2);
        assert_eq!(factory.voting_channels_issued(), 2);
        assert_eq!(factory.voting_channels_outstanding(), 2);

        drop(first);
        assert_eq!(factory.voting_channels_outstanding(), 1);
        drop(second);
        assert_eq!(factory.voting_channels_outstanding(), 0);
        assert_eq!(factory.voting_channels_issued(), 2);
    }

    #[test]
    fn take_moves_the_channel_and_invalidates_the_source() {
        let observer = Rc::new(RecordingObserver::default());
        let factory = make_factory(&observer);
        let mut source = factory.build_voting_channel();
        let mut target = VotingChannel::default();
        target.take(&mut source);
        assert!(!source.is_valid());
        assert!(target.is_valid());
        assert_eq!(target.voter_id().value(), 1);
        assert_eq!(factory.voting_channels_outstanding(), 1);

        target.set_vote(Ctx(9), &TestVote::new(Priority::High, "moved"));
        assert_eq!(observer.calls.borrow().len(), 1);
        target.invalidate_vote(Ctx(9));
    }

    #[test]
    #[should_panic(expected = "must not be null")]
    fn null_context_is_refused() {
        let observer = Rc::new(RecordingObserver::default());
        let factory = make_factory(&observer);
        let mut channel = factory.build_voting_channel();
        channel.set_vote(Ctx(0), &TestVote::new(Priority::High, "null"));
    }

    #[test]
    fn observer_dropped_before_vote_is_not_notified() {
        let observer = Rc::new(RecordingObserver::default());
        let factory = make_factory(&observer);
        let mut channel = factory.build_voting_channel();
        drop(observer);
        channel.set_vote(Ctx(3), &TestVote::new(Priority::High, "lost"));
        channel.invalidate_vote(Ctx(3));
    }
}

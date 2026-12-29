// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/loopback_coordinator.h` and `.cc`.
//!
//! The C++ keeps raw pointers to the loopback sources and observers, which
//! their owners keep alive. Here they are `Weak` pointers, so that a dropped
//! source or observer is never used. The C++ `std::set`s are ordered by
//! address. The `BTreeMap`s here use the same address as the key, so members
//! and observers are visited in the same order as in the C++.
//!
//! The coordinator is shared with `Rc`, and its methods take `&self`, with a
//! `RefCell` inside. Observers and listeners are called after the borrow is
//! released, so a callback may call back into the coordinator.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::token::UnguessableToken;

use crate::loopback_source::LoopbackSource;

/// The address of the object that `ptr` points to. Used as the identity of
/// sources and observers. It is compared, never dereferenced.
fn address_of<T: ?Sized>(ptr: *const T) -> usize {
    ptr as *const () as usize
}

/// `LoopbackCoordinator::Member`: a source and the group it belongs to.
#[derive(Clone)]
pub struct Member {
    pub group_id: UnguessableToken,
    pub loopback_source: Weak<dyn LoopbackSource>,
}

impl Member {
    /// The identity of the source. Members are ordered by it.
    fn key(&self) -> usize {
        address_of(self.loopback_source.as_ptr())
    }
}

impl PartialEq for Member {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Member {}

impl PartialOrd for Member {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Member {
    /// `Member::operator<`: compares the sources by address.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

/// `LoopbackCoordinator::Observer`.
pub trait Observer {
    /// Called after a member has been added.
    fn on_member_added(&self, member: &Member);

    /// Called just before a member is removed.
    fn on_member_removed(&self, member: &Member);
}

#[derive(Default)]
struct CoordinatorState {
    /// All added members, by the address of their source.
    members: BTreeMap<usize, Member>,
    /// Observers, to be notified of membership changes, by their address. An
    /// observer is registered once, so it is never notified twice.
    observers: BTreeMap<usize, Weak<dyn Observer>>,
}

/// `audio::LoopbackCoordinator`.
#[derive(Default)]
pub struct LoopbackCoordinator {
    state: RefCell<CoordinatorState>,
}

impl Drop for LoopbackCoordinator {
    /// `~LoopbackCoordinator()`: CHECKs that there are no observers and no
    /// members left.
    ///
    /// # Panics
    ///
    /// If observers or members are still registered, as the C++ CHECK does.
    fn drop(&mut self) {
        let state = self.state.borrow();
        assert!(
            state.observers.is_empty(),
            "LoopbackCoordinator destroyed with active observers."
        );
        assert!(
            state.members.is_empty(),
            "LoopbackCoordinator destroyed with active members."
        );
    }
}

impl LoopbackCoordinator {
    /// `LoopbackCoordinator()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// The observers that are still alive, copied out so that no borrow is
    /// held while they are called.
    fn live_observers(&self) -> Vec<Rc<dyn Observer>> {
        self.state
            .borrow()
            .observers
            .values()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// `AddMember()`: adds a member, and notifies the observers. Adding a source
    /// that is already a member does nothing.
    pub fn add_member(
        &self,
        group_id: &UnguessableToken,
        loopback_source: &Rc<dyn LoopbackSource>,
    ) {
        let member = Member {
            group_id: *group_id,
            loopback_source: Rc::downgrade(loopback_source),
        };
        let key = address_of(Rc::as_ptr(loopback_source));
        {
            let mut state = self.state.borrow_mut();
            if state.members.contains_key(&key) {
                // Already added.
                return;
            }
            state.members.insert(key, member.clone());
        }
        for observer in self.live_observers() {
            observer.on_member_added(&member);
        }
    }

    /// `RemoveMember()`: notifies the observers, then removes the member. A
    /// source that is not a member does nothing.
    pub fn remove_member(&self, loopback_source: &Rc<dyn LoopbackSource>) {
        let key = address_of(Rc::as_ptr(loopback_source));
        let Some(member) = self.state.borrow().members.get(&key).cloned() else {
            // Already removed.
            return;
        };
        // Per the contract, the observers are notified before the removal.
        for observer in self.live_observers() {
            observer.on_member_removed(&member);
        }
        self.state.borrow_mut().members.remove(&key);
    }

    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.state
            .borrow_mut()
            .observers
            .insert(address_of(Rc::as_ptr(observer)), Rc::downgrade(observer));
    }

    /// `RemoveObserver()`. An observer that is not registered does nothing.
    pub fn remove_observer(&self, observer: &dyn Observer) {
        self.state
            .borrow_mut()
            .observers
            .remove(&address_of(observer as *const dyn Observer));
    }

    /// `ForEachMember()`: runs `callback` for each member, in address order.
    /// The callback runs on a copy of the members, so it may change them.
    pub fn for_each_member(&self, mut callback: impl FnMut(&Member)) {
        let members: Vec<Member> = self.state.borrow().members.values().cloned().collect();
        for member in &members {
            callback(member);
        }
    }
}

/// `LoopbackGroupObserver::Listener`: receives the sources that join or leave
/// a group.
pub trait Listener {
    /// Called when a source is added to the observed group.
    fn on_source_added(&self, source: Rc<dyn LoopbackSource>);

    /// Called when a source is removed from the observed group.
    fn on_source_removed(&self, source: Rc<dyn LoopbackSource>);
}

/// `LoopbackGroupObserver::Matcher`: decides which members the observer sees.
pub trait Matcher {
    /// Whether `member` is observed.
    fn matches(&self, member: &Member) -> bool;
}

/// Observes the members of the groups that match a `Matcher`.
pub struct LoopbackGroupObserver {
    /// The observer's own `Rc`, to register it with the coordinator.
    self_weak: Weak<LoopbackGroupObserver>,
    coordinator: Rc<LoopbackCoordinator>,
    matcher: Box<dyn Matcher>,
    /// `listener_`: set while the observer is observing.
    listener: RefCell<Option<Weak<dyn Listener>>>,
}

/// Matches the members of one group.
struct MatchingGroupIdMatcher {
    group_id_to_match: UnguessableToken,
}

impl Matcher for MatchingGroupIdMatcher {
    fn matches(&self, member: &Member) -> bool {
        member.group_id == self.group_id_to_match
    }
}

/// Matches the members of all groups except one.
struct ExcludingGroupIdMatcher {
    group_id_to_exclude: UnguessableToken,
}

impl Matcher for ExcludingGroupIdMatcher {
    fn matches(&self, member: &Member) -> bool {
        member.group_id != self.group_id_to_exclude
    }
}

impl LoopbackGroupObserver {
    /// `LoopbackGroupObserver(LoopbackCoordinator*, std::unique_ptr<Matcher>)`.
    pub fn new(coordinator: Rc<LoopbackCoordinator>, matcher: Box<dyn Matcher>) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            coordinator,
            matcher,
            listener: RefCell::new(None),
        })
    }

    /// `CreateMatchingGroupObserver()`: observes the members of `group_id`.
    pub fn create_matching_group_observer(
        coordinator: &Rc<LoopbackCoordinator>,
        group_id: &UnguessableToken,
    ) -> Rc<Self> {
        Self::new(
            Rc::clone(coordinator),
            Box::new(MatchingGroupIdMatcher {
                group_id_to_match: *group_id,
            }),
        )
    }

    /// `CreateExcludingGroupObserver()`: observes the members of all groups
    /// except `group_id`.
    pub fn create_excluding_group_observer(
        coordinator: &Rc<LoopbackCoordinator>,
        group_id: &UnguessableToken,
    ) -> Rc<Self> {
        Self::new(
            Rc::clone(coordinator),
            Box::new(ExcludingGroupIdMatcher {
                group_id_to_exclude: *group_id,
            }),
        )
    }

    /// The listener, if the observer is observing and the listener is alive.
    fn listener(&self) -> Option<Rc<dyn Listener>> {
        self.listener.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `StartObserving()`: registers with the coordinator, to receive the
    /// events. Does nothing when it is already observing.
    pub fn start_observing(&self, listener: &Rc<dyn Listener>) {
        if self.listener.borrow().is_some() {
            return;
        }
        *self.listener.borrow_mut() = Some(Rc::downgrade(listener));
        if let Some(observer) = self.self_weak.upgrade() {
            let observer: Rc<dyn Observer> = observer;
            self.coordinator.add_observer(&observer);
        }
    }

    /// `StopObserving()`: unregisters from the coordinator. Does nothing when
    /// it is not observing.
    pub fn stop_observing(&self) {
        if self.listener.borrow().is_none() {
            return;
        }
        self.coordinator.remove_observer(self);
        *self.listener.borrow_mut() = None;
    }

    /// `ForEachSource()`: runs `callback` for each observed source, including
    /// those that were members before the observer started.
    pub fn for_each_source(&self, mut callback: impl FnMut(Rc<dyn LoopbackSource>)) {
        self.coordinator.for_each_member(|member| {
            if self.matcher.matches(member) {
                if let Some(source) = member.loopback_source.upgrade() {
                    callback(source);
                }
            }
        });
    }
}

impl Observer for LoopbackGroupObserver {
    /// `OnMemberAdded()`. A listener that has been dropped is skipped.
    ///
    /// # Panics
    ///
    /// If the observer is not observing, as the C++ CHECK does.
    fn on_member_added(&self, member: &Member) {
        assert!(
            self.listener.borrow().is_some(),
            "LoopbackGroupObserver::OnMemberAdded without a listener"
        );
        let Some(listener) = self.listener() else {
            return;
        };
        if self.matcher.matches(member) {
            if let Some(source) = member.loopback_source.upgrade() {
                listener.on_source_added(source);
            }
        }
    }

    /// `OnMemberRemoved()`. A listener that has been dropped is skipped.
    ///
    /// # Panics
    ///
    /// If the observer is not observing, as the C++ CHECK does.
    fn on_member_removed(&self, member: &Member) {
        assert!(
            self.listener.borrow().is_some(),
            "LoopbackGroupObserver::OnMemberRemoved without a listener"
        );
        let Some(listener) = self.listener() else {
            return;
        };
        if self.matcher.matches(member) {
            if let Some(source) = member.loopback_source.upgrade() {
                listener.on_source_removed(source);
            }
        }
    }
}

impl Drop for LoopbackGroupObserver {
    /// `~LoopbackGroupObserver()`: stops observing.
    fn drop(&mut self) {
        self.stop_observing();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    use chromium_base::token::TestRandom;
    use media_base_s1::audio_parameters::AudioParameters;

    use crate::muteable::Muteable;
    use crate::snoopable::{Snoopable, Snooper};

    /// `MockLoopbackSource`. The tests do not read audio, so the audio
    /// functions are not called.
    struct FakeSource {
        _marker: u8,
    }

    impl Snoopable for FakeSource {
        fn get_audio_parameters(&self) -> &AudioParameters {
            unreachable!("the coordinator tests never read the audio parameters")
        }
        fn start_snooping(&self, _snooper: &dyn Snooper) {}
        fn stop_snooping(&self, _snooper: &dyn Snooper) {}
    }

    impl Muteable for FakeSource {
        fn start_muting(&self) {}
        fn stop_muting(&self) {}
    }

    /// Records the calls to an observer, in order. The C++ `StrictMock` fails
    /// on an unexpected call; here the tests check the recorded calls.
    #[derive(Default)]
    struct RecordingObserver {
        events: RefCell<Vec<MemberEvent>>,
    }

    #[derive(Debug, PartialEq, Eq)]
    enum MemberEvent {
        Added(UnguessableToken, usize),
        Removed(UnguessableToken, usize),
    }

    impl Observer for RecordingObserver {
        fn on_member_added(&self, member: &Member) {
            self.events
                .borrow_mut()
                .push(MemberEvent::Added(member.group_id, member_address(member)));
        }
        fn on_member_removed(&self, member: &Member) {
            self.events.borrow_mut().push(MemberEvent::Removed(
                member.group_id,
                member_address(member),
            ));
        }
    }

    /// Records the calls to a listener, in order.
    #[derive(Default)]
    struct RecordingListener {
        events: RefCell<Vec<SourceEvent>>,
    }

    #[derive(Debug, PartialEq, Eq)]
    enum SourceEvent {
        Added(usize),
        Removed(usize),
    }

    impl Listener for RecordingListener {
        fn on_source_added(&self, source: Rc<dyn LoopbackSource>) {
            self.events
                .borrow_mut()
                .push(SourceEvent::Added(source_address(&source)));
        }
        fn on_source_removed(&self, source: Rc<dyn LoopbackSource>) {
            self.events
                .borrow_mut()
                .push(SourceEvent::Removed(source_address(&source)));
        }
    }

    fn source_address(source: &Rc<dyn LoopbackSource>) -> usize {
        address_of(Rc::as_ptr(source))
    }

    fn member_address(member: &Member) -> usize {
        address_of(member.loopback_source.as_ptr())
    }

    fn new_source() -> Rc<dyn LoopbackSource> {
        Rc::new(FakeSource { _marker: 0 })
    }

    fn new_token(random: &TestRandom) -> UnguessableToken {
        UnguessableToken::create(random)
    }

    fn ids_of(sources: &[Rc<dyn LoopbackSource>]) -> Vec<usize> {
        sources.iter().map(source_address).collect()
    }

    fn collect_sources(observer: &LoopbackGroupObserver) -> Vec<Rc<dyn LoopbackSource>> {
        let mut found = Vec::new();
        observer.for_each_source(|source| found.push(source));
        found
    }

    #[test]
    fn add_member_notifies_observer() {
        let random = TestRandom::default();
        let coordinator = LoopbackCoordinator::new();
        let observer = Rc::new(RecordingObserver::default());
        let dyn_observer: Rc<dyn Observer> = observer.clone();
        coordinator.add_observer(&dyn_observer);
        let source = new_source();
        let group_id = new_token(&random);

        coordinator.add_member(&group_id, &source);

        assert_eq!(
            *observer.events.borrow(),
            [MemberEvent::Added(group_id, source_address(&source))]
        );
        // Cleanup.
        coordinator.remove_observer(observer.as_ref());
        coordinator.remove_member(&source);
    }

    #[test]
    fn remove_member_notifies_observer() {
        let random = TestRandom::default();
        let coordinator = LoopbackCoordinator::new();
        let observer = Rc::new(RecordingObserver::default());
        let dyn_observer: Rc<dyn Observer> = observer.clone();
        let source = new_source();
        let group_id = new_token(&random);
        coordinator.add_member(&group_id, &source);
        coordinator.add_observer(&dyn_observer);

        coordinator.remove_member(&source);

        // The removal notification is sent for the correct member.
        assert_eq!(
            *observer.events.borrow(),
            [MemberEvent::Removed(group_id, source_address(&source))]
        );
        // Cleanup.
        coordinator.remove_observer(observer.as_ref());
    }

    #[test]
    fn removed_observer_receives_no_notifications() {
        let random = TestRandom::default();
        let coordinator = LoopbackCoordinator::new();
        let observer = Rc::new(RecordingObserver::default());
        let dyn_observer: Rc<dyn Observer> = observer.clone();
        coordinator.add_observer(&dyn_observer);
        coordinator.remove_observer(observer.as_ref());

        let source = new_source();
        let group_id = new_token(&random);
        coordinator.add_member(&group_id, &source);
        coordinator.remove_member(&source);

        assert!(observer.events.borrow().is_empty());
    }

    #[test]
    fn for_each_source_iterates_over_all_members() {
        let random = TestRandom::default();
        let coordinator = LoopbackCoordinator::new();
        let source1 = new_source();
        let source2 = new_source();
        let source3 = new_source();
        coordinator.add_member(&new_token(&random), &source1);
        coordinator.add_member(&new_token(&random), &source2);
        coordinator.add_member(&new_token(&random), &source3);

        let mut found_sources: Vec<usize> = Vec::new();
        coordinator.for_each_member(|member| found_sources.push(member_address(member)));

        // Every member that was added was visited, once.
        assert_eq!(found_sources.len(), 3);
        assert!(found_sources.contains(&source_address(&source1)));
        assert!(found_sources.contains(&source_address(&source2)));
        assert!(found_sources.contains(&source_address(&source3)));
        // Cleanup.
        coordinator.remove_member(&source1);
        coordinator.remove_member(&source2);
        coordinator.remove_member(&source3);
    }

    #[test]
    fn for_each_source_on_empty_coordinator_is_no_op() {
        let coordinator = LoopbackCoordinator::new();
        let was_run = Cell::new(false);

        coordinator.for_each_member(|_member| was_run.set(true));

        assert!(!was_run.get());
    }

    #[test]
    fn matching_observer_on_source_added() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let source = new_source();

        observer.start_observing(&dyn_listener);
        coordinator.add_member(&group_id, &source);

        assert_eq!(
            *listener.events.borrow(),
            [SourceEvent::Added(source_address(&source))]
        );
        // Cleanup.
        observer.stop_observing();
        coordinator.remove_member(&source);
    }

    #[test]
    fn matching_observer_on_source_removed() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let source = new_source();
        coordinator.add_member(&group_id, &source);

        observer.start_observing(&dyn_listener);
        coordinator.remove_member(&source);

        assert_eq!(
            *listener.events.borrow(),
            [SourceEvent::Removed(source_address(&source))]
        );
        // Cleanup.
        observer.stop_observing();
    }

    #[test]
    fn matching_observer_non_matching_group_id() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id1 = new_token(&random);
        let group_id2 = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id1);
        let source = new_source();

        observer.start_observing(&dyn_listener);
        coordinator.add_member(&group_id2, &source);
        coordinator.remove_member(&source);

        // The listener is not notified of a group that does not match.
        assert!(listener.events.borrow().is_empty());
        // Cleanup.
        observer.stop_observing();
    }

    #[test]
    fn matching_observer_for_each_source() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let group_id1 = new_token(&random);
        let group_id2 = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id1);
        let source1_1 = new_source();
        let source1_2 = new_source();
        let source2_1 = new_source();
        coordinator.add_member(&group_id1, &source1_1);
        coordinator.add_member(&group_id2, &source2_1);
        coordinator.add_member(&group_id1, &source1_2);

        let found = collect_sources(&observer);

        // The same elements, in any order.
        let mut found_ids = ids_of(&found);
        found_ids.sort_unstable();
        let mut expected = vec![source_address(&source1_1), source_address(&source1_2)];
        expected.sort_unstable();
        assert_eq!(found_ids, expected);
        // Cleanup.
        coordinator.remove_member(&source1_1);
        coordinator.remove_member(&source2_1);
        coordinator.remove_member(&source1_2);
    }

    #[test]
    fn matching_observer_stop_observing() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let source = new_source();

        observer.start_observing(&dyn_listener);
        observer.stop_observing();
        coordinator.add_member(&group_id, &source);
        coordinator.remove_member(&source);

        assert!(listener.events.borrow().is_empty());
    }

    #[test]
    fn matching_observer_destruction() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let source = new_source();
        observer.start_observing(&dyn_listener);

        // Destroys the observer. It stops observing, so nothing is called.
        drop(observer);
        coordinator.add_member(&group_id, &source);
        coordinator.remove_member(&source);

        assert!(listener.events.borrow().is_empty());
    }

    #[test]
    fn matching_observer_observes_pre_existing_members() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id = new_token(&random);
        let source1 = new_source();
        let source2 = new_source();
        // Add a member before the observer starts.
        coordinator.add_member(&group_id, &source1);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);

        // The observer is not notified of members that were already there.
        observer.start_observing(&dyn_listener);
        assert!(listener.events.borrow().is_empty());

        // But it can iterate over them.
        let found = collect_sources(&observer);
        assert_eq!(ids_of(&found), [source_address(&source1)]);

        // And it is notified of new members.
        coordinator.add_member(&group_id, &source2);
        assert_eq!(
            *listener.events.borrow(),
            [SourceEvent::Added(source_address(&source2))]
        );
        observer.stop_observing();
        coordinator.remove_member(&source2);
        coordinator.remove_member(&source1);
    }

    #[test]
    fn multiple_observers_on_same_group() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener1 = Rc::new(RecordingListener::default());
        let dyn_listener1: Rc<dyn Listener> = listener1.clone();
        let listener2 = Rc::new(RecordingListener::default());
        let dyn_listener2: Rc<dyn Listener> = listener2.clone();
        let group_id = new_token(&random);
        let observer1 =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let observer2 =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let source = new_source();
        observer1.start_observing(&dyn_listener1);
        observer2.start_observing(&dyn_listener2);

        coordinator.add_member(&group_id, &source);

        let added = [SourceEvent::Added(source_address(&source))];
        assert_eq!(*listener1.events.borrow(), added);
        assert_eq!(*listener2.events.borrow(), added);

        coordinator.remove_member(&source);

        let removed = [SourceEvent::Removed(source_address(&source))];
        assert_eq!(&listener1.events.borrow()[1..], &removed[..]);
        assert_eq!(&listener2.events.borrow()[1..], &removed[..]);
    }

    #[test]
    fn start_and_stop_observing_is_robust() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id = new_token(&random);
        let observer =
            LoopbackGroupObserver::create_matching_group_observer(&coordinator, &group_id);
        let source1 = new_source();
        let source2 = new_source();

        // Starting more than once is fine.
        observer.start_observing(&dyn_listener);
        observer.start_observing(&dyn_listener);
        coordinator.add_member(&group_id, &source1);
        assert_eq!(
            *listener.events.borrow(),
            [SourceEvent::Added(source_address(&source1))]
        );

        // Stopping more than once is fine.
        observer.stop_observing();
        observer.stop_observing();

        // No notifications after stopping.
        coordinator.add_member(&group_id, &source2);
        coordinator.remove_member(&source1);
        coordinator.remove_member(&source2);
        assert_eq!(listener.events.borrow().len(), 1);
    }

    #[test]
    fn excluding_observer_on_source_added_excluded() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id_to_exclude = new_token(&random);
        let observer = LoopbackGroupObserver::create_excluding_group_observer(
            &coordinator,
            &group_id_to_exclude,
        );
        let source = new_source();

        observer.start_observing(&dyn_listener);
        coordinator.add_member(&group_id_to_exclude, &source);

        assert!(listener.events.borrow().is_empty());
        // Cleanup.
        coordinator.remove_member(&source);
        observer.stop_observing();
    }

    #[test]
    fn excluding_observer_on_source_added_not_excluded() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let listener = Rc::new(RecordingListener::default());
        let dyn_listener: Rc<dyn Listener> = listener.clone();
        let group_id_to_exclude = new_token(&random);
        let other_group_id = new_token(&random);
        let observer = LoopbackGroupObserver::create_excluding_group_observer(
            &coordinator,
            &group_id_to_exclude,
        );
        let source = new_source();

        observer.start_observing(&dyn_listener);
        coordinator.add_member(&other_group_id, &source);
        coordinator.remove_member(&source);

        assert_eq!(
            *listener.events.borrow(),
            [
                SourceEvent::Added(source_address(&source)),
                SourceEvent::Removed(source_address(&source)),
            ]
        );
        observer.stop_observing();
    }

    #[test]
    fn excluding_observer_for_each_source() {
        let random = TestRandom::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let group_id_to_exclude = new_token(&random);
        let other_group_id = new_token(&random);
        let observer = LoopbackGroupObserver::create_excluding_group_observer(
            &coordinator,
            &group_id_to_exclude,
        );
        let source1 = new_source();
        let source2 = new_source();
        let excluded_source = new_source();
        coordinator.add_member(&other_group_id, &source1);
        coordinator.add_member(&other_group_id, &source2);
        coordinator.add_member(&group_id_to_exclude, &excluded_source);

        let found = collect_sources(&observer);

        let mut found_ids = ids_of(&found);
        found_ids.sort_unstable();
        let mut expected = vec![source_address(&source1), source_address(&source2)];
        expected.sort_unstable();
        assert_eq!(found_ids, expected);
        // Cleanup.
        coordinator.remove_member(&source1);
        coordinator.remove_member(&source2);
        coordinator.remove_member(&excluded_source);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/local_muter.h` and `services/audio/local_muter.cc`.
//!
//! The coordinator, the group observer and the loopback source are the ones of
//! `services-device-s1`. The C++ `media::mojom::LocalMuter` associated receivers
//! are a [`ReceiverSet`] of the mojo stand-in in `chromium-mojom`. That set has
//! no associated endpoints, so every receiver is a plain one.
//!
//! The muter is shared with `Rc`, and it is created with [`LocalMuter::new`].
//! The receivers are bound to a [`BindingTarget`], not to the muter itself, so
//! that the muter does not own a cycle through its own pipes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::media::mojo::mojom::audio_stream_factory::LocalMuter as LocalMuterInterface;
use services_device_s1::loopback_coordinator::{
    Listener, LoopbackCoordinator, LoopbackGroupObserver,
};
use services_device_s1::loopback_source::LoopbackSource;

/// The target of a `media::mojom::LocalMuter` receiver. The interface has no
/// methods, so the target has nothing to forward. It holds no reference to the
/// muter, so the muter does not own a cycle through its own pipes.
struct BindingTarget;

impl LocalMuterInterface for BindingTarget {}

/// Mutes a group of streams, from construction time until destruction time. In
/// between, `LocalMuter` ensures new group members are also muted. Holds all
/// `media::mojom::LocalMuter` bindings.
pub struct LocalMuter {
    /// Observes the group. Dropped after the destructor body, as in C++.
    loopback_group_observer: Rc<LoopbackGroupObserver>,
    group_id: UnguessableToken,
    receivers: ReceiverSet<dyn LocalMuterInterface>,
    /// `all_bindings_lost_callback_`. Shared, so that it can run while the
    /// muter is being destroyed by the callback itself.
    all_bindings_lost_callback: RefCell<Option<Rc<dyn Fn()>>>,
    /// The muter's own weak pointer, for [`LocalMuter::get_weak_ptr`] and the
    /// receivers.
    weak_self: Weak<LocalMuter>,
}

impl LocalMuter {
    /// `LocalMuter(LoopbackCoordinator*, const UnguessableToken&)`. Starts
    /// observing the group, and mutes the sources that are already members.
    pub fn new(coordinator: &Rc<LoopbackCoordinator>, group_id: &UnguessableToken) -> Rc<Self> {
        let loopback_group_observer =
            LoopbackGroupObserver::create_matching_group_observer(coordinator, group_id);
        let muter = Rc::new_cyclic(|weak| Self {
            loopback_group_observer,
            group_id: *group_id,
            receivers: ReceiverSet::default(),
            all_bindings_lost_callback: RefCell::new(None),
            weak_self: weak.clone(),
        });

        let listener: Rc<dyn Listener> = Rc::clone(&muter) as Rc<dyn Listener>;
        muter.loopback_group_observer.start_observing(&listener);
        muter
            .loopback_group_observer
            .for_each_source(|source| muter.on_source_added_to_group(&source));

        let weak = Rc::downgrade(&muter);
        muter.receivers.set_disconnect_handler(move |_id| {
            if let Some(muter) = weak.upgrade() {
                muter.on_binding_lost();
            }
        });
        muter
    }

    /// `group_id()`.
    pub fn group_id(&self) -> &UnguessableToken {
        &self.group_id
    }

    /// `SetAllBindingsLostCallback()`. Must be called before the first call to
    /// [`LocalMuter::add_receiver`].
    pub fn set_all_bindings_lost_callback(&self, callback: impl Fn() + 'static) {
        *self.all_bindings_lost_callback.borrow_mut() = Some(Rc::new(callback));
    }

    /// `AddReceiver()`: binds `receiver` to this muter.
    pub fn add_receiver(&self, receiver: PendingReceiver<dyn LocalMuterInterface>) {
        let target: Rc<dyn LocalMuterInterface> = Rc::new(BindingTarget);
        self.receivers.add(target, receiver);
    }

    /// `HasReceivers()`.
    pub fn has_receivers(&self) -> bool {
        !self.receivers.is_empty()
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<LocalMuter> {
        self.weak_self.clone()
    }

    /// `OnBindingLost()`: runs the callback when the last binding is lost.
    ///
    /// # Panics
    ///
    /// If the last binding is lost and no callback was set, as the C++ code
    /// runs a null callback, which is a CHECK failure.
    fn on_binding_lost(&self) {
        if self.has_receivers() {
            return;
        }
        // The borrow ends before the callback runs, since the callback may drop
        // the muter.
        let callback = self.all_bindings_lost_callback.borrow().clone();
        let Some(callback) = callback else {
            panic!("LocalMuter: all bindings lost, but no callback was set");
        };
        callback();
    }

    /// `LoopbackGroupObserver::Listener::OnSourceAdded()`: mutes each new
    /// source that joins the group.
    fn on_source_added_to_group(&self, source: &Rc<dyn LoopbackSource>) {
        source.start_muting();
    }
}

impl Listener for LocalMuter {
    /// `OnSourceAdded()`: start muting each new source added to the group.
    fn on_source_added(&self, source: Rc<dyn LoopbackSource>) {
        self.on_source_added_to_group(&source);
    }

    /// `OnSourceRemoved()`. The C++ code does nothing when a source leaves the
    /// group, so this does too.
    fn on_source_removed(&self, _source: Rc<dyn LoopbackSource>) {}
}

impl Drop for LocalMuter {
    /// `~LocalMuter()`: un-mutes all members of the group, then stops
    /// observing.
    fn drop(&mut self) {
        self.loopback_group_observer
            .for_each_source(|source| source.stop_muting());
        self.loopback_group_observer.stop_observing();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_base::token::SystemRandom;
    use chromium_mojom::bindings::{pipe, Remote};
    use media_base_s1::audio_parameters::AudioParameters;
    use services_device_s1::muteable::Muteable;
    use services_device_s1::snoopable::{Snoopable, Snooper};
    use std::cell::{Cell, RefCell};

    /// A loopback source that records its calls. Any call that the tests do not
    /// expect fails, as a `StrictMock` does.
    #[derive(Default)]
    struct MockLoopbackSource {
        calls: RefCell<Vec<&'static str>>,
    }

    impl MockLoopbackSource {
        fn take_calls(&self) -> Vec<&'static str> {
            std::mem::take(&mut *self.calls.borrow_mut())
        }
    }

    impl Muteable for MockLoopbackSource {
        fn start_muting(&self) {
            self.calls.borrow_mut().push("StartMuting");
        }
        fn stop_muting(&self) {
            self.calls.borrow_mut().push("StopMuting");
        }
    }

    impl Snoopable for MockLoopbackSource {
        fn get_audio_parameters(&self) -> &AudioParameters {
            panic!("MockLoopbackSource: unexpected GetAudioParameters");
        }
        fn start_snooping(&self, _snooper: &dyn Snooper) {
            panic!("MockLoopbackSource: unexpected StartSnooping");
        }
        fn stop_snooping(&self, _snooper: &dyn Snooper) {
            panic!("MockLoopbackSource: unexpected StopSnooping");
        }
    }

    fn new_source() -> (Rc<MockLoopbackSource>, Rc<dyn LoopbackSource>) {
        let mock = Rc::new(MockLoopbackSource::default());
        let source: Rc<dyn LoopbackSource> = Rc::clone(&mock) as Rc<dyn LoopbackSource>;
        (mock, source)
    }

    #[test]
    fn mutes_existing_members() {
        let coordinator = Rc::new(LoopbackCoordinator::new());

        // Create a group with two members.
        let group_id = UnguessableToken::create(&SystemRandom);
        let (member1, member1_source) = new_source();
        let (member2, member2_source) = new_source();

        // Create another group with one member, which should never have its mute
        // state changed.
        let other_group_id = UnguessableToken::create(&SystemRandom);
        assert_ne!(group_id, other_group_id);
        let (non_member, _) = new_source();

        // When the members join the group, no mute change should occur.
        coordinator.add_member(&group_id, &member1_source);
        coordinator.add_member(&group_id, &member2_source);
        assert!(member1.take_calls().is_empty());
        assert!(member2.take_calls().is_empty());

        // When the muter is created, both members should be muted.
        let muter = LocalMuter::new(&coordinator, &group_id);
        assert_eq!(member1.take_calls(), ["StartMuting"]);
        assert_eq!(member2.take_calls(), ["StartMuting"]);

        // When the muter is destroyed, both members should be un-muted.
        drop(muter);
        assert_eq!(member1.take_calls(), ["StopMuting"]);
        assert_eq!(member2.take_calls(), ["StopMuting"]);

        coordinator.remove_member(&member1_source);
        coordinator.remove_member(&member2_source);
        assert!(non_member.take_calls().is_empty());
    }

    #[test]
    fn mutes_joining_members() {
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let group_id = UnguessableToken::create(&SystemRandom);

        let muter = LocalMuter::new(&coordinator, &group_id);

        let (member, member_source) = new_source();

        // Since muting is in-effect, the group member is immediately muted when
        // joining the group.
        coordinator.add_member(&group_id, &member_source);
        assert_eq!(member.take_calls(), ["StartMuting"]);

        // Leaving the group should have no effect on the mute state of the member.
        coordinator.remove_member(&member_source);
        assert!(member.take_calls().is_empty());

        drop(muter);
    }

    #[test]
    fn unmutes_when_last_binding_is_lost() {
        let queue = TaskQueue::default();
        let coordinator = Rc::new(LoopbackCoordinator::new());
        let group_id = UnguessableToken::create(&SystemRandom);

        // Later in this test, once both bindings have been closed, the following
        // callback should be run. The callback deletes the LocalMuter in the same
        // stack as the mojo connection error handler, just as would take place in
        // the live build.
        let muter = LocalMuter::new(&coordinator, &group_id);
        let weak_muter = Rc::downgrade(&muter);
        let muter_slot: Rc<RefCell<Option<Rc<LocalMuter>>>> = Rc::new(RefCell::new(Some(muter)));
        let callback_runs = Rc::new(Cell::new(0));
        {
            let slot = Rc::clone(&muter_slot);
            let runs = Rc::clone(&callback_runs);
            if let Some(muter) = muter_slot.borrow().as_ref() {
                muter.set_all_bindings_lost_callback(move || {
                    runs.set(runs.get() + 1);
                    slot.borrow_mut().take();
                });
            }
        }

        // Create two bindings to the muter.
        let (remote1, receiver1) = pipe::<dyn LocalMuterInterface>(&queue);
        let remote1: Remote<dyn LocalMuterInterface> = remote1.bind();
        add_receiver(&muter_slot, receiver1);
        let (remote2, receiver2) = pipe::<dyn LocalMuterInterface>(&queue);
        let remote2: Remote<dyn LocalMuterInterface> = remote2.bind();
        add_receiver(&muter_slot, receiver2);

        // A member joins the group and should be muted.
        let (member, member_source) = new_source();
        coordinator.add_member(&group_id, &member_source);
        assert_eq!(member.take_calls(), ["StartMuting"]);

        // Nothing happens to the member when one of the bindings is closed.
        drop(remote1);
        queue.run_until_idle(); // Propagate mojo tasks.
        assert!(member.take_calls().is_empty());

        // The member is unmuted once the second binding is closed.
        drop(remote2);
        queue.run_until_idle(); // Propagate mojo tasks.
        assert_eq!(member.take_calls(), ["StopMuting"]);
        assert_eq!(callback_runs.get(), 1);

        // At this point, the LocalMuter should have been destroyed.
        assert!(weak_muter.upgrade().is_none());

        coordinator.remove_member(&member_source);
    }

    fn add_receiver(
        slot: &Rc<RefCell<Option<Rc<LocalMuter>>>>,
        receiver: PendingReceiver<dyn LocalMuterInterface>,
    ) {
        if let Some(muter) = slot.borrow().as_ref() {
            muter.add_receiver(receiver);
        }
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/icon_coalescer.{h,cc}`.
//!
//! [`IconCoalescer`] wraps an icon loader. Requests for the same icon that are
//! in flight share one request to the wrapped loader, and every waiting
//! callback gets the icon when it arrives.
//!
//! The C++ class is used through a weak pointer that its callbacks bind. Here
//! the coalescer is held in an [`Rc`], and the callbacks that the wrapped loader
//! runs hold a [`Weak`] to it. A callback whose coalescer is gone does nothing.
//!
//! Differences from the C++:
//! - The sequence checker of the C++ class is not kept. The type is not `Send`
//!   and cannot leave its thread.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use components_services_s3::icon_loader::{IconLoader, IconLoaderKey, Releaser};
use components_services_s3::icon_types::{
    IconKey, IconType, IconValue, IconValuePtr, LoadIconCallback,
};

/// `IconCoalescer::RefCountedReleaser`: the releaser of the wrapped loader,
/// shared by every callback that waits for the same icon. The wrapped releaser
/// is released when the last sharer is gone.
struct RefCountedReleaser {
    /// Dropped with the last sharer, which releases the wrapped releaser.
    _releaser: Option<Box<Releaser>>,
}

/// One pending `LoadIconFromIconKey` call that was not resolved immediately.
type CallbackAndReleaser = (LoadIconCallback, Rc<RefCountedReleaser>);

#[derive(Default)]
struct State {
    /// Every incoming `LoadIconFromIconKey` call gets its own sequence number.
    next_sequence_number: u64,
    /// Sequence numbers of outstanding requests to the wrapped loader that have
    /// not returned yet.
    possibly_immediate_requests: BTreeSet<u64>,
    /// Icons that arrived while the request was still in the call to the
    /// wrapped loader.
    immediate_responses: BTreeMap<u64, IconValuePtr>,
    /// Pending calls that were not resolved immediately, in insertion order.
    /// Calls with equal keys form one group.
    non_immediate_requests: Vec<(IconLoaderKey, CallbackAndReleaser)>,
}

/// `IconCoalescer`.
pub struct IconCoalescer {
    /// The wrapped loader. `None` answers every call with an empty icon.
    wrapped_loader: Option<Rc<dyn IconLoader>>,
    state: RefCell<State>,
    weak_self: Weak<IconCoalescer>,
}

impl IconCoalescer {
    /// The constructor.
    pub fn new(wrapped_loader: Option<Rc<dyn IconLoader>>) -> Rc<Self> {
        Rc::new_cyclic(|weak| IconCoalescer {
            wrapped_loader,
            state: RefCell::new(State::default()),
            weak_self: weak.clone(),
        })
    }

    /// `OnLoadIcon`: the wrapped loader returned an icon for `key`.
    fn on_load_icon(&self, key: IconLoaderKey, sequence_number: u64, icon_value: IconValuePtr) {
        let mut state = self.state.borrow_mut();
        if state.possibly_immediate_requests.contains(&sequence_number) {
            state
                .immediate_responses
                .insert(sequence_number, icon_value);
            return;
        }

        let matching: Vec<usize> = state
            .non_immediate_requests
            .iter()
            .enumerate()
            .filter(|(_, (entry_key, _))| *entry_key == key)
            .map(|(index, _)| index)
            .collect();
        if matching.is_empty() {
            // NOTREACHED(): every response matches a pending call.
            panic!("IconCoalescer::on_load_icon: no pending request for the key");
        }

        // Optimize the common case of one callback.
        if matching.len() == 1 {
            let (_, callback_and_releaser) = state.non_immediate_requests.remove(matching[0]);
            drop(state);
            let (callback, releaser) = callback_and_releaser;
            callback(icon_value);
            // The releaser goes after the callback, as the C++ local does.
            drop(releaser);
            return;
        }

        // Run every callback of the group. The callbacks are gathered and the
        // group is removed first, because a callback may call back into this
        // coalescer. The releasers of the group are dropped before the callbacks
        // run, as the C++ erase does.
        let mut callbacks: Vec<LoadIconCallback> = Vec::with_capacity(matching.len());
        let mut releasers: Vec<Rc<RefCountedReleaser>> = Vec::with_capacity(matching.len());
        let mut kept = Vec::with_capacity(state.non_immediate_requests.len());
        for entry in std::mem::take(&mut state.non_immediate_requests) {
            if entry.0 == key {
                let (callback, releaser) = entry.1;
                callbacks.push(callback);
                releasers.push(releaser);
            } else {
                kept.push(entry);
            }
        }
        state.non_immediate_requests = kept;
        drop(state);
        drop(releasers);

        let mut remaining = callbacks.len();
        let mut icon_value = Some(icon_value);
        for callback in callbacks {
            remaining -= 1;
            let iv: IconValuePtr = if remaining == 0 {
                icon_value.take().unwrap_or_default()
            } else {
                let original = icon_value.as_ref().map(Box::as_ref);
                Box::new(IconValue {
                    icon_type: original.map(|v| v.icon_type).unwrap_or_default(),
                    uncompressed: original.map(|v| v.uncompressed.clone()).unwrap_or_default(),
                    is_placeholder_icon: original.is_some_and(|v| v.is_placeholder_icon),
                    ..Default::default()
                })
            };
            callback(iv);
        }
    }
}

impl IconLoader for IconCoalescer {
    fn get_icon_key(&self, id: &str) -> Option<IconKey> {
        match &self.wrapped_loader {
            Some(loader) => loader.get_icon_key(id),
            None => None,
        }
    }

    fn load_icon_from_icon_key(
        &self,
        id: &str,
        icon_key: &IconKey,
        icon_type: IconType,
        size_hint_in_dip: i32,
        allow_placeholder_icon: bool,
        callback: LoadIconCallback,
    ) -> Option<Box<Releaser>> {
        let Some(wrapped_loader) = &self.wrapped_loader else {
            callback(Box::default());
            return None;
        };
        if icon_type != IconType::Uncompressed && icon_type != IconType::Standard {
            return wrapped_loader.load_icon_from_icon_key(
                id,
                icon_key,
                icon_type,
                size_hint_in_dip,
                allow_placeholder_icon,
                callback,
            );
        }

        let key = IconLoaderKey::new(
            id,
            icon_key,
            icon_type,
            size_hint_in_dip,
            allow_placeholder_icon,
        );

        // Coalesce this request with an in-flight one, if there is one.
        let in_flight = self
            .state
            .borrow()
            .non_immediate_requests
            .iter()
            .find(|(entry_key, _)| *entry_key == key)
            .map(|(_, (_, releaser))| Rc::clone(releaser));

        let shared_releaser = match in_flight {
            Some(shared) => shared,
            None => {
                // No request in flight. Forward it to the wrapped loader. The
                // loader may call back now or later, so both cases are handled
                // through the sequence number.
                let sequence_number = {
                    let mut state = self.state.borrow_mut();
                    let sequence_number = state.next_sequence_number;
                    state.next_sequence_number += 1;
                    state.possibly_immediate_requests.insert(sequence_number);
                    sequence_number
                };
                let weak = self.weak_self.clone();
                let callback_key = key.clone();
                let unique_releaser = wrapped_loader.load_icon_from_icon_key(
                    id,
                    icon_key,
                    icon_type,
                    size_hint_in_dip,
                    allow_placeholder_icon,
                    Box::new(move |icon_value| {
                        if let Some(coalescer) = weak.upgrade() {
                            coalescer.on_load_icon(callback_key, sequence_number, icon_value);
                        }
                    }),
                );

                let immediate = {
                    let mut state = self.state.borrow_mut();
                    state.possibly_immediate_requests.remove(&sequence_number);
                    state.immediate_responses.remove(&sequence_number)
                };
                if let Some(icon_value) = immediate {
                    callback(icon_value);
                    return unique_releaser;
                }
                Rc::new(RefCountedReleaser {
                    _releaser: unique_releaser,
                })
            }
        };

        self.state
            .borrow_mut()
            .non_immediate_requests
            .push((key, (callback, Rc::clone(&shared_releaser))));
        // The releaser only drops this claim. When the last claim is dropped,
        // the wrapped releaser is released with the shared releaser.
        Some(Box::new(Releaser::new(
            None,
            Box::new(move || drop(shared_releaser)),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct FakeState {
        num_load_calls: i32,
        num_load_calls_complete: i32,
        pending_callbacks: Vec<(String, LoadIconCallback)>,
        num_pending_releases: i32,
        call_back_immediately: bool,
    }

    /// `FakeIconLoader`: calls back at once, or keeps the callback until the
    /// test calls it. The icons are empty: the tests check the calls only.
    #[derive(Clone, Default)]
    struct FakeIconLoader(Rc<RefCell<FakeState>>);

    fn new_icon_value() -> IconValuePtr {
        Box::new(IconValue {
            icon_type: IconType::Uncompressed,
            is_placeholder_icon: false,
            ..Default::default()
        })
    }

    impl FakeIconLoader {
        fn num_load_icon_from_icon_key_calls(&self) -> i32 {
            self.0.borrow().num_load_calls
        }

        fn num_load_icon_from_icon_key_calls_complete(&self) -> i32 {
            let state = self.0.borrow();
            state.num_load_calls - state.pending_callbacks.len() as i32
        }

        fn num_load_icon_from_icon_key_calls_pending(&self) -> i32 {
            self.0.borrow().pending_callbacks.len() as i32
        }

        fn num_pending_releases(&self) -> i32 {
            self.0.borrow().num_pending_releases
        }

        fn set_call_back_immediately(&self, b: bool) {
            self.0.borrow_mut().call_back_immediately = b;
        }

        fn call_back(&self, app_id: &str) {
            let callback = {
                let mut state = self.0.borrow_mut();
                match state
                    .pending_callbacks
                    .iter()
                    .position(|(id, _)| id == app_id)
                {
                    Some(index) => state.pending_callbacks.remove(index).1,
                    None => panic!("No pending callback for app_id={app_id}"),
                }
            };
            callback(new_icon_value());
        }
    }

    impl IconLoader for FakeIconLoader {
        fn load_icon_from_icon_key(
            &self,
            id: &str,
            _icon_key: &IconKey,
            _icon_type: IconType,
            _size_hint_in_dip: i32,
            _allow_placeholder_icon: bool,
            callback: LoadIconCallback,
        ) -> Option<Box<Releaser>> {
            let immediate_callback = {
                let mut state = self.0.borrow_mut();
                state.num_load_calls += 1;
                if state.call_back_immediately {
                    state.num_load_calls_complete += 1;
                    Err(callback)
                } else {
                    state.pending_callbacks.push((id.to_owned(), callback));
                    Ok(())
                }
            };
            if let Err(callback) = immediate_callback {
                callback(new_icon_value());
            }
            self.0.borrow_mut().num_pending_releases += 1;
            let weak = Rc::downgrade(&self.0);
            Some(Box::new(Releaser::new(
                None,
                Box::new(move || {
                    if let Some(state) = weak.upgrade() {
                        state.borrow_mut().num_pending_releases -= 1;
                    }
                }),
            )))
        }
    }

    /// `LoadIcon` of the test fixture: the `LoadIcon` of `IconLoader` with an
    /// uncompressed icon of size 1 and no placeholder.
    fn load_icon(
        loader: &IconCoalescer,
        app_id: &str,
        counter: &Rc<Cell<i32>>,
        delta: i32,
    ) -> Option<Box<Releaser>> {
        let counter = Rc::clone(counter);
        loader.load_icon(
            app_id,
            IconType::Uncompressed,
            1,
            false,
            Box::new(move |_icon: IconValuePtr| counter.set(counter.get() + delta)),
        )
    }

    fn coalescer_for(fake: &FakeIconLoader) -> Rc<IconCoalescer> {
        IconCoalescer::new(Some(Rc::new(fake.clone())))
    }

    #[test]
    fn call_back_immediately() {
        let fake = FakeIconLoader::default();
        fake.set_call_back_immediately(true);
        let coalescer = coalescer_for(&fake);
        let counter = Rc::new(Cell::new(0));
        let releaser = load_icon(&coalescer, "the_app_id", &counter, 1000);
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(1000, counter.get());
        assert_eq!(1, fake.num_pending_releases());
        drop(releaser);
        assert_eq!(0, fake.num_pending_releases());
    }

    #[test]
    fn call_back_delayed_and_after_release() {
        let fake = FakeIconLoader::default();
        let coalescer = coalescer_for(&fake);
        let counter = Rc::new(Cell::new(0));
        let releaser = load_icon(&coalescer, "the_app_id", &counter, 1000);
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(0, counter.get());
        assert_eq!(1, fake.num_pending_releases());
        fake.call_back("the_app_id");
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(1000, counter.get());
        assert_eq!(1, fake.num_pending_releases());
        drop(releaser);
        assert_eq!(0, fake.num_pending_releases());
    }

    #[test]
    fn call_back_delayed_and_before_release() {
        let fake = FakeIconLoader::default();
        let coalescer = coalescer_for(&fake);
        let counter = Rc::new(Cell::new(0));
        let releaser = load_icon(&coalescer, "the_app_id", &counter, 1000);
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(0, counter.get());
        assert_eq!(1, fake.num_pending_releases());
        // The outer releaser from the coalescer is dropped, but the inner one
        // from the fake is kept while the callback is pending.
        drop(releaser);
        assert_eq!(1, fake.num_pending_releases());
        fake.call_back("the_app_id");
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(1000, counter.get());
        assert_eq!(0, fake.num_pending_releases());
    }

    #[test]
    fn multiple_app_ids() {
        let fake = FakeIconLoader::default();
        let coalescer = coalescer_for(&fake);
        let ant_counter = Rc::new(Cell::new(0));
        let bat_counter = Rc::new(Cell::new(0));
        let cat_counter = Rc::new(Cell::new(0));
        let dog_counter = Rc::new(Cell::new(0));
        let emu_counter = Rc::new(Cell::new(0));

        let a1 = load_icon(&coalescer, "ant", &ant_counter, 10);
        let b1 = load_icon(&coalescer, "bat", &bat_counter, 100);
        let c1 = load_icon(&coalescer, "cat", &cat_counter, 1000);
        assert_eq!(3, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(3, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(0, ant_counter.get());
        assert_eq!(0, bat_counter.get());
        assert_eq!(0, cat_counter.get());
        assert_eq!(0, dog_counter.get());
        assert_eq!(0, emu_counter.get());

        let c2 = load_icon(&coalescer, "cat", &cat_counter, 2000);
        let d1 = load_icon(&coalescer, "dog", &dog_counter, 10000);
        let c4 = load_icon(&coalescer, "cat", &cat_counter, 4000);
        let b2 = load_icon(&coalescer, "bat", &bat_counter, 200);
        assert_eq!(4, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(4, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(0, ant_counter.get());
        assert_eq!(0, bat_counter.get());
        assert_eq!(0, cat_counter.get());
        assert_eq!(0, dog_counter.get());
        assert_eq!(0, emu_counter.get());

        fake.call_back("ant");
        fake.call_back("cat");
        assert_eq!(4, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(2, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(2, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(10, ant_counter.get());
        assert_eq!(0, bat_counter.get());
        assert_eq!(7000, cat_counter.get());
        assert_eq!(0, dog_counter.get());
        assert_eq!(0, emu_counter.get());

        let a4 = load_icon(&coalescer, "ant", &ant_counter, 40);
        let b4 = load_icon(&coalescer, "bat", &bat_counter, 400);
        let a2 = load_icon(&coalescer, "ant", &ant_counter, 20);
        assert_eq!(5, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(2, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(3, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(10, ant_counter.get());
        assert_eq!(0, bat_counter.get());
        assert_eq!(7000, cat_counter.get());
        assert_eq!(0, dog_counter.get());
        assert_eq!(0, emu_counter.get());

        // {a1}, {a2, a4}, {b*}, {c*} and {d*} are five groups. The two "ant"
        // groups are separated by the callback of "ant" above.
        assert_eq!(5, fake.num_pending_releases());
        fake.call_back("ant");
        assert_eq!(5, fake.num_pending_releases());
        drop(b1);
        drop(b2);
        drop(b4);
        assert_eq!(5, fake.num_pending_releases());
        fake.call_back("bat");
        assert_eq!(4, fake.num_pending_releases());
        assert_eq!(5, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(4, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(70, ant_counter.get());
        assert_eq!(700, bat_counter.get());
        assert_eq!(7000, cat_counter.get());
        assert_eq!(0, dog_counter.get());
        assert_eq!(0, emu_counter.get());

        // The next "dog" calls wait for the pending "dog" call, and the "emu"
        // calls reach the fake at once.
        fake.set_call_back_immediately(true);
        assert_eq!(4, fake.num_pending_releases());
        let d2 = load_icon(&coalescer, "dog", &dog_counter, 20000);
        let d4 = load_icon(&coalescer, "dog", &dog_counter, 40000);
        assert_eq!(4, fake.num_pending_releases());
        let e1 = load_icon(&coalescer, "emu", &emu_counter, 100000);
        let e2 = load_icon(&coalescer, "emu", &emu_counter, 200000);
        let e4 = load_icon(&coalescer, "emu", &emu_counter, 400000);
        assert_eq!(7, fake.num_pending_releases());
        assert_eq!(8, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(7, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(1, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(70, ant_counter.get());
        assert_eq!(700, bat_counter.get());
        assert_eq!(7000, cat_counter.get());
        assert_eq!(0, dog_counter.get());
        assert_eq!(700000, emu_counter.get());

        fake.call_back("dog");
        assert_eq!(8, fake.num_load_icon_from_icon_key_calls());
        assert_eq!(8, fake.num_load_icon_from_icon_key_calls_complete());
        assert_eq!(0, fake.num_load_icon_from_icon_key_calls_pending());
        assert_eq!(70, ant_counter.get());
        assert_eq!(700, bat_counter.get());
        assert_eq!(7000, cat_counter.get());
        assert_eq!(70000, dog_counter.get());
        assert_eq!(700000, emu_counter.get());

        // {a1} and {a2, a4} are different groups.
        assert_eq!(7, fake.num_pending_releases());
        drop(a1);
        assert_eq!(6, fake.num_pending_releases());
        drop(a2);
        assert_eq!(6, fake.num_pending_releases());
        drop(a4);
        assert_eq!(5, fake.num_pending_releases());

        // {c*} and {d*} are one group each. {e1}, {e2} and {e4} are three groups.
        assert_eq!(5, fake.num_pending_releases());
        drop(c1);
        assert_eq!(5, fake.num_pending_releases());
        drop(c2);
        assert_eq!(5, fake.num_pending_releases());
        drop(c4);
        assert_eq!(4, fake.num_pending_releases());
        drop(d1);
        assert_eq!(4, fake.num_pending_releases());
        drop(d2);
        assert_eq!(4, fake.num_pending_releases());
        drop(d4);
        assert_eq!(3, fake.num_pending_releases());
        drop(e1);
        assert_eq!(2, fake.num_pending_releases());
        drop(e2);
        assert_eq!(1, fake.num_pending_releases());
        drop(e4);
        assert_eq!(0, fake.num_pending_releases());
    }
}

// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chromium_base::task::TaskQueue;

use super::{CallbackRegistration, CallbackRegistry, ClosureRegistry};

#[test]
fn register_with_no_param() {
    let queue = TaskQueue::default();
    let registry = ClosureRegistry::new();
    let calls = Arc::new(AtomicUsize::new(0));

    let count = Arc::clone(&calls);
    let registration = registry.register(queue.remote_poster(), move |()| {
        count.fetch_add(1, Ordering::SeqCst);
    });

    registry.notify(());
    queue.run_until_idle();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    drop(registration);
}

#[test]
fn register_with_one_param() {
    let queue = TaskQueue::default();
    let registry = CallbackRegistry::<i32>::new();
    let seen = Arc::new(Mutex::new(Vec::new()));

    let sink = Arc::clone(&seen);
    let _registration = registry.register(queue.remote_poster(), move |value| {
        sink.lock().unwrap().push(value);
    });

    registry.notify(1);
    queue.run_until_idle();
    assert_eq!(*seen.lock().unwrap(), vec![1]);
}

#[test]
fn register_with_two_params() {
    let queue = TaskQueue::default();
    let registry = CallbackRegistry::<(i32, i32)>::new();
    let seen = Arc::new(Mutex::new(Vec::new()));

    let sink = Arc::clone(&seen);
    let _registration = registry.register(queue.remote_poster(), move |(a, b)| {
        sink.lock().unwrap().push((a, b));
    });

    registry.notify((1, 2));
    queue.run_until_idle();
    assert_eq!(*seen.lock().unwrap(), vec![(1, 2)]);
}

#[test]
fn register_with_move_only_param() {
    // A boxed value stands for `std::unique_ptr<int>`. The arguments are
    // cloned for each callback, so this type needs `Clone` here.
    let queue = TaskQueue::default();
    let registry = CallbackRegistry::<Box<i32>>::new();
    let seen = Arc::new(Mutex::new(Vec::new()));

    let sink = Arc::clone(&seen);
    let _registration = registry.register(queue.remote_poster(), move |value| {
        sink.lock().unwrap().push(*value);
    });

    registry.notify(Box::new(1));
    queue.run_until_idle();
    assert_eq!(*seen.lock().unwrap(), vec![1]);
}

#[test]
fn register_with_pointer_param() {
    // A null pointer of the C++ test is `None` here.
    let queue = TaskQueue::default();
    let registry = CallbackRegistry::<Option<i32>>::new();
    let seen = Arc::new(Mutex::new(Vec::new()));

    let sink = Arc::clone(&seen);
    let _registration = registry.register(queue.remote_poster(), move |value| {
        sink.lock().unwrap().push(value.is_none());
    });

    registry.notify(None);
    queue.run_until_idle();
    assert_eq!(*seen.lock().unwrap(), vec![true]);
}

#[test]
fn register_with_reference_param() {
    // The C++ `const int&` argument is a copy of the value here: the call is
    // posted, so the callback cannot keep a reference to the caller's int.
    let queue = TaskQueue::default();
    let registry = CallbackRegistry::<i32>::new();
    let seen = Arc::new(Mutex::new(Vec::new()));

    let sink = Arc::clone(&seen);
    let _registration = registry.register(queue.remote_poster(), move |value| {
        sink.lock().unwrap().push(value);
    });

    let i = 1;
    registry.notify(i);
    queue.run_until_idle();
    assert_eq!(*seen.lock().unwrap(), vec![1]);
}

#[test]
fn register_after_notify() {
    let queue = TaskQueue::default();
    let registry = ClosureRegistry::new();
    let first = Arc::new(AtomicUsize::new(0));
    let second = Arc::new(AtomicUsize::new(0));

    let count_1 = Arc::clone(&first);
    let _registration_1 = registry.register(queue.remote_poster(), move |()| {
        count_1.fetch_add(1, Ordering::SeqCst);
    });

    registry.notify(());
    queue.run_until_idle();
    assert_eq!(first.load(Ordering::SeqCst), 1);

    let count_2 = Arc::clone(&second);
    let _registration_2 = registry.register(queue.remote_poster(), move |()| {
        count_2.fetch_add(1, Ordering::SeqCst);
    });

    registry.notify(());
    queue.run_until_idle();
    assert_eq!(first.load(Ordering::SeqCst), 2);
    assert_eq!(second.load(Ordering::SeqCst), 1);
}

#[test]
fn empty_registry() {
    let queue = TaskQueue::default();
    let registry = ClosureRegistry::new();
    registry.notify(());
    queue.run_until_idle();
    assert_eq!(queue.pending_count(), 0);
}

#[test]
fn unregister_callback() {
    let queue = TaskQueue::default();
    let registry = ClosureRegistry::new();
    let first = Arc::new(AtomicUsize::new(0));
    let second = Arc::new(AtomicUsize::new(0));

    let count_1 = Arc::clone(&first);
    let registration_1 = registry.register(queue.remote_poster(), move |()| {
        count_1.fetch_add(1, Ordering::SeqCst);
    });
    let count_2 = Arc::clone(&second);
    let registration_2 = registry.register(queue.remote_poster(), move |()| {
        count_2.fetch_add(1, Ordering::SeqCst);
    });

    registry.notify(());
    queue.run_until_idle();
    assert_eq!(first.load(Ordering::SeqCst), 1);
    assert_eq!(second.load(Ordering::SeqCst), 1);

    drop(registration_1);
    registry.notify(());
    queue.run_until_idle();
    assert_eq!(first.load(Ordering::SeqCst), 1);
    assert_eq!(second.load(Ordering::SeqCst), 2);

    drop(registration_2);
    registry.notify(());
    queue.run_until_idle();
    assert_eq!(first.load(Ordering::SeqCst), 1);
    assert_eq!(second.load(Ordering::SeqCst), 2);
}

#[test]
fn register_during_notification() {
    let queue = TaskQueue::default();
    let registry = ClosureRegistry::new();
    let first = Arc::new(AtomicUsize::new(0));
    let second = Arc::new(AtomicUsize::new(0));
    let registration_2: Arc<Mutex<Option<Box<dyn CallbackRegistration>>>> =
        Arc::new(Mutex::new(None));

    // Register callback_2 during callback_1's notification run. callback_1
    // does this once, as in the C++ test.
    let count_1 = Arc::clone(&first);
    let registry_for_cb = registry.clone();
    let poster = queue.remote_poster();
    let slot = Arc::clone(&registration_2);
    let second_count = Arc::clone(&second);
    let _registration_1 = registry.register(queue.remote_poster(), move |()| {
        count_1.fetch_add(1, Ordering::SeqCst);
        let mut slot = slot.lock().unwrap();
        if slot.is_none() {
            let count_2 = Arc::clone(&second_count);
            *slot = Some(registry_for_cb.register(poster.clone(), move |()| {
                count_2.fetch_add(1, Ordering::SeqCst);
            }));
        }
    });

    registry.notify(());
    queue.run_until_idle();
    // The callback that was registered during the run is not called by it.
    assert_eq!(first.load(Ordering::SeqCst), 1);
    assert_eq!(second.load(Ordering::SeqCst), 0);
    assert!(registration_2.lock().unwrap().is_some());

    registry.notify(());
    queue.run_until_idle();
    assert_eq!(first.load(Ordering::SeqCst), 2);
    assert_eq!(second.load(Ordering::SeqCst), 1);
}

#[test]
fn registration_ids_wrap_around_like_the_cpp_uint32() {
    let queue = TaskQueue::default();
    let registry = ClosureRegistry::new();
    registry.lock().next_registration_id = u32::MAX;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let registration = registry.register(queue.remote_poster(), move |()| {
        count.fetch_add(1, Ordering::SeqCst);
    });
    registry.notify(());
    queue.run_until_idle();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(registry.lock().next_registration_id, 0);
    drop(registration);
    assert!(registry.lock().callbacks.is_empty());
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the scoped signal, with a fake GObject. The fake has the reference
//! counts, the floating references, the signals and the finalize notifiers that
//! the C++ test uses from GLib.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::glib::scoped_gobject::{take_gobject, ScopedGObject};

const SOME_SIGNAL: &str = "some-signal";

/// A fake GObject of a type with one signal, "some-signal".
#[derive(Clone)]
struct FakeObject(Rc<ObjectInner>);

struct ObjectInner {
    refs: Cell<u32>,
    floating: Cell<bool>,
    connections: RefCell<Vec<Connection>>,
    next_handler_id: Cell<u64>,
}

struct Connection {
    id: u64,
    signal: String,
    closure: Rc<ClosureInner>,
}

/// A fake GClosure. The finalize notifier runs once, when the closure is
/// finalized.
struct ClosureInner {
    callback: Rc<dyn Fn(&FakeObject)>,
    finalize: RefCell<Option<Box<dyn FnOnce()>>>,
}

#[derive(Clone)]
struct FakeClosure(Rc<ClosureInner>);

impl FakeClosure {
    /// Runs the finalize notifier, if it is still there.
    fn finalize(&self) {
        let notifier = self.0.finalize.borrow_mut().take();
        if let Some(notifier) = notifier {
            notifier();
        }
    }
}

impl FakeObject {
    /// `g_object_new`: a floating object with one reference.
    fn new_floating() -> Self {
        FakeObject(Rc::new(ObjectInner {
            refs: Cell::new(1),
            floating: Cell::new(true),
            connections: RefCell::new(Vec::new()),
            next_handler_id: Cell::new(1),
        }))
    }

    /// Removes a connection, and finalizes its closure. The connection is taken
    /// out of the list before the notifier runs.
    fn disconnect(&self, handler_id: u64) {
        let removed = {
            let mut connections = self.0.connections.borrow_mut();
            connections
                .iter()
                .position(|connection| connection.id == handler_id)
                .map(|index| connections.remove(index))
        };
        if let Some(connection) = removed {
            FakeClosure(connection.closure).finalize();
        }
    }
}

impl GObjectOps for FakeObject {
    fn g_object_ref(&self) {
        self.0.refs.set(self.0.refs.get() + 1);
    }

    fn g_object_unref(&self) {
        let refs = self.0.refs.get() - 1;
        self.0.refs.set(refs);
        if refs == 0 {
            // Finalize: the closures of the connections are finalized.
            let connections: Vec<Connection> = self.0.connections.borrow_mut().drain(..).collect();
            for connection in connections {
                FakeClosure(connection.closure).finalize();
            }
        }
    }

    fn g_object_is_floating(&self) -> bool {
        self.0.floating.get()
    }

    fn g_object_ref_sink(&self) {
        if self.0.floating.get() {
            // The floating reference becomes the reference of the caller.
            self.0.floating.set(false);
        } else {
            self.g_object_ref();
        }
    }
}

impl GSignalOps for FakeObject {
    type Closure = FakeClosure;

    fn g_cclosure_new(
        &self,
        _swapped: bool,
        callback: Rc<dyn Fn(&Self)>,
        finalize: Box<dyn FnOnce()>,
    ) -> FakeClosure {
        FakeClosure(Rc::new(ClosureInner {
            callback,
            finalize: RefCell::new(Some(finalize)),
        }))
    }

    fn g_signal_connect_closure(
        &self,
        detailed_signal: &str,
        closure: &FakeClosure,
        _after: bool,
    ) -> u64 {
        // Only "some-signal" exists on this type.
        if detailed_signal != SOME_SIGNAL {
            return 0;
        }
        let id = self.0.next_handler_id.get();
        self.0.next_handler_id.set(id + 1);
        self.0.connections.borrow_mut().push(Connection {
            id,
            signal: detailed_signal.to_owned(),
            closure: Rc::clone(&closure.0),
        });
        id
    }

    fn g_signal_handler_disconnect(&self, handler_id: u64) {
        self.disconnect(handler_id);
    }

    fn g_closure_remove_finalize_notifier(&self, closure: &FakeClosure) {
        closure.0.finalize.borrow_mut().take();
    }

    fn g_closure_unref(&self, closure: &FakeClosure) {
        // The floating reference is the only one, so the closure is finalized.
        closure.finalize();
    }
}

/// `g_signal_emit_by_name` on an object with no arguments.
fn emit_signal(object: &FakeObject, name: &str) {
    let callbacks: Vec<Rc<ClosureInner>> = object
        .0
        .connections
        .borrow()
        .iter()
        .filter(|connection| connection.signal == name)
        .map(|connection| Rc::clone(&connection.closure))
        .collect();
    for closure in callbacks {
        (closure.callback)(object);
    }
}

fn create_gobject() -> ScopedGObject<FakeObject> {
    take_gobject(FakeObject::new_floating())
}

#[test]
fn empty() {
    let signal: ScopedGSignal<FakeObject> = ScopedGSignal::default();
    assert!(!signal.connected());
}

#[test]
fn construction() {
    let instance = create_gobject();
    assert!(instance.get().is_some());
    let signal = ScopedGSignal::new_scoped(&instance, SOME_SIGNAL, |_: &FakeObject| {}, 0);
    assert!(signal.connected());
}

#[test]
fn disconnects_on_destruction() {
    let instance = create_gobject();
    let fired = Rc::new(Cell::new(false));
    {
        let fired = Rc::clone(&fired);
        let signal = ScopedGSignal::new_scoped(
            &instance,
            SOME_SIGNAL,
            move |_: &FakeObject| fired.set(true),
            0,
        );
        assert!(signal.connected());
    }
    emit_signal(instance.get().expect("instance"), SOME_SIGNAL);
    assert!(!fired.get());
}

#[test]
fn disconnects_on_gclosure_finalize() {
    let mut instance = create_gobject();
    let signal = ScopedGSignal::new_scoped(&instance, SOME_SIGNAL, |_: &FakeObject| {}, 0);
    assert!(signal.connected());
    // Dropping the last reference finalizes the closure.
    instance.reset();
    assert!(!signal.connected());
}

#[test]
fn disconnects_on_reset() {
    let instance = create_gobject();
    let mut signal = ScopedGSignal::new_scoped(&instance, SOME_SIGNAL, |_: &FakeObject| {}, 0);
    assert!(signal.connected());
    signal.reset();
    assert!(!signal.connected());
}

#[test]
fn move_construct() {
    let instance = create_gobject();
    let mut signal1 = ScopedGSignal::new_scoped(&instance, SOME_SIGNAL, |_: &FakeObject| {}, 0);
    assert!(signal1.connected());
    let signal2 = std::mem::take(&mut signal1);
    assert!(!signal1.connected());
    assert!(signal2.connected());
}

#[test]
fn move_assign() {
    let instance = create_gobject();
    let mut signal1 = ScopedGSignal::new_scoped(&instance, SOME_SIGNAL, |_: &FakeObject| {}, 0);
    assert!(signal1.connected());
    // Assigning over a connected signal disconnects its old handler.
    let other = create_gobject();
    let mut signal2 = ScopedGSignal::new_scoped(&other, SOME_SIGNAL, |_: &FakeObject| {}, 0);
    assert!(signal2.connected());
    signal2 = std::mem::take(&mut signal1);
    assert!(!signal1.connected());
    assert!(signal2.connected());
}

#[test]
fn signal_handler_called() {
    let instance = create_gobject();
    let fired = Rc::new(Cell::new(false));
    let handler_fired = Rc::clone(&fired);
    let signal = ScopedGSignal::new_scoped(
        &instance,
        SOME_SIGNAL,
        move |_: &FakeObject| handler_fired.set(true),
        0,
    );
    assert!(signal.connected());
    emit_signal(instance.get().expect("instance"), SOME_SIGNAL);
    assert!(fired.get());
}

#[test]
fn invalid_signal() {
    let instance = create_gobject();
    let signal = ScopedGSignal::new_scoped(&instance, "invalid-signal", |_: &FakeObject| {}, 0);
    assert!(!signal.connected());
}

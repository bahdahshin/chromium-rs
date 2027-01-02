// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/permissions/permission_prompt_observer_unittest.cc`.
//!
//! The C++ fixture creates a `WebContents`, which is not ported. The tests use a
//! new [`PermissionPromptObserver`] instead. The mock observer records the
//! notifications, so that a test can check each one in order.
//!
//! The last C++ test, `EmbeddedPermissionPromptFlowModelScopeIsIdempotentAndReleasedOnDestroy`,
//! uses [`FlowModelScope`], which mirrors only the two members of
//! `EmbeddedPermissionPromptFlowModel` that the test exercises:
//! `prompt_showing_scope_` and `EnsurePromptShowingScope()`. The rest of the class
//! (`embedded_permission_prompt_flow_model.cc`, 347 lines) is not ported.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use ui_gfx_s1::geometry::Size;

use super::{Observer, PermissionPromptObserver, PromptShowingScope};

/// `MockObserver`: records the notifications it gets.
#[derive(Default)]
struct MockObserver {
    calls: Vec<(bool, Size)>,
}

impl Observer for MockObserver {
    fn on_permission_prompt_changed(&mut self, is_showing: bool, prompt_size: Size) {
        self.calls.push((is_showing, prompt_size));
    }
}

/// The fixture: an observer with a mock observer added.
struct Fixture {
    observer: PermissionPromptObserver,
    mock: Rc<RefCell<MockObserver>>,
}

impl Fixture {
    fn new() -> Self {
        let observer = PermissionPromptObserver::new();
        let mock = Rc::new(RefCell::new(MockObserver::default()));
        observer.add_observer(Rc::clone(&mock) as Rc<RefCell<dyn Observer>>);
        Self { observer, mock }
    }

    /// The notifications that the mock observer got since the last call.
    fn take_calls(&self) -> Vec<(bool, Size)> {
        std::mem::take(&mut self.mock.borrow_mut().calls)
    }
}

#[test]
fn direct_prompt_notifies_on_show_resize_and_hide() {
    let fixture = Fixture::new();
    let observer = &fixture.observer;
    assert!(!observer.is_showing());
    assert_eq!(Size::default(), observer.prompt_size());

    observer.notify_permission_prompt_changed(true, Size::new(100, 200));
    assert_eq!(vec![(true, Size::new(100, 200))], fixture.take_calls());
    assert!(observer.is_showing());
    assert_eq!(Size::new(100, 200), observer.prompt_size());

    // A duplicate notification with an identical state and size is deduplicated.
    observer.notify_permission_prompt_changed(true, Size::new(100, 200));
    assert!(fixture.take_calls().is_empty());

    observer.notify_permission_prompt_changed(true, Size::new(120, 220));
    assert_eq!(vec![(true, Size::new(120, 220))], fixture.take_calls());
    assert_eq!(Size::new(120, 220), observer.prompt_size());

    observer.notify_permission_prompt_changed(false, Size::default());
    assert_eq!(vec![(false, Size::default())], fixture.take_calls());
    assert!(!observer.is_showing());
    assert_eq!(Size::default(), observer.prompt_size());
}

#[test]
fn prompt_showing_scopes_combine_without_duplicate() {
    let fixture = Fixture::new();
    let observer = &fixture.observer;
    let mut scope1 = observer.create_prompt_showing_scope();
    assert_eq!(vec![(true, Size::default())], fixture.take_calls());
    assert!(observer.is_showing());

    // Acquiring a second scope while already showing emits no duplicate event.
    let mut scope2 = observer.create_prompt_showing_scope();
    assert!(fixture.take_calls().is_empty());
    assert!(observer.is_showing());

    // Ending the first scope keeps `is_showing` true while `scope2` is active.
    scope1.run_and_reset();
    assert!(fixture.take_calls().is_empty());
    assert!(observer.is_showing());

    // Ending the last scope notifies `false`.
    scope2.run_and_reset();
    assert_eq!(vec![(false, Size::default())], fixture.take_calls());
    assert!(!observer.is_showing());
}

#[test]
fn combines_overlapping_direct_and_prompt_showing_scopes() {
    let fixture = Fixture::new();
    let observer = &fixture.observer;
    observer.notify_permission_prompt_changed(true, Size::new(80, 90));
    assert_eq!(vec![(true, Size::new(80, 90))], fixture.take_calls());
    let mut scope = observer.create_prompt_showing_scope();
    assert!(fixture.take_calls().is_empty());
    assert!(observer.is_showing());
    assert_eq!(Size::new(80, 90), observer.prompt_size());

    // Hiding the direct prompt clears the size but keeps `is_showing` true.
    observer.notify_permission_prompt_changed(false, Size::default());
    assert_eq!(vec![(true, Size::default())], fixture.take_calls());
    assert!(observer.is_showing());
    assert_eq!(Size::default(), observer.prompt_size());

    scope.run_and_reset();
    assert_eq!(vec![(false, Size::default())], fixture.take_calls());
    assert!(!observer.is_showing());
}

#[test]
fn prompt_showing_scope_outliving_the_observer_is_safe() {
    let fixture = Fixture::new();
    let mut scope = fixture.observer.create_prompt_showing_scope();
    assert_eq!(vec![(true, Size::default())], fixture.take_calls());
    fixture
        .observer
        .remove_observer(&(Rc::clone(&fixture.mock) as Rc<RefCell<dyn Observer>>));
    let Fixture { observer, mock } = fixture;
    drop(observer);
    // Running the scope after the observer is destroyed is a no-op.
    scope.run_and_reset();
    assert!(mock.borrow().calls.is_empty());
}

#[test]
fn removed_observer_is_not_notified() {
    let fixture = Fixture::new();
    fixture
        .observer
        .remove_observer(&(Rc::clone(&fixture.mock) as Rc<RefCell<dyn Observer>>));
    fixture
        .observer
        .notify_permission_prompt_changed(true, Size::new(1, 1));
    assert!(fixture.take_calls().is_empty());
}

/// The part of `EmbeddedPermissionPromptFlowModel` that the last C++ test uses:
/// the `prompt_showing_scope_` member and `EnsurePromptShowingScope()`. The scope
/// is released when this value is dropped, as the C++ member is.
struct FlowModelScope<'a> {
    observer: &'a PermissionPromptObserver,
    prompt_showing_scope: Option<PromptShowingScope>,
}

impl<'a> FlowModelScope<'a> {
    fn new(observer: &'a PermissionPromptObserver) -> Self {
        Self {
            observer,
            prompt_showing_scope: None,
        }
    }

    /// `EnsurePromptShowingScope()`: acquires the scope if it is not held.
    fn ensure_prompt_showing_scope(&mut self) {
        if self.prompt_showing_scope.is_some() {
            return;
        }
        self.prompt_showing_scope = Some(self.observer.create_prompt_showing_scope());
    }
}

#[test]
fn embedded_flow_model_scope_is_idempotent_and_released_on_destroy() {
    let fixture = Fixture::new();
    let mut flow_model = FlowModelScope::new(&fixture.observer);
    // First screen acquires the scope and notifies `true` once.
    flow_model.ensure_prompt_showing_scope();
    assert!(fixture.observer.is_showing());
    assert_eq!(vec![(true, Size::default())], fixture.take_calls());

    // Subsequent calls across multi-screen transitions are idempotent.
    flow_model.ensure_prompt_showing_scope();
    assert!(fixture.observer.is_showing());
    assert!(fixture.take_calls().is_empty());

    // Destroying the flow model releases the scope and notifies `false`.
    drop(flow_model);
    assert!(!fixture.observer.is_showing());
    assert_eq!(vec![(false, Size::default())], fixture.take_calls());
}

/// Adds `late` to the observer the first time it is notified.
struct AddsLateObserver {
    observer: Weak<PermissionPromptObserver>,
    late: Rc<RefCell<MockObserver>>,
    added: bool,
}

impl Observer for AddsLateObserver {
    fn on_permission_prompt_changed(&mut self, _is_showing: bool, _prompt_size: Size) {
        if self.added {
            return;
        }
        self.added = true;
        if let Some(observer) = self.observer.upgrade() {
            observer.add_observer(Rc::clone(&self.late) as Rc<RefCell<dyn Observer>>);
        }
    }
}

#[test]
fn observer_added_during_notification_is_notified() {
    let observer = Rc::new(PermissionPromptObserver::new());
    let late = Rc::new(RefCell::new(MockObserver::default()));
    let adds = Rc::new(RefCell::new(AddsLateObserver {
        observer: Rc::downgrade(&observer),
        late: Rc::clone(&late),
        added: false,
    }));
    observer.add_observer(adds as Rc<RefCell<dyn Observer>>);

    observer.notify_permission_prompt_changed(true, Size::new(1, 1));
    assert_eq!(vec![(true, Size::new(1, 1))], late.borrow().calls);
}

/// Removes `other` from the observer when it is notified, and records the call.
struct RemovesOtherObserver {
    observer: Weak<PermissionPromptObserver>,
    other: Rc<RefCell<dyn Observer>>,
    called: Rc<Cell<bool>>,
}

impl Observer for RemovesOtherObserver {
    fn on_permission_prompt_changed(&mut self, _is_showing: bool, _prompt_size: Size) {
        self.called.set(true);
        if let Some(observer) = self.observer.upgrade() {
            observer.remove_observer(&self.other);
        }
    }
}

#[test]
fn observer_removed_during_notification_is_not_notified() {
    let observer = Rc::new(PermissionPromptObserver::new());
    let called = Rc::new(Cell::new(false));
    let removed = Rc::new(RefCell::new(MockObserver::default()));
    let remover = Rc::new(RefCell::new(RemovesOtherObserver {
        observer: Rc::downgrade(&observer),
        other: Rc::clone(&removed) as Rc<RefCell<dyn Observer>>,
        called: Rc::clone(&called),
    }));
    observer.add_observer(remover as Rc<RefCell<dyn Observer>>);
    observer.add_observer(Rc::clone(&removed) as Rc<RefCell<dyn Observer>>);

    observer.notify_permission_prompt_changed(true, Size::new(1, 1));
    assert!(called.get());
    assert!(removed.borrow().calls.is_empty());
}

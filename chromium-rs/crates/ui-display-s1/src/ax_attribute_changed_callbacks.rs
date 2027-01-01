// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/views/accessibility/ax_attribute_changed_callbacks.{h,cc}`.
//!
//! Each C++ `RepeatingCallbackList<void(A, B)>` is a `CallbackList` of the tuple
//! `(A, B)`. A callback receives `&(A, B)`. The value of a string or list
//! attribute is passed as an owned `Option`, so `notify_*` takes it by reference
//! and clones it into the tuple for each notification.
//!
//! The C++ `AttributeCallbackMap` creates its `std::map` when the first callback
//! is added. It is an `Option<BTreeMap>` here, for the same reason.

use std::collections::BTreeMap;

use chromium_base::observers::{CallbackList, Subscription};
use chromium_mojom::ui::accessibility::ax_enums::{
    BoolAttribute, IntAttribute, IntListAttribute, Role, State, StringAttribute,
};

/// `ui::RoleCallbackList`.
pub type RoleCallbackList = CallbackList<Role>;
/// `ui::IntAttributeCallbackList`.
pub type IntAttributeCallbackList = CallbackList<(IntAttribute, Option<i32>)>;
/// `ui::StringAttributeCallbackList`.
pub type StringAttributeCallbackList = CallbackList<(StringAttribute, Option<String>)>;
/// `ui::BoolAttributeCallbackList`.
pub type BoolAttributeCallbackList = CallbackList<(BoolAttribute, Option<bool>)>;
/// `ui::StateCallbackList`.
pub type StateCallbackList = CallbackList<(State, bool)>;
/// `ui::IntListAttributeCallbackList`.
pub type IntListAttributeCallbackList = CallbackList<(IntListAttribute, Option<Vec<i32>>)>;

/// `ui::AXAttributeChangedCallbacks`.
#[derive(Default)]
pub struct AXAttributeChangedCallbacks {
    on_role_changed_callbacks: RoleCallbackList,
    string_attribute_callbacks: AttributeCallbackMap<StringAttribute, Option<String>>,
    int_attribute_callbacks: AttributeCallbackMap<IntAttribute, Option<i32>>,
    bool_attribute_callbacks: AttributeCallbackMap<BoolAttribute, Option<bool>>,
    state_callbacks: AttributeCallbackMap<State, bool>,
    int_list_attribute_callbacks: AttributeCallbackMap<IntListAttribute, Option<Vec<i32>>>,
}

impl AXAttributeChangedCallbacks {
    /// `AXAttributeChangedCallbacks::AXAttributeChangedCallbacks`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddRoleChangedCallback`.
    pub fn add_role_changed_callback(
        &mut self,
        callback: impl Fn(&Role) + 'static,
    ) -> Subscription {
        self.on_role_changed_callbacks.add(callback)
    }

    /// `NotifyRoleChanged`.
    pub fn notify_role_changed(&self, role: Role) {
        self.on_role_changed_callbacks.notify(&role);
    }

    /// `AddStringAttributeChangedCallback`.
    pub fn add_string_attribute_changed_callback(
        &mut self,
        attribute: StringAttribute,
        callback: impl Fn(&(StringAttribute, Option<String>)) + 'static,
    ) -> Subscription {
        self.string_attribute_callbacks.add(attribute, callback)
    }

    /// `NotifyStringAttributeChanged`.
    pub fn notify_string_attribute_changed(
        &self,
        attribute: StringAttribute,
        value: &Option<String>,
    ) {
        self.string_attribute_callbacks
            .notify(attribute, value.clone());
    }

    /// `AddIntAttributeChangedCallback`.
    pub fn add_int_attribute_changed_callback(
        &mut self,
        attribute: IntAttribute,
        callback: impl Fn(&(IntAttribute, Option<i32>)) + 'static,
    ) -> Subscription {
        self.int_attribute_callbacks.add(attribute, callback)
    }

    /// `NotifyIntAttributeChanged`.
    pub fn notify_int_attribute_changed(&self, attribute: IntAttribute, value: Option<i32>) {
        self.int_attribute_callbacks.notify(attribute, value);
    }

    /// `AddBoolAttributeChangedCallback`.
    pub fn add_bool_attribute_changed_callback(
        &mut self,
        attribute: BoolAttribute,
        callback: impl Fn(&(BoolAttribute, Option<bool>)) + 'static,
    ) -> Subscription {
        self.bool_attribute_callbacks.add(attribute, callback)
    }

    /// `NotifyBoolAttributeChanged`.
    pub fn notify_bool_attribute_changed(&self, attribute: BoolAttribute, value: Option<bool>) {
        self.bool_attribute_callbacks.notify(attribute, value);
    }

    /// `AddStateChangedCallback`.
    pub fn add_state_changed_callback(
        &mut self,
        state: State,
        callback: impl Fn(&(State, bool)) + 'static,
    ) -> Subscription {
        self.state_callbacks.add(state, callback)
    }

    /// `NotifyStateChanged`.
    pub fn notify_state_changed(&self, state: State, is_enabled: bool) {
        self.state_callbacks.notify(state, is_enabled);
    }

    /// `AddIntListAttributeChangedCallback`.
    pub fn add_int_list_attribute_changed_callback(
        &mut self,
        attribute: IntListAttribute,
        callback: impl Fn(&(IntListAttribute, Option<Vec<i32>>)) + 'static,
    ) -> Subscription {
        self.int_list_attribute_callbacks.add(attribute, callback)
    }

    /// `NotifyIntListAttributeChanged`.
    pub fn notify_int_list_attribute_changed(
        &self,
        attribute: IntListAttribute,
        value: &Option<Vec<i32>>,
    ) {
        self.int_list_attribute_callbacks
            .notify(attribute, value.clone());
    }
}

/// `AXAttributeChangedCallbacks::AttributeCallbackMap`: one callback list for each
/// attribute that has one.
pub struct AttributeCallbackMap<K: 'static, V: 'static> {
    map: Option<BTreeMap<K, CallbackList<(K, V)>>>,
}

impl<K, V> Default for AttributeCallbackMap<K, V>
where
    K: Ord + Copy + 'static,
    V: 'static,
{
    fn default() -> Self {
        Self { map: None }
    }
}

impl<K, V> AttributeCallbackMap<K, V>
where
    K: Ord + Copy + 'static,
    V: 'static,
{
    /// `Add`: creates the map on the first call.
    pub fn add(&mut self, attribute: K, callback: impl Fn(&(K, V)) + 'static) -> Subscription {
        self.map
            .get_or_insert_with(BTreeMap::new)
            .entry(attribute)
            .or_default()
            .add(callback)
    }

    /// `Notify`: calls the callbacks of `attribute`, if there are any.
    pub fn notify(&self, attribute: K, value: V) {
        if let Some(callbacks) = self.map.as_ref().and_then(|map| map.get(&attribute)) {
            callbacks.notify(&(attribute, value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn role_callbacks_receive_the_notified_role() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut callbacks = AXAttributeChangedCallbacks::new();
        let sink = seen.clone();
        let _subscription = callbacks.add_role_changed_callback(move |role| {
            sink.borrow_mut().push(*role);
        });
        callbacks.notify_role_changed(Role::kButton);
        callbacks.notify_role_changed(Role::kDialog);
        assert_eq!(*seen.borrow(), vec![Role::kButton, Role::kDialog]);
    }

    #[test]
    fn dropped_subscription_stops_the_callback() {
        let calls = Rc::new(RefCell::new(0));
        let mut callbacks = AXAttributeChangedCallbacks::new();
        let sink = calls.clone();
        let subscription = callbacks.add_role_changed_callback(move |_| {
            *sink.borrow_mut() += 1;
        });
        callbacks.notify_role_changed(Role::kButton);
        drop(subscription);
        callbacks.notify_role_changed(Role::kButton);
        assert_eq!(*calls.borrow(), 1);
    }

    #[test]
    fn string_attribute_callbacks_only_run_for_their_attribute() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut callbacks = AXAttributeChangedCallbacks::new();
        let sink = seen.clone();
        let _subscription = callbacks.add_string_attribute_changed_callback(
            StringAttribute::kName,
            move |(attribute, value)| {
                sink.borrow_mut().push((*attribute, value.clone()));
            },
        );
        callbacks.notify_string_attribute_changed(StringAttribute::kName, &Some("ok".to_owned()));
        callbacks
            .notify_string_attribute_changed(StringAttribute::kValue, &Some("other".to_owned()));
        callbacks.notify_string_attribute_changed(StringAttribute::kName, &None);
        assert_eq!(
            *seen.borrow(),
            vec![
                (StringAttribute::kName, Some("ok".to_owned())),
                (StringAttribute::kName, None),
            ]
        );
    }

    #[test]
    fn notify_without_any_callbacks_does_nothing() {
        let callbacks = AXAttributeChangedCallbacks::new();
        callbacks.notify_int_attribute_changed(IntAttribute::kTextSelStart, Some(3));
        callbacks.notify_bool_attribute_changed(BoolAttribute::kSelected, None);
        callbacks.notify_state_changed(State::kFocusable, true);
        callbacks.notify_int_list_attribute_changed(IntListAttribute::kControlsIds, &None);
    }

    #[test]
    fn int_bool_state_and_int_list_callbacks_receive_their_values() {
        let seen = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut callbacks = AXAttributeChangedCallbacks::new();

        let sink = seen.clone();
        let _int = callbacks.add_int_attribute_changed_callback(
            IntAttribute::kTextSelStart,
            move |(attribute, value)| {
                sink.borrow_mut()
                    .push(format!("int {attribute:?} {value:?}"));
            },
        );
        let sink = seen.clone();
        let _bool = callbacks.add_bool_attribute_changed_callback(
            BoolAttribute::kSelected,
            move |(attribute, value)| {
                sink.borrow_mut()
                    .push(format!("bool {attribute:?} {value:?}"));
            },
        );
        let sink = seen.clone();
        let _state =
            callbacks.add_state_changed_callback(State::kFocusable, move |(state, enabled)| {
                sink.borrow_mut().push(format!("state {state:?} {enabled}"));
            });
        let sink = seen.clone();
        let _list = callbacks.add_int_list_attribute_changed_callback(
            IntListAttribute::kControlsIds,
            move |(attribute, value)| {
                sink.borrow_mut()
                    .push(format!("list {attribute:?} {value:?}"));
            },
        );

        callbacks.notify_int_attribute_changed(IntAttribute::kTextSelStart, Some(3));
        callbacks.notify_bool_attribute_changed(BoolAttribute::kSelected, Some(true));
        callbacks.notify_state_changed(State::kFocusable, false);
        callbacks
            .notify_int_list_attribute_changed(IntListAttribute::kControlsIds, &Some(vec![1, 2]));
        callbacks.notify_int_list_attribute_changed(IntListAttribute::kControlsIds, &None);

        assert_eq!(
            *seen.borrow(),
            vec![
                format!("int {:?} {:?}", IntAttribute::kTextSelStart, Some(3)),
                format!("bool {:?} {:?}", BoolAttribute::kSelected, Some(true)),
                format!("state {:?} false", State::kFocusable),
                format!(
                    "list {:?} {:?}",
                    IntListAttribute::kControlsIds,
                    Some(vec![1, 2])
                ),
                format!(
                    "list {:?} {:?}",
                    IntListAttribute::kControlsIds,
                    None::<Vec<i32>>
                ),
            ]
        );
    }

    #[test]
    fn a_callback_added_later_runs_with_the_older_ones() {
        let mut callbacks = AXAttributeChangedCallbacks::new();
        let calls = Rc::new(RefCell::new(0));
        let sink = calls.clone();
        let _first = callbacks.add_state_changed_callback(State::kFocusable, move |_| {
            *sink.borrow_mut() += 1;
        });
        callbacks.notify_state_changed(State::kFocusable, true);
        let sink = calls.clone();
        let _second = callbacks.add_state_changed_callback(State::kFocusable, move |_| {
            *sink.borrow_mut() += 10;
        });
        callbacks.notify_state_changed(State::kFocusable, true);
        assert_eq!(*calls.borrow(), 1 + 1 + 10);
    }
}

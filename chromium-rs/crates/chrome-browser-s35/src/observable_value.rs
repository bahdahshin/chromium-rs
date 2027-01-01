// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/common/observable_value.h`.
//!
//! [`ObservableValue`] holds a value and notifies its observers when the value
//! changes. [`ObservableValueView`] is a read-only handle to the same value: it
//! reads the value and adds observers, but does not change it. [`ObservedValue`]
//! is a view together with a subscription, so that the observer stops when the
//! `ObservedValue` is dropped.
//!
//! The C++ templates pass the value to observers by value for scalar types and
//! by `const T&` otherwise. The Rust version always passes `&T`.
//!
//! The value is kept as an `Rc<T>`. Observers are called with a clone of that
//! `Rc`, and no `RefCell` borrow is held while they run. So an observer may read
//! the value through a view, and may also call `set`: the nested call notifies
//! the observers again, as in the C++.
//!
//! The C++ receiver overloads (`AddObserver(Receiver*, method)`) are written as
//! closures in Rust: the closure captures the receiver, for example an
//! `Rc<RefCell<R>>` or a `Weak`. The C++ `Unretained` receiver must outlive the
//! subscription, and the closure has no such requirement.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::observers::{CallbackList, Subscription};

/// The state shared by an [`ObservableValue`] and its views.
struct Shared<T: 'static> {
    value: RefCell<Rc<T>>,
    callback_list: CallbackList<T>,
}

/// `glic::ObservableValueView<T>`: reads the current value and subscribes to
/// changes, but does not change the value.
///
/// The view is a handle: it shares the value with its [`ObservableValue`]. The
/// C++ class is not copyable; this handle is not `Clone` either. Use
/// [`ObservableValue::view`] to get one.
pub struct ObservableValueView<T: 'static> {
    shared: Rc<Shared<T>>,
}

impl<T: 'static> ObservableValueView<T> {
    fn from_shared(shared: Rc<Shared<T>>) -> Self {
        Self { shared }
    }

    /// `get()`, `value()` and `operator*`: the current value.
    pub fn get(&self) -> Rc<T> {
        Rc::clone(&self.shared.value.borrow())
    }

    /// `value()`: the current value. Same as [`ObservableValueView::get`].
    pub fn value(&self) -> Rc<T> {
        self.get()
    }

    /// `AddObserver(Callback)`: registers a callback to be called whenever the
    /// value changes.
    pub fn add_observer(&self, callback: impl Fn(&T) + 'static) -> Subscription {
        self.shared.callback_list.add(callback)
    }

    /// `AddObserver(RepeatingClosure)`: registers a closure without arguments to
    /// be called whenever the value changes.
    pub fn add_observer_closure(&self, closure: impl Fn() + 'static) -> Subscription {
        self.shared.callback_list.add(move |_: &T| closure())
    }

    /// `AddObserverAndNotify(Callback)`: registers a callback and immediately
    /// calls it with the current value.
    pub fn add_observer_and_notify(&self, callback: impl Fn(&T) + 'static) -> Subscription {
        let current = self.get();
        callback(&current);
        self.shared.callback_list.add(callback)
    }

    /// `AddObserverAndNotify(RepeatingClosure)`: registers a closure and
    /// immediately calls it.
    pub fn add_observer_and_notify_closure(&self, closure: impl Fn() + 'static) -> Subscription {
        closure();
        self.add_observer_closure(closure)
    }

    /// `Observe(receiver, method)`: returns an [`ObservedValue`] whose observer
    /// is `callback`. The callback is not called at once.
    pub fn observe(&self, callback: impl Fn(&T) + 'static) -> ObservedValue<T> {
        ObservedValue::new(self, self.add_observer(callback))
    }

    /// `ObserveAndNotify(receiver, method)`: like [`ObservableValueView::observe`],
    /// but calls `callback` at once with the current value.
    pub fn observe_and_notify(&self, callback: impl Fn(&T) + 'static) -> ObservedValue<T> {
        ObservedValue::new(self, self.add_observer_and_notify(callback))
    }

    /// `HasObservers()`: true if at least one observer is registered.
    pub fn has_observers(&self) -> bool {
        !self.shared.callback_list.is_empty()
    }
}

impl<T: PartialEq + 'static> PartialEq for ObservableValueView<T> {
    /// `operator==(view, view)`: compares the values.
    fn eq(&self, other: &Self) -> bool {
        *self.get() == *other.get()
    }
}

impl<T: PartialEq + 'static> PartialEq<T> for ObservableValueView<T> {
    /// `operator==(view, value)`: compares the value with `other`.
    fn eq(&self, other: &T) -> bool {
        *self.get() == *other
    }
}

impl<T: PartialEq + 'static> PartialEq<ObservedValue<T>> for ObservableValueView<T> {
    /// `operator==(view, observed)`: compares the values.
    fn eq(&self, other: &ObservedValue<T>) -> bool {
        *self.get() == *other.get()
    }
}

/// `glic::ObservableValue<T>`: a value that notifies its observers when it is
/// changed with [`ObservableValue::set`].
pub struct ObservableValue<T: 'static> {
    shared: Rc<Shared<T>>,
}

impl<T: 'static> ObservableValue<T> {
    /// `ObservableValue(initial_value)`.
    pub fn new(initial_value: T) -> Self {
        Self {
            shared: Rc::new(Shared {
                value: RefCell::new(Rc::new(initial_value)),
                callback_list: CallbackList::default(),
            }),
        }
    }

    /// `view()`: a read-only handle to this value.
    pub fn view(&self) -> ObservableValueView<T> {
        ObservableValueView::from_shared(Rc::clone(&self.shared))
    }

    /// `get()`, `value()` and `operator*`: the current value.
    pub fn get(&self) -> Rc<T> {
        self.view().get()
    }

    /// `value()`: the current value.
    pub fn value(&self) -> Rc<T> {
        self.get()
    }

    /// `Set(new_value)` for a type with `==`: stores the value and notifies the
    /// observers, but only if the new value differs from the current one.
    /// Returns true if the observers were notified.
    pub fn set(&self, new_value: T) -> bool
    where
        T: PartialEq,
    {
        if *self.get() == new_value {
            return false;
        }
        self.set_always_notify(new_value);
        true
    }

    /// `Set(new_value)` for a type without `==`: always stores the value and
    /// notifies the observers.
    pub fn set_always_notify(&self, new_value: T) {
        *self.shared.value.borrow_mut() = Rc::new(new_value);
        self.notify();
    }

    /// `Notify()`: notifies the observers with the current value.
    pub fn notify(&self) {
        // The value is cloned out of the cell first, so that no borrow is held
        // while an observer runs.
        let current = self.get();
        self.shared.callback_list.notify(&current);
    }
}

impl<T: Default + 'static> Default for ObservableValue<T> {
    /// `ObservableValue()`: starts with `T::default()`.
    fn default() -> Self {
        Self::new(T::default())
    }
}

/// `glic::ObservedValue<T>`: a view with an active subscription. The observer
/// is removed when this value is dropped.
pub struct ObservedValue<T: 'static> {
    source: ObservableValueView<T>,
    subscription: Subscription,
}

impl<T: 'static> ObservedValue<T> {
    /// `ObservedValue(source, subscription)`.
    pub fn new(source: &ObservableValueView<T>, subscription: Subscription) -> Self {
        Self {
            source: ObservableValueView::from_shared(Rc::clone(&source.shared)),
            subscription,
        }
    }

    /// `get()`, `value()` and `operator*`: the current value of the source.
    pub fn get(&self) -> Rc<T> {
        self.source.get()
    }

    /// `value()`: the current value of the source.
    pub fn value(&self) -> Rc<T> {
        self.get()
    }

    /// Returns the subscription that keeps the observer registered.
    pub fn subscription(&self) -> &Subscription {
        &self.subscription
    }
}

impl<T: PartialEq + 'static> PartialEq for ObservedValue<T> {
    /// `operator==(observed, observed)`: compares the values.
    fn eq(&self, other: &Self) -> bool {
        *self.get() == *other.get()
    }
}

impl<T: PartialEq + 'static> PartialEq<ObservableValueView<T>> for ObservedValue<T> {
    /// `operator==(observed, view)`: compares the values.
    fn eq(&self, other: &ObservableValueView<T>) -> bool {
        *self.get() == *other.get()
    }
}

impl<T: PartialEq + 'static> PartialEq<T> for ObservedValue<T> {
    /// `operator==(observed, value)`: compares the value with `other`.
    fn eq(&self, other: &T) -> bool {
        *self.get() == *other
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// The receiver of the tests. The C++ has a non-const receiver (`TestReceiver`)
    /// and a const one (`ConstTestReceiver`) whose state is `mutable`. Here both
    /// are this type, since its state is in `RefCell` and `Cell`: a method takes
    /// `&self` for both.
    #[derive(Default)]
    struct TestReceiver {
        values: RefCell<Vec<i32>>,
        notify_count: Cell<i32>,
    }

    impl TestReceiver {
        fn on_value_changed(&self, value: i32) {
            self.values.borrow_mut().push(value);
        }

        fn on_notify(&self) {
            self.notify_count.set(self.notify_count.get() + 1);
        }

        fn values(&self) -> Vec<i32> {
            self.values.borrow().clone()
        }

        fn notify_count(&self) -> i32 {
            self.notify_count.get()
        }
    }

    /// Returns a shared receiver, and a clone to move into a callback.
    fn shared_receiver() -> (Rc<TestReceiver>, Rc<TestReceiver>) {
        let shared = Rc::new(TestReceiver::default());
        let for_callback = Rc::clone(&shared);
        (shared, for_callback)
    }

    #[test]
    fn initial_value_and_accessors() {
        let obs = ObservableValue::new(42);
        assert_eq!(42, *obs.get());
        assert_eq!(42, *obs.value());
    }

    #[test]
    fn default_constructor() {
        let obs_int = ObservableValue::<i32>::default();
        assert_eq!(0, *obs_int.get());

        let obs_str = ObservableValue::<String>::default();
        assert_eq!("", *obs_str.get());
    }

    #[test]
    fn pointer_access() {
        #[derive(Debug)]
        struct Data {
            name: String,
        }
        let obs = ObservableValue::new(Data {
            name: "test".to_owned(),
        });
        assert_eq!("test", obs.get().name);
    }

    #[test]
    fn set_notifies_on_change() {
        let obs = ObservableValue::new(10);
        let observed = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&observed);
        let _sub = obs
            .view()
            .add_observer(move |value| sink.borrow_mut().push(*value));

        // Value change should notify.
        assert!(obs.set(20));
        assert_eq!(20, *obs.get());
        assert_eq!(vec![20], *observed.borrow());

        // Same value should NOT notify.
        assert!(!obs.set(20));
        assert_eq!(vec![20], *observed.borrow());

        // Another change should notify.
        obs.set(30);
        assert_eq!(30, *obs.get());
        assert_eq!(vec![20, 30], *observed.borrow());
    }

    #[test]
    fn notify_forces_notification() {
        let obs = ObservableValue::new(10);
        let call_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&call_count);
        let _sub = obs
            .view()
            .add_observer(move |_| counter.set(counter.get() + 1));

        obs.notify();
        assert_eq!(1, call_count.get());
    }

    #[test]
    fn add_observer_and_notify() {
        let obs = ObservableValue::new(10);
        let observed = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&observed);
        let _sub = obs
            .view()
            .add_observer_and_notify(move |value| sink.borrow_mut().push(*value));

        // Should have been notified immediately with initial value.
        assert_eq!(vec![10], *observed.borrow());

        obs.set(20);
        assert_eq!(vec![10, 20], *observed.borrow());
    }

    #[test]
    fn closure_observer() {
        let obs = ObservableValue::new(10);
        let call_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&call_count);
        let _sub = obs
            .view()
            .add_observer_closure(move || counter.set(counter.get() + 1));

        obs.set(20);
        assert_eq!(1, call_count.get());
    }

    #[test]
    fn closure_observer_and_notify() {
        let obs = ObservableValue::new(10);
        let call_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&call_count);
        let _sub = obs
            .view()
            .add_observer_and_notify_closure(move || counter.set(counter.get() + 1));

        assert_eq!(1, call_count.get());
        obs.set(20);
        assert_eq!(2, call_count.get());
    }

    #[test]
    fn subscription_lifecycle() {
        let obs = ObservableValue::new(10);
        let call_count = Rc::new(Cell::new(0));

        {
            let counter = Rc::clone(&call_count);
            let _sub = obs
                .view()
                .add_observer(move |_| counter.set(counter.get() + 1));
            assert!(obs.view().has_observers());
            obs.set(20);
            assert_eq!(1, call_count.get());
        }

        // Subscription destroyed; further changes should not notify.
        assert!(!obs.view().has_observers());
        obs.set(30);
        assert_eq!(1, call_count.get());
    }

    #[test]
    fn non_equality_comparable_type() {
        #[derive(Debug)]
        struct NonComparable {
            x: i32,
        }

        let obs = ObservableValue::new(NonComparable { x: 1 });
        let call_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&call_count);
        let _sub = obs
            .view()
            .add_observer(move |_: &NonComparable| counter.set(counter.get() + 1));

        // Without `==`, a set always notifies.
        obs.set_always_notify(NonComparable { x: 1 });
        assert_eq!(1, call_count.get());
        assert_eq!(1, obs.get().x);
    }

    #[test]
    fn observable_value_view() {
        let obs = ObservableValue::new(10);
        let view = obs.view();
        assert_eq!(10, *view.get());
        assert_eq!(10, *view.value());

        let call_count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&call_count);
        let _sub = view.add_observer(move |_| counter.set(counter.get() + 1));

        obs.set(20);
        assert_eq!(1, call_count.get());
        assert_eq!(20, *view.get());
    }

    #[test]
    fn add_observer_member_function_with_arg() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let _sub = obs
            .view()
            .add_observer(move |value| for_callback.on_value_changed(*value));

        obs.set(20);
        assert_eq!(vec![20], receiver.values());
    }

    #[test]
    fn param_type_uses_the_value_for_scalars_and_a_reference_otherwise() {
        // The C++ test has static_asserts on `ParamType`. Rust always passes `&T`,
        // so only the observer of a string is checked here.
        let obs = ObservableValue::new("a".to_owned());
        let seen = Rc::new(RefCell::new(String::new()));
        let sink = Rc::clone(&seen);
        let _sub = obs
            .view()
            .add_observer(move |s: &String| *sink.borrow_mut() = s.clone());
        obs.set("b".to_owned());
        assert_eq!("b", *seen.borrow());
    }

    #[test]
    fn add_observer_member_function_no_arg() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let _sub = obs.view().add_observer(move |_| for_callback.on_notify());

        obs.set(20);
        assert_eq!(1, receiver.notify_count());
    }

    #[test]
    fn add_observer_and_notify_member_function_with_arg() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let _sub = obs
            .view()
            .add_observer_and_notify(move |value| for_callback.on_value_changed(*value));

        assert_eq!(vec![10], receiver.values());
        obs.set(20);
        assert_eq!(vec![10, 20], receiver.values());
    }

    #[test]
    fn add_observer_and_notify_member_function_no_arg() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let _sub = obs
            .view()
            .add_observer_and_notify(move |_| for_callback.on_notify());

        assert_eq!(1, receiver.notify_count());
        obs.set(20);
        assert_eq!(2, receiver.notify_count());
    }

    #[test]
    fn const_member_function_add_observer() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback_value) = shared_receiver();
        let for_callback_notify = Rc::clone(&receiver);
        let _sub_arg = obs
            .view()
            .add_observer(move |value| for_callback_value.on_value_changed(*value));
        let _sub_no_arg = obs
            .view()
            .add_observer(move |_| for_callback_notify.on_notify());

        obs.set(20);
        assert_eq!(vec![20], receiver.values());
        assert_eq!(1, receiver.notify_count());
    }

    #[test]
    fn const_member_function_add_observer_and_notify() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback_value) = shared_receiver();
        let for_callback_notify = Rc::clone(&receiver);
        let _sub_arg = obs
            .view()
            .add_observer_and_notify(move |value| for_callback_value.on_value_changed(*value));
        let _sub_no_arg = obs
            .view()
            .add_observer_and_notify(move |_| for_callback_notify.on_notify());

        assert_eq!(vec![10], receiver.values());
        assert_eq!(1, receiver.notify_count());
        obs.set(20);
        assert_eq!(vec![10, 20], receiver.values());
        assert_eq!(2, receiver.notify_count());
    }

    #[test]
    fn const_member_function_observe() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let _observed = obs.view().observe(move |_| for_callback.on_notify());

        assert_eq!(0, receiver.notify_count());
        obs.set(20);
        assert_eq!(1, receiver.notify_count());
    }

    #[test]
    fn observe_and_notify() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let _observed = obs
            .view()
            .observe_and_notify(move |_| for_callback.on_notify());

        assert_eq!(1, receiver.notify_count());
        obs.set(20);
        assert_eq!(2, receiver.notify_count());

        let (const_receiver, const_for_callback) = shared_receiver();
        let _const_observed = obs
            .view()
            .observe_and_notify(move |_| const_for_callback.on_notify());

        assert_eq!(1, const_receiver.notify_count());
        obs.set(30);
        assert_eq!(2, const_receiver.notify_count());
        assert_eq!(3, receiver.notify_count());
    }

    #[test]
    fn observed_value_basic_and_accessors() {
        #[derive(Debug, PartialEq)]
        struct Data {
            id: i32,
            text: String,
        }
        let obs = ObservableValue::new(Data {
            id: 1,
            text: "hello".to_owned(),
        });
        let (receiver, for_callback) = shared_receiver();
        let observed = ObservedValue::new(
            &obs.view(),
            obs.view().add_observer(move |_| for_callback.on_notify()),
        );

        assert_eq!(1, observed.get().id);
        assert_eq!("hello", observed.value().text);
        assert_eq!(1, observed.get().id);
        assert_eq!("hello", observed.get().text);

        obs.set(Data {
            id: 2,
            text: "world".to_owned(),
        });
        assert_eq!(1, receiver.notify_count());
        assert_eq!(2, observed.get().id);
        assert_eq!("world", observed.get().text);
    }

    #[test]
    fn observed_value_lifecycle_and_move() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();

        {
            let observed = obs.view().observe(move |_| for_callback.on_notify());
            assert!(obs.view().has_observers());
            obs.set(20);
            assert_eq!(1, receiver.notify_count());

            let moved = observed;
            obs.set(30);
            assert_eq!(2, receiver.notify_count());
            drop(moved);
        }

        assert!(!obs.view().has_observers());
        obs.set(40);
        assert_eq!(2, receiver.notify_count());
    }

    #[test]
    fn optional_observed_value_emplace() {
        let obs = ObservableValue::new(10);
        let (receiver, for_callback) = shared_receiver();
        let mut opt_observed: Option<ObservedValue<i32>> = None;

        assert!(opt_observed.is_none());
        assert!(!obs.view().has_observers());

        opt_observed = Some(obs.view().observe(move |_| for_callback.on_notify()));
        assert!(opt_observed.is_some());
        assert!(obs.view().has_observers());
        assert_eq!(
            10,
            *opt_observed.as_ref().map(|o| o.get()).unwrap_or_default()
        );

        obs.set(20);
        assert_eq!(1, receiver.notify_count());
        assert_eq!(
            20,
            *opt_observed.as_ref().map(|o| o.value()).unwrap_or_default()
        );

        drop(opt_observed.take());
        assert!(!obs.view().has_observers());
        obs.set(30);
        assert_eq!(1, receiver.notify_count());
    }

    #[test]
    fn equality_operators() {
        let a = ObservableValue::new(42);
        let b = ObservableValue::new(42);
        let c = ObservableValue::new(100);

        assert!(a.view() == b.view());
        assert!(a.view() != c.view());
        assert!(a.view() == 42);
        assert!(a.view() != 100);

        let (receiver, for_callback) = shared_receiver();
        let obs_a = a.view().observe(move |_| for_callback.on_notify());
        let obs_b = b.view().observe(|_| {});
        let obs_c = c.view().observe(|_| {});
        let _ = &receiver;

        assert!(obs_a == obs_b);
        assert!(obs_a != obs_c);
        assert!(obs_a == 42);
        assert!(obs_a != 100);
        assert!(42_i32 == obs_a);
        assert!(100_i32 != obs_a);

        assert!(obs_a == a.view());
        assert!(a.view() == obs_a);
        assert!(obs_a != c.view());
        assert!(c.view() != obs_a);
        assert!(42_i32 == a.view());
        assert!(100_i32 != a.view());
    }

    // The C++ compares in both orders, such as `EXPECT_EQ(42, a)`. Rust has no
    // reversed impl for a generic `T`, so the reversed forms are written here for
    // the types that the tests use.
    impl PartialEq<ObservableValueView<i32>> for i32 {
        fn eq(&self, other: &ObservableValueView<i32>) -> bool {
            *other.get() == *self
        }
    }

    impl PartialEq<ObservedValue<i32>> for i32 {
        fn eq(&self, other: &ObservedValue<i32>) -> bool {
            *other.get() == *self
        }
    }

    impl PartialEq<ObservableValueView<Option<i32>>> for i32 {
        fn eq(&self, other: &ObservableValueView<Option<i32>>) -> bool {
            *other.get() == Some(*self)
        }
    }

    impl PartialEq<ObservedValue<Option<i32>>> for i32 {
        fn eq(&self, other: &ObservedValue<Option<i32>>) -> bool {
            *other.get() == Some(*self)
        }
    }

    impl PartialEq<ObservableValueView<Option<i32>>> for Option<i32> {
        fn eq(&self, other: &ObservableValueView<Option<i32>>) -> bool {
            *self == *other.get()
        }
    }

    impl PartialEq<ObservedValue<Option<i32>>> for Option<i32> {
        fn eq(&self, other: &ObservedValue<Option<i32>>) -> bool {
            *self == *other.get()
        }
    }

    #[test]
    fn equality_with_optional_and_enum() {
        #[derive(Debug, Clone, Copy, PartialEq)]
        enum TestColor {
            Red,
            Blue,
        }

        let opt_a = ObservableValue::new(Some(42));
        let opt_none = ObservableValue::new(None::<i32>);
        let obs_opt_a = opt_a.view().observe(|_| {});
        let obs_opt_none = opt_none.view().observe(|_| {});

        assert!(opt_a.view() == Some(42));
        assert!(opt_a.view() != Some(99));
        assert!(opt_a.view() != None);
        assert!(opt_none.view() == None);
        assert!(opt_none.view() != Some(42));
        assert!(42_i32 == opt_a.view());
        assert!(None::<i32> == opt_none.view());

        assert!(obs_opt_a == Some(42));
        assert!(obs_opt_a != Some(99));
        assert!(obs_opt_a != None);
        assert!(obs_opt_none == None);
        assert!(obs_opt_none != Some(42));
        assert!(42_i32 == obs_opt_a);
        assert!(None::<i32> == obs_opt_none);

        let color = ObservableValue::new(TestColor::Red);
        let obs_color = color.view().observe(|_| {});

        assert!(color.view() == TestColor::Red);
        assert!(color.view() != TestColor::Blue);
        assert!(obs_color == TestColor::Red);
        assert!(obs_color != TestColor::Blue);
    }
}

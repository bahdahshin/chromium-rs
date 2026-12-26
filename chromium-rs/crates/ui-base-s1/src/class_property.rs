// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/class_property.{h,cc}`: properties attached to an object,
//! keyed by a static [`ClassProperty`] or [`OwnedClassProperty`].
//!
//! The C++ stores every property as an `int64_t` and keeps owned objects alive
//! through raw pointers and deallocators. Here:
//!
//! - A scalar property is a [`ClassProperty<T>`] where `T` implements
//!   [`PropertyCaster`]. The value is stored as an `i64`, as in C++. Values
//!   equal to the default are not stored.
//! - An owned property is an [`OwnedClassProperty<T>`]. The handler owns a
//!   `Box<T>`, which is dropped when the property is cleared or replaced, or when
//!   the handler is dropped. No deallocator is needed.
//! - Pointers that the caller owns (`ClassProperty<T*>` without ownership) would
//!   need unsafe code, so they are not supported. See the crate notes.
//!
//! Keys are the addresses of the static property definitions, as in C++.
//!
//! C++ runs `AfterPropertyChange` as a virtual method, and `GetParentHandler` as
//! a virtual method for cascading properties. Here a handler takes an optional
//! change hook with [`PropertyHandler::set_after_property_change`], and a
//! cascading lookup takes the way to the parent as an argument, with
//! [`PropertyHandler::get_property_with_parents`] and
//! [`PropertyHandler::get_owned_property_with_parents`].

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `ui::ClassProperty<T>` for a scalar `T`: the default value, the name, and
/// whether the property cascades to parent handlers.
#[derive(Debug)]
pub struct ClassProperty<T> {
    pub default_value: T,
    pub name: &'static str,
    pub cascading: bool,
}

impl<T> ClassProperty<T> {
    /// `DEFINE_UI_CLASS_PROPERTY_KEY`.
    pub const fn new(default_value: T, name: &'static str) -> Self {
        Self {
            default_value,
            name,
            cascading: false,
        }
    }

    /// `DEFINE_CASCADING_UI_CLASS_PROPERTY_KEY`.
    pub const fn new_cascading(default_value: T, name: &'static str) -> Self {
        Self {
            default_value,
            name,
            cascading: true,
        }
    }
}

/// `ui::ClassProperty<T*>` with ownership: the property owns a `T` on the heap.
#[derive(Debug)]
pub struct OwnedClassProperty<T> {
    pub name: &'static str,
    pub cascading: bool,
    _value: PhantomData<fn() -> T>,
}

impl<T> OwnedClassProperty<T> {
    /// `DEFINE_OWNED_UI_CLASS_PROPERTY_KEY`.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            cascading: false,
            _value: PhantomData,
        }
    }

    /// `DEFINE_CASCADING_OWNED_UI_CLASS_PROPERTY_KEY`.
    pub const fn new_cascading(name: &'static str) -> Self {
        Self {
            name,
            cascading: true,
            _value: PhantomData,
        }
    }
}

/// `ClassPropertyCaster<T>`: converts a scalar to and from the `i64` that is
/// stored. Conversions that do not round-trip are not allowed.
pub trait PropertyCaster: Copy {
    /// `ClassPropertyCaster::ToInt64`.
    fn to_int64(value: Self) -> i64;
    /// `ClassPropertyCaster::FromInt64`.
    fn from_int64(value: i64) -> Self;
}

impl PropertyCaster for bool {
    fn to_int64(value: Self) -> i64 {
        i64::from(value)
    }
    fn from_int64(value: i64) -> Self {
        value != 0
    }
}

impl PropertyCaster for i32 {
    fn to_int64(value: Self) -> i64 {
        i64::from(value)
    }
    fn from_int64(value: i64) -> Self {
        value as i32
    }
}

impl PropertyCaster for i64 {
    fn to_int64(value: Self) -> i64 {
        value
    }
    fn from_int64(value: i64) -> Self {
        value
    }
}

/// The other integer types. `ClassPropertyCaster<T>` in C++ covers every integer
/// that is at most 8 bytes wide. The conversions are the C++ `static_cast`s: a
/// value is widened to `int64_t` and narrowed back, which wraps.
macro_rules! integer_property_caster {
    ($($integer:ty),*) => {
        $(
            impl PropertyCaster for $integer {
                fn to_int64(value: Self) -> i64 {
                    value as i64
                }
                fn from_int64(value: i64) -> Self {
                    value as $integer
                }
            }
        )*
    };
}

integer_property_caster!(i8, i16, u8, u16, u32, u64);

impl PropertyCaster for f32 {
    /// The bits of the float, as a 32-bit integer.
    fn to_int64(value: Self) -> i64 {
        i64::from(value.to_bits() as i32)
    }
    fn from_int64(value: i64) -> Self {
        f32::from_bits((value as i32) as u32)
    }
}

impl PropertyCaster for TimeDelta {
    fn to_int64(value: Self) -> i64 {
        value.in_micros()
    }
    fn from_int64(value: i64) -> Self {
        TimeDelta::from_micros(value)
    }
}

impl PropertyCaster for TimeTicks {
    fn to_int64(value: Self) -> i64 {
        value.since_origin().in_micros()
    }
    fn from_int64(value: i64) -> Self {
        TimeTicks::from_origin(TimeDelta::from_micros(value))
    }
}

/// The key of a property: its address, which is unique for each static
/// definition.
fn key_of<K>(property: &K) -> usize {
    std::ptr::from_ref(property) as usize
}

/// The value that a key holds.
enum Slot {
    Scalar(i64),
    Owned(Box<dyn Any>),
}

/// `ui::PropertyHandler`: the properties of one object.
#[derive(Default)]
pub struct PropertyHandler {
    prop_map: BTreeMap<usize, Slot>,
    after_property_change: Option<Box<dyn FnMut(usize, i64)>>,
}

impl PropertyHandler {
    /// `PropertyHandler::PropertyHandler`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `PropertyHandler::AfterPropertyChange`, as a hook. It is called with the
    /// key and the old value after every change. For an owned property the old
    /// value is 0, because an owned value has no `int64` form.
    pub fn set_after_property_change(&mut self, hook: Option<Box<dyn FnMut(usize, i64)>>) {
        self.after_property_change = hook;
    }

    fn notify_changed(&mut self, key: usize, old_value: i64) {
        if let Some(hook) = self.after_property_change.as_mut() {
            hook(key, old_value);
        }
    }

    /// `PropertyHandler::SetPropertyInternal`. Stores `value`, or removes the
    /// property when `value` is the default. Returns the old value.
    pub fn set_property_internal(&mut self, key: usize, value: i64, default_value: i64) -> i64 {
        let old = match self.prop_map.get(&key) {
            Some(Slot::Scalar(old)) => *old,
            _ => default_value,
        };
        if value == default_value {
            self.prop_map.remove(&key);
        } else {
            self.prop_map.insert(key, Slot::Scalar(value));
        }
        self.notify_changed(key, old);
        old
    }

    /// `PropertyHandler::GetPropertyInternal`, for this handler only.
    pub fn get_property_internal(&self, key: usize, default_value: i64) -> i64 {
        self.scalar(key).unwrap_or(default_value)
    }

    fn scalar(&self, key: usize) -> Option<i64> {
        match self.prop_map.get(&key) {
            Some(Slot::Scalar(value)) => Some(*value),
            _ => None,
        }
    }

    /// `PropertyHandler::GetPropertyInternal` with `search_parent` set. The
    /// handler and then each parent that `parent_of` gives are searched in
    /// turn.
    pub fn get_property_internal_with_parents<'p>(
        &self,
        key: usize,
        default_value: i64,
        parent_of: &dyn Fn(&PropertyHandler) -> Option<&'p PropertyHandler>,
    ) -> i64 {
        let mut current: Option<&PropertyHandler> = Some(self);
        while let Some(handler) = current {
            if let Some(value) = handler.scalar(key) {
                return value;
            }
            current = parent_of(handler);
        }
        default_value
    }

    /// `PropertyHandler::SetProperty` for a scalar property. Returns `value`.
    pub fn set_property<T: PropertyCaster>(&mut self, property: &ClassProperty<T>, value: T) -> T {
        self.set_property_internal(
            key_of(property),
            T::to_int64(value),
            T::to_int64(property.default_value),
        );
        value
    }

    /// `PropertyHandler::SetProperty` for a value that converts to the property
    /// type.
    pub fn set_property_from<T: PropertyCaster, U: Into<T>>(
        &mut self,
        property: &ClassProperty<T>,
        value: U,
    ) -> T {
        self.set_property(property, value.into())
    }

    /// `PropertyHandler::GetProperty` for a scalar property. It searches only
    /// this handler. Use [`Self::get_property_with_parents`] for a cascading
    /// property that should search the parents.
    pub fn get_property<T: PropertyCaster>(&self, property: &ClassProperty<T>) -> T {
        T::from_int64(
            self.get_property_internal(key_of(property), T::to_int64(property.default_value)),
        )
    }

    /// `PropertyHandler::GetProperty` for a cascading property: a cascading
    /// property is looked up in the parents too, as `parent_of` gives them. A
    /// property that does not cascade is only looked up in this handler.
    /// `parent_of` is the C++ `GetParentHandler`.
    pub fn get_property_with_parents<'p, T: PropertyCaster>(
        &self,
        property: &ClassProperty<T>,
        parent_of: &dyn Fn(&PropertyHandler) -> Option<&'p PropertyHandler>,
    ) -> T {
        let key = key_of(property);
        let default = T::to_int64(property.default_value);
        let value = if property.cascading {
            self.get_property_internal_with_parents(key, default, parent_of)
        } else {
            self.get_property_internal(key, default)
        };
        T::from_int64(value)
    }

    /// `PropertyHandler::ClearProperty` for a scalar property: the default
    /// value is used again.
    pub fn clear_property<T: PropertyCaster>(&mut self, property: &ClassProperty<T>) {
        self.set_property(property, property.default_value);
    }

    /// `PropertyHandler::SetProperty` for an owned property. `None` removes the
    /// property. The old value is dropped. Returns the new value, if any.
    pub fn set_owned_property<T: Any>(
        &mut self,
        property: &OwnedClassProperty<T>,
        value: Option<Box<T>>,
    ) -> Option<&T> {
        let key = key_of(property);
        let previous = match value {
            Some(boxed) => self.prop_map.insert(key, Slot::Owned(boxed)),
            None => self.prop_map.remove(&key),
        };
        drop(previous);
        self.notify_changed(key, 0);
        self.get_owned_property(property)
    }

    /// `PropertyHandler::SetProperty` for an owned property, given a value. An
    /// existing value is assigned in place. Otherwise a new one is made. Returns
    /// the value that the property now holds.
    pub fn set_owned_property_value<T: Any>(
        &mut self,
        property: &OwnedClassProperty<T>,
        value: T,
    ) -> Option<&T> {
        let key = key_of(property);
        let unused = match self.prop_map.get_mut(&key) {
            Some(Slot::Owned(boxed)) => match boxed.as_mut().downcast_mut::<T>() {
                Some(existing) => {
                    *existing = value;
                    None
                }
                None => Some(value),
            },
            _ => Some(value),
        };
        match unused {
            None => self.notify_changed(key, 0),
            Some(value) => {
                self.set_owned_property(property, Some(Box::new(value)));
            }
        }
        self.get_owned_property(property)
    }

    /// `PropertyHandler::GetProperty` for an owned property, in this handler.
    pub fn get_owned_property<T: Any>(&self, property: &OwnedClassProperty<T>) -> Option<&T> {
        match self.prop_map.get(&key_of(property)) {
            Some(Slot::Owned(boxed)) => boxed.as_ref().downcast_ref::<T>(),
            _ => None,
        }
    }

    /// `PropertyHandler::GetProperty` for a cascading owned property. The
    /// handler and then the parents that `parent_of` gives are searched. A
    /// property that does not cascade is only searched in this handler.
    pub fn get_owned_property_with_parents<'a, T: Any>(
        &'a self,
        property: &OwnedClassProperty<T>,
        parent_of: &dyn Fn(&PropertyHandler) -> Option<&'a PropertyHandler>,
    ) -> Option<&'a T> {
        let mut current: Option<&'a PropertyHandler> = Some(self);
        while let Some(handler) = current {
            if let Some(found) = handler.get_owned_property(property) {
                return Some(found);
            }
            if !property.cascading {
                return None;
            }
            current = parent_of(handler);
        }
        None
    }

    /// `PropertyHandler::ClearProperty` for an owned property. The value is
    /// dropped.
    pub fn clear_owned_property<T: Any>(&mut self, property: &OwnedClassProperty<T>) {
        self.set_owned_property::<T>(property, None);
    }

    /// `PropertyHandler::AcquireAllPropertiesFrom`: takes every property of
    /// `other`, which is empty afterwards. A property with the same key is
    /// replaced, and the old value is dropped. Other properties are kept.
    pub fn acquire_all_properties_from(&mut self, other: &mut PropertyHandler) {
        for (key, slot) in std::mem::take(&mut other.prop_map) {
            self.prop_map.insert(key, slot);
        }
    }

    /// `PropertyHandler::GetAllPropertyKeys`: the keys of the properties that
    /// have a value that is not the default.
    pub fn get_all_property_keys(&self) -> BTreeSet<usize> {
        self.prop_map.keys().copied().collect()
    }

    /// `PropertyHandler::ClearProperties`: removes every property.
    pub fn clear_properties(&mut self) {
        self.prop_map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const DEFAULT_INT_VALUE: i32 = -2;
    const DEFAULT_FLOAT_VALUE: f32 = 3.0;

    static INT_KEY: ClassProperty<i32> = ClassProperty::new(DEFAULT_INT_VALUE, "IntKey");
    static FLOAT_KEY: ClassProperty<f32> = ClassProperty::new(DEFAULT_FLOAT_VALUE, "FloatKey");
    static TIME_TICKS_KEY: ClassProperty<TimeTicks> =
        ClassProperty::new(TimeTicks::from_origin(TimeDelta::ZERO), "TimeTicksKey");
    static OWNED_KEY: OwnedClassProperty<TestProperty> = OwnedClassProperty::new("OwnedKey");
    static ASSIGNABLE_KEY: OwnedClassProperty<AssignableTestProperty> =
        OwnedClassProperty::new("AssignableKey");
    static CASCADING_OWNED_KEY: OwnedClassProperty<TestCascadingProperty> =
        OwnedClassProperty::new_cascading("CascadingOwnedKey");

    /// Records its id in `log` when it is dropped, as the C++ `last_deleted`.
    struct TestProperty {
        id: usize,
        log: Rc<RefCell<Vec<usize>>>,
    }

    impl Drop for TestProperty {
        fn drop(&mut self) {
            self.log.borrow_mut().push(self.id);
        }
    }

    /// The handler of a parent object, by its address.
    struct TestCascadingProperty {
        handler_address: usize,
    }

    #[derive(Debug, PartialEq)]
    struct AssignableTestProperty {
        value: i32,
    }

    fn address_of(handler: &PropertyHandler) -> usize {
        std::ptr::from_ref(handler) as usize
    }

    #[test]
    fn property() {
        let mut h = PropertyHandler::new();
        // Non-existent properties give the default values.
        assert_eq!(DEFAULT_INT_VALUE, h.get_property(&INT_KEY));
        assert_eq!(DEFAULT_FLOAT_VALUE, h.get_property(&FLOAT_KEY));

        // A set value is returned again, even when it is the default.
        h.set_property(&INT_KEY, i32::MAX);
        assert_eq!(i32::MAX, h.get_property(&INT_KEY));
        h.set_property(&INT_KEY, DEFAULT_INT_VALUE);
        assert_eq!(DEFAULT_INT_VALUE, h.get_property(&INT_KEY));
        h.set_property(&INT_KEY, i32::MIN);
        assert_eq!(i32::MIN, h.get_property(&INT_KEY));

        h.set_property(&FLOAT_KEY, 2.5f32);
        assert_eq!(2.5f32, h.get_property(&FLOAT_KEY));
        h.set_property(&FLOAT_KEY, DEFAULT_FLOAT_VALUE);
        assert_eq!(DEFAULT_FLOAT_VALUE, h.get_property(&FLOAT_KEY));
        h.set_property(&FLOAT_KEY, -234.5678f32);
        assert_eq!(-234.5678f32, h.get_property(&FLOAT_KEY));

        // Clearing restores the default value.
        h.clear_property(&INT_KEY);
        assert_eq!(DEFAULT_INT_VALUE, h.get_property(&INT_KEY));
    }

    static U8_KEY: ClassProperty<u8> = ClassProperty::new(7, "U8Key");
    static U64_KEY: ClassProperty<u64> = ClassProperty::new(0, "U64Key");

    #[test]
    fn unsigned_and_small_integer_properties() {
        let mut h = PropertyHandler::new();
        assert_eq!(7, h.get_property(&U8_KEY));
        h.set_property(&U8_KEY, u8::MAX);
        assert_eq!(u8::MAX, h.get_property(&U8_KEY));
        h.set_property(&U8_KEY, 7);
        assert!(h.get_all_property_keys().is_empty());

        // The largest u64 is stored as -1 and read back unchanged.
        h.set_property(&U64_KEY, u64::MAX);
        assert_eq!(u64::MAX, h.get_property(&U64_KEY));
        assert_eq!(-1, <u64 as PropertyCaster>::to_int64(u64::MAX));
        h.clear_property(&U64_KEY);
        assert_eq!(0, h.get_property(&U64_KEY));
    }

    #[test]
    fn set_property_converts_its_argument() {
        let mut h = PropertyHandler::new();
        assert_eq!(7, h.set_property_from(&INT_KEY, 7u8));
        assert_eq!(7, h.get_property(&INT_KEY));
    }

    #[test]
    fn time_ticks_round_trip_and_default() {
        let mut h = PropertyHandler::new();
        assert!(h.get_property(&TIME_TICKS_KEY).is_null());
        let expected = TimeTicks::from_origin(TimeDelta::from_micros(1_234_567));
        h.set_property(&TIME_TICKS_KEY, expected);
        assert_eq!(expected, h.get_property(&TIME_TICKS_KEY));
        h.clear_property(&TIME_TICKS_KEY);
        assert!(h.get_property(&TIME_TICKS_KEY).is_null());
    }

    #[test]
    fn owned_property() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let make = |id| TestProperty {
            id,
            log: Rc::clone(&log),
        };
        {
            let mut h = PropertyHandler::new();
            assert!(h.get_owned_property(&OWNED_KEY).is_none());
            assert!(h
                .set_owned_property(&OWNED_KEY, Some(Box::new(make(1))))
                .is_some());
            assert_eq!(1, h.get_owned_property(&OWNED_KEY).map_or(0, |p| p.id));
            assert!(log.borrow().is_empty());

            h.set_owned_property(&OWNED_KEY, Some(Box::new(make(2))));
            assert_eq!(2, h.get_owned_property(&OWNED_KEY).map_or(0, |p| p.id));
            assert_eq!(vec![1], *log.borrow());

            h.clear_owned_property(&OWNED_KEY);
            assert!(h.get_owned_property(&OWNED_KEY).is_none());
            assert_eq!(vec![1, 2], *log.borrow());

            h.set_owned_property(&OWNED_KEY, Some(Box::new(make(3))));
            assert_eq!(vec![1, 2], *log.borrow());
        }
        // Dropping the handler drops the owned value.
        assert_eq!(vec![1, 2, 3], *log.borrow());
    }

    #[test]
    fn acquire_all_properties_from() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut src = PropertyHandler::new();
        src.set_owned_property(
            &OWNED_KEY,
            Some(Box::new(TestProperty {
                id: 10,
                log: Rc::clone(&log),
            })),
        );
        src.set_property(&INT_KEY, i32::MAX);
        assert!(src.get_owned_property(&OWNED_KEY).is_some());

        // The destination takes the owned property. Its own int is overwritten,
        // and its other keys stay.
        let mut dest = PropertyHandler::new();
        dest.set_property(&INT_KEY, i32::MIN);
        dest.set_property(&FLOAT_KEY, 1.5f32);
        dest.acquire_all_properties_from(&mut src);
        assert_eq!(10, dest.get_owned_property(&OWNED_KEY).map_or(0, |p| p.id));
        assert_eq!(i32::MAX, dest.get_property(&INT_KEY));
        assert_eq!(1.5f32, dest.get_property(&FLOAT_KEY));

        // `src` no longer has properties.
        assert!(src.get_all_property_keys().is_empty());
        assert!(src.get_owned_property(&OWNED_KEY).is_none());
        assert_eq!(DEFAULT_INT_VALUE, src.get_property(&INT_KEY));

        // Dropping `src` does not drop the owned property.
        drop(src);
        assert!(log.borrow().is_empty());
        drop(dest);
        assert_eq!(vec![10], *log.borrow());
    }

    #[test]
    fn assignable_property_reuses_its_value() {
        let mut h = PropertyHandler::new();
        assert!(h.get_owned_property(&ASSIGNABLE_KEY).is_none());

        // Assigning by value makes the value.
        h.set_owned_property_value(&ASSIGNABLE_KEY, AssignableTestProperty { value: 1 });
        assert_eq!(
            Some(1),
            h.get_owned_property(&ASSIGNABLE_KEY).map(|p| p.value)
        );

        // Assigning again updates the same value.
        let first = h
            .get_owned_property(&ASSIGNABLE_KEY)
            .map(std::ptr::from_ref);
        h.set_owned_property_value(&ASSIGNABLE_KEY, AssignableTestProperty { value: 2 });
        let second = h
            .get_owned_property(&ASSIGNABLE_KEY)
            .map(std::ptr::from_ref);
        assert_eq!(first, second);
        assert_eq!(
            Some(2),
            h.get_owned_property(&ASSIGNABLE_KEY).map(|p| p.value)
        );

        // Clearing removes it, and assigning again makes a new value.
        h.clear_owned_property(&ASSIGNABLE_KEY);
        assert!(h.get_owned_property(&ASSIGNABLE_KEY).is_none());
        h.set_owned_property_value(&ASSIGNABLE_KEY, AssignableTestProperty { value: 4 });
        assert_eq!(
            Some(4),
            h.get_owned_property(&ASSIGNABLE_KEY).map(|p| p.value)
        );
    }

    #[test]
    fn property_changed_event() {
        let events = Rc::new(Cell::new(0usize));
        let mut h = PropertyHandler::new();
        let counter = Rc::clone(&events);
        h.set_after_property_change(Some(Box::new(move |_key, _old| {
            counter.set(counter.get() + 1);
        })));

        h.set_property(&INT_KEY, 1);
        assert_eq!(1, events.get());
        h.set_property(&INT_KEY, 2);
        assert_eq!(2, events.get());
        h.clear_property(&INT_KEY);
        assert_eq!(3, events.get());

        h.set_owned_property_value(&ASSIGNABLE_KEY, AssignableTestProperty { value: 4 });
        assert_eq!(4, events.get());
        h.set_owned_property_value(&ASSIGNABLE_KEY, AssignableTestProperty { value: 5 });
        assert_eq!(5, events.get());
        h.set_owned_property(
            &ASSIGNABLE_KEY,
            Some(Box::new(AssignableTestProperty { value: 6 })),
        );
        assert_eq!(6, events.get());
    }

    static CASCADE_INT: ClassProperty<i32> = ClassProperty::new_cascading(-1, "CascadeInt");

    #[test]
    fn cascading_owned_property() {
        // The parent holds the cascading property.
        let mut parent = PropertyHandler::new();
        let parent_address = address_of(&parent);
        parent.set_owned_property(
            &CASCADING_OWNED_KEY,
            Some(Box::new(TestCascadingProperty {
                handler_address: parent_address,
            })),
        );
        let child = PropertyHandler::new();
        let parent_of = |_: &PropertyHandler| Some(&parent);
        // The child finds the parent's value.
        let found = child.get_owned_property_with_parents(&CASCADING_OWNED_KEY, &parent_of);
        assert_eq!(
            found.map(|value| value.handler_address),
            Some(parent_address)
        );
        // Without a parent link, the child has nothing.
        let no_parent = |_: &PropertyHandler| -> Option<&PropertyHandler> { None };
        assert!(child
            .get_owned_property_with_parents(&CASCADING_OWNED_KEY, &no_parent)
            .is_none());
    }

    #[test]
    fn cascading_scalar_property() {
        let mut parent = PropertyHandler::new();
        parent.set_property(&CASCADE_INT, 9);
        let mut child = PropertyHandler::new();
        let parent_of = |_: &PropertyHandler| Some(&parent);
        // The child finds the parent's value, because the property cascades.
        assert_eq!(9, child.get_property_with_parents(&CASCADE_INT, &parent_of));
        // A value in the child wins over the parent's.
        child.set_property(&CASCADE_INT, 3);
        assert_eq!(3, child.get_property_with_parents(&CASCADE_INT, &parent_of));
        // A property that does not cascade is not searched in the parent.
        assert_eq!(
            DEFAULT_INT_VALUE,
            child.get_property_with_parents(&INT_KEY, &parent_of)
        );
    }
}

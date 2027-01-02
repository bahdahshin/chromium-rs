// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_attributes.{h,cc}`.
//!
//! `AXAttributes` keeps a value for each attribute id of an enum. The C++
//! template takes a `Traits` class that says what `Get` returns: the value
//! itself for numbers and booleans, a reference for strings, and a span for
//! lists. Here the traits are the `AttributeTraits` trait, and `Return` is a
//! generic associated type that says which of these `Get` returns.

use std::collections::btree_map;
use std::collections::BTreeMap;
use std::marker::PhantomData;

use chromium_mojom::ui::accessibility::ax_enums::{
    BoolAttribute, FloatAttribute, IntAttribute, IntListAttribute, StringAttribute,
    StringListAttribute,
};

/// The `Traits` parameter of `AXAttributes`.
pub trait AttributeTraits {
    /// The stored type, `ValueType` in C++.
    type Value: Clone + PartialEq;
    /// What `Get` returns, `ReturnType` in C++.
    type Return<'a>
    where
        Self: 'a;

    /// `GetDefault()`: the value of an attribute that is not set.
    fn get_default<'a>() -> Self::Return<'a>
    where
        Self: 'a;

    /// Gives the stored value as `Return`. Never copies strings or lists.
    fn as_return(value: &Self::Value) -> Self::Return<'_>;
}

/// The default value of a number or a boolean, `Value()` in C++.
pub trait FundamentalDefault: Copy + PartialEq {
    /// The value that `Value()` gives.
    const DEFAULT: Self;
}

impl FundamentalDefault for i32 {
    const DEFAULT: i32 = 0;
}

impl FundamentalDefault for f32 {
    const DEFAULT: f32 = 0.0;
}

impl FundamentalDefault for bool {
    const DEFAULT: bool = false;
}

/// `FundamentalAttributeTraits<Value, Default>`: `Get` returns the value.
pub struct FundamentalAttributeTraits<V>(PhantomData<V>);

impl<V: FundamentalDefault> AttributeTraits for FundamentalAttributeTraits<V> {
    type Value = V;
    type Return<'a>
        = V
    where
        Self: 'a;

    fn get_default<'a>() -> V
    where
        Self: 'a,
    {
        V::DEFAULT
    }

    fn as_return(value: &V) -> V {
        *value
    }
}

/// `ObjectAttributeTraits<std::string>`: `Get` returns a reference to the
/// string, and the default is the empty string.
pub struct StringAttributeTraits;

impl AttributeTraits for StringAttributeTraits {
    type Value = String;
    type Return<'a>
        = &'a str
    where
        Self: 'a;

    fn get_default<'a>() -> &'a str
    where
        Self: 'a,
    {
        ""
    }

    fn as_return(value: &String) -> &str {
        value.as_str()
    }
}

/// `ListAttributeTraits<T>`: the value is a vector, `Get` returns a span of
/// it, and the default is the empty span.
pub struct ListAttributeTraits<T>(PhantomData<T>);

impl<T: Clone + PartialEq> AttributeTraits for ListAttributeTraits<T> {
    type Value = Vec<T>;
    type Return<'a>
        = &'a [T]
    where
        Self: 'a;

    fn get_default<'a>() -> &'a [T]
    where
        Self: 'a,
    {
        &[]
    }

    fn as_return(value: &Vec<T>) -> &[T] {
        value.as_slice()
    }
}

/// `AXAttributes<Identifier, Traits>`. Attributes are kept in key order, as
/// `base::flat_map` keeps them.
pub struct AXAttributes<I, T: AttributeTraits> {
    attributes: BTreeMap<I, T::Value>,
}

impl<I: Copy + Ord, T: AttributeTraits> AXAttributes<I, T> {
    /// An empty set of attributes.
    pub fn new() -> Self {
        Self {
            attributes: BTreeMap::new(),
        }
    }

    /// `Has(id)`.
    pub fn has(&self, id: I) -> bool {
        self.attributes.contains_key(&id)
    }

    /// `Get(id)`: the value, or the default if the attribute is not set.
    pub fn get(&self, id: I) -> T::Return<'_> {
        match self.attributes.get(&id) {
            Some(value) => T::as_return(value),
            None => T::get_default(),
        }
    }

    /// `Set(id, value)`: adds the attribute, or replaces its value.
    pub fn set(&mut self, id: I, value: T::Value) {
        self.attributes.insert(id, value);
    }

    /// `Remove(id)`.
    pub fn remove(&mut self, id: I) {
        self.attributes.remove(&id);
    }

    /// `size()`: the number of attributes that are set.
    pub fn size(&self) -> usize {
        self.attributes.len()
    }

    /// `begin()` and `end()`, in key order.
    pub fn iter(&self) -> btree_map::Iter<'_, I, T::Value> {
        self.attributes.iter()
    }

    /// The mutable `begin()` and `end()`: the values can be changed in place.
    pub fn iter_mut(&mut self) -> btree_map::IterMut<'_, I, T::Value> {
        self.attributes.iter_mut()
    }

    /// `clear()`.
    pub fn clear(&mut self) {
        self.attributes.clear();
    }

    /// `container()`: the underlying map.
    pub fn container(&self) -> &BTreeMap<I, T::Value> {
        &self.attributes
    }

    /// The mutable `container()`.
    pub fn container_mut(&mut self) -> &mut BTreeMap<I, T::Value> {
        &mut self.attributes
    }
}

impl<I: Copy + Ord, T: AttributeTraits> Default for AXAttributes<I, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I: Copy + Ord, T: AttributeTraits> Clone for AXAttributes<I, T> {
    fn clone(&self) -> Self {
        Self {
            attributes: self.attributes.clone(),
        }
    }
}

impl<I: Copy + Ord, T: AttributeTraits> PartialEq for AXAttributes<I, T> {
    /// `operator==`: the same attributes with the same values.
    fn eq(&self, other: &Self) -> bool {
        self.attributes == other.attributes
    }
}

/// `AXIntAttributes`.
pub type AXIntAttributes = AXAttributes<IntAttribute, FundamentalAttributeTraits<i32>>;
/// `AXStringAttributes`.
pub type AXStringAttributes = AXAttributes<StringAttribute, StringAttributeTraits>;
/// `AXFloatAttributes`.
pub type AXFloatAttributes = AXAttributes<FloatAttribute, FundamentalAttributeTraits<f32>>;
/// `AXBoolAttributes`.
pub type AXBoolAttributes = AXAttributes<BoolAttribute, FundamentalAttributeTraits<bool>>;
/// `AXIntListAttributes`.
pub type AXIntListAttributes = AXAttributes<IntListAttribute, ListAttributeTraits<i32>>;
/// `AXStringListAttributes`.
pub type AXStringListAttributes = AXAttributes<StringListAttribute, ListAttributeTraits<String>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absence_is_zero_for_int() {
        assert_eq!(
            AXIntAttributes::new().get(IntAttribute::kDefaultActionVerb),
            0
        );
    }

    #[test]
    fn absence_is_zero_for_float() {
        assert_eq!(
            AXFloatAttributes::new().get(FloatAttribute::kValueForRange),
            0.0f32
        );
    }

    #[test]
    fn absence_is_false_for_bool() {
        assert!(!AXBoolAttributes::new().get(BoolAttribute::kBusy));
    }

    #[test]
    fn absence_is_empty_string() {
        assert_eq!(
            AXStringAttributes::new().get(StringAttribute::kAccessKey),
            ""
        );
    }

    #[test]
    fn absence_is_empty_string_list() {
        assert!(AXStringListAttributes::new()
            .get(StringListAttribute::kAriaNotificationAnnouncements)
            .is_empty());
    }

    #[test]
    fn absence_is_empty_int_list() {
        assert!(AXIntListAttributes::new()
            .get(IntListAttribute::kIndirectChildIds)
            .is_empty());
    }

    #[test]
    fn fundamental_set_get_remove() {
        let mut a = AXIntAttributes::new();
        assert_eq!(a.size(), 0);
        assert!(!a.has(IntAttribute::kDefaultActionVerb));

        a.set(IntAttribute::kDefaultActionVerb, 5);
        assert_eq!(a.size(), 1);
        assert!(a.has(IntAttribute::kDefaultActionVerb));
        assert_eq!(a.get(IntAttribute::kDefaultActionVerb), 5);

        a.set(IntAttribute::kDefaultActionVerb, 6);
        assert_eq!(a.size(), 1);
        assert_eq!(a.get(IntAttribute::kDefaultActionVerb), 6);

        a.remove(IntAttribute::kDefaultActionVerb);
        assert_eq!(a.size(), 0);
        assert!(!a.has(IntAttribute::kDefaultActionVerb));
    }

    #[test]
    fn object_set_get_remove() {
        let mut a = AXStringAttributes::new();
        assert_eq!(a.size(), 0);
        assert!(!a.has(StringAttribute::kAccessKey));

        a.set(StringAttribute::kAccessKey, "hi".to_string());
        assert_eq!(a.size(), 1);
        assert!(a.has(StringAttribute::kAccessKey));
        assert_eq!(a.get(StringAttribute::kAccessKey), "hi");

        // Get returns a reference to the stored string, not a copy.
        let r1 = a.get(StringAttribute::kAccessKey);
        let r2 = a.get(StringAttribute::kAccessKey);
        assert!(std::ptr::eq(r1.as_ptr(), r2.as_ptr()));

        a.set(StringAttribute::kAccessKey, "there".to_string());
        assert_eq!(a.size(), 1);
        assert_eq!(a.get(StringAttribute::kAccessKey), "there");

        a.remove(StringAttribute::kAccessKey);
        assert_eq!(a.size(), 0);
        assert!(!a.has(StringAttribute::kAccessKey));
    }

    #[test]
    fn list_set_get_remove() {
        let mut a = AXStringListAttributes::new();
        assert_eq!(a.size(), 0);
        assert!(!a.has(StringListAttribute::kAriaNotificationAnnouncements));
        assert!(a
            .get(StringListAttribute::kAriaNotificationAnnouncements)
            .is_empty());

        a.set(
            StringListAttribute::kAriaNotificationAnnouncements,
            vec!["hi".to_string()],
        );
        assert_eq!(a.size(), 1);
        assert!(a.has(StringListAttribute::kAriaNotificationAnnouncements));
        assert_eq!(
            a.get(StringListAttribute::kAriaNotificationAnnouncements),
            &["hi".to_string()][..]
        );

        // Get returns a span over the stored vector, not a copy.
        let s1 = a.get(StringListAttribute::kAriaNotificationAnnouncements);
        let s2 = a.get(StringListAttribute::kAriaNotificationAnnouncements);
        assert!(std::ptr::eq(s1.as_ptr(), s2.as_ptr()));

        a.set(
            StringListAttribute::kAriaNotificationAnnouncements,
            vec!["there".to_string()],
        );
        assert_eq!(a.size(), 1);
        assert_eq!(
            a.get(StringListAttribute::kAriaNotificationAnnouncements),
            &["there".to_string()][..]
        );

        a.remove(StringListAttribute::kAriaNotificationAnnouncements);
        assert_eq!(a.size(), 0);
        assert!(!a.has(StringListAttribute::kAriaNotificationAnnouncements));
    }
}

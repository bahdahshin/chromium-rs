// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/declarative/deduping_factory.h`.
//!
//! A factory that keeps the last few objects of each instance type and hands
//! out an existing one when a new one compares equal to it. The C++ template
//! is `DedupingFactory<BaseClassT, ValueT>`. Here `B` is the base type (it may
//! be a trait object), `V` is the value type, and `B: Equals<B>` stands for the
//! `Equals` method that `BaseClassT` has to provide.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

/// The `Equals` method that the base class of a [`DedupingFactory`] provides.
/// `self` is the cached prototype and `other` is the new object.
pub trait Equals<B: ?Sized> {
    fn equals(&self, other: &B) -> bool;
}

/// `FactoryMethod`: creates one instance. On failure it returns `None`, sets
/// `error` to a message or sets `bad_message`.
pub type FactoryMethod<B, V> = fn(&str, V, &mut String, &mut bool) -> Option<Rc<B>>;

/// `DedupingFactory::Parameterized`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameterized {
    /// Two instantiated objects may be different and equality decides whether
    /// one can be recycled.
    IsParameterized,
    /// All created instances are the same, so a single one is enough.
    IsNotParameterized,
}

/// Caches the last `max_number_prototypes` objects of each instance type.
pub struct DedupingFactory<B: ?Sized, V> {
    max_number_prototypes: usize,
    // Most recently used objects are at the back.
    prototypes: BTreeMap<String, VecDeque<Rc<B>>>,
    factory_methods: BTreeMap<String, FactoryMethod<B, V>>,
    parameterized_types: BTreeSet<String>,
}

impl<B: ?Sized + Equals<B>, V: Copy> DedupingFactory<B, V> {
    /// Creates a factory whose cache holds `max_number_prototypes` objects per
    /// instance type.
    pub fn new(max_number_prototypes: usize) -> Self {
        Self {
            max_number_prototypes,
            prototypes: BTreeMap::new(),
            factory_methods: BTreeMap::new(),
            parameterized_types: BTreeSet::new(),
        }
    }

    /// Registers the factory method of `instance_type`. The C++ checks with
    /// DCHECK that the type is new; here a second registration replaces the
    /// first one.
    pub fn register_factory_method(
        &mut self,
        instance_type: &str,
        parameterized: Parameterized,
        factory_method: FactoryMethod<B, V>,
    ) {
        debug_assert!(!self.factory_methods.contains_key(instance_type));
        self.factory_methods
            .insert(instance_type.to_string(), factory_method);
        if parameterized == Parameterized::IsParameterized {
            self.parameterized_types.insert(instance_type.to_string());
        }
    }

    /// Returns an object of `instance_type` for `value`. Returns `None` and
    /// sets `error` or `bad_message` on failure.
    pub fn instantiate(
        &mut self,
        instance_type: &str,
        value: V,
        error: &mut String,
        bad_message: &mut bool,
    ) -> Option<Rc<B>> {
        let Some(&factory_method) = self.factory_methods.get(instance_type) else {
            *error = format!("Invalid instance type {instance_type}");
            *bad_message = true;
            return None;
        };
        let prototypes = self
            .prototypes
            .entry(instance_type.to_string())
            .or_default();

        // Objects that are not parameterized: only a single instance may ever
        // exist.
        if !self.parameterized_types.contains(instance_type) {
            if prototypes.is_empty() {
                let new_object = factory_method(instance_type, value, error, bad_message);
                let new_object = match new_object {
                    Some(object) if error.is_empty() && !*bad_message => object,
                    _ => return None,
                };
                prototypes.push_back(new_object);
            }
            return prototypes.front().cloned();
        }

        // Parameterized objects.
        let new_object = factory_method(instance_type, value, error, bad_message);
        let new_object = match new_object {
            Some(object) if error.is_empty() && !*bad_message => object,
            _ => return None,
        };
        let found = prototypes
            .iter()
            .position(|old| old.equals(new_object.as_ref()));
        if let Some(index) = found {
            // Move the old object to the end so that it is discarded last.
            let old_object = prototypes.remove(index)?;
            prototypes.push_back(Rc::clone(&old_object));
            return Some(old_object);
        }
        if prototypes.len() >= self.max_number_prototypes {
            prototypes.pop_front();
        }
        prototypes.push_back(Rc::clone(&new_object));
        Some(new_object)
    }

    /// Drops all cached prototypes. The registered factory methods stay.
    pub fn clear_prototypes(&mut self) {
        self.prototypes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, Value};
    use std::any::Any;

    const TYPE_NAME: &str = "Foo";
    const TYPE_NAME2: &str = "Foo2";

    // The type is introduced so that derived classes can be compared even
    // though `equals` takes the base type.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        Foo,
    }

    // This serves as an example of how to use the DedupingFactory.
    trait BaseClass {
        fn kind(&self) -> Kind;
        fn as_any(&self) -> &dyn Any;
    }

    impl Equals<dyn BaseClass> for dyn BaseClass {
        fn equals(&self, other: &dyn BaseClass) -> bool {
            self.kind() == other.kind()
                && match (
                    self.as_any().downcast_ref::<Foo>(),
                    other.as_any().downcast_ref::<Foo>(),
                ) {
                    (Some(a), Some(b)) => a.parameter == b.parameter,
                    _ => false,
                }
        }
    }

    // Immutable, like the C++ class.
    #[derive(Debug)]
    struct Foo {
        parameter: i32,
    }

    impl BaseClass for Foo {
        fn kind(&self) -> Kind {
            Kind::Foo
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    fn create_foo(
        _instance_type: &str,
        value: &Dict,
        error: &mut String,
        bad_message: &mut bool,
    ) -> Option<Rc<dyn BaseClass>> {
        let Some(Value::Int(parameter)) = value.get("parameter") else {
            *error = "No parameter".to_string();
            *bad_message = true;
            return None;
        };
        let object: Rc<dyn BaseClass> = Rc::new(Foo {
            parameter: *parameter,
        });
        Some(object)
    }

    fn dict_with_parameter(parameter: i32) -> Dict {
        let mut dict = Dict::new();
        dict.insert("parameter".to_string(), Value::Int(parameter));
        dict
    }

    fn parameter_of(object: &Rc<dyn BaseClass>) -> i32 {
        object
            .as_any()
            .downcast_ref::<Foo>()
            .map(|foo| foo.parameter)
            .unwrap_or(-1)
    }

    type FactoryT<'a> = DedupingFactory<dyn BaseClass, &'a Dict>;

    #[test]
    fn instantiation_parameterized() {
        let mut factory = FactoryT::new(2);
        factory.register_factory_method(TYPE_NAME, Parameterized::IsParameterized, create_foo);
        let d1 = dict_with_parameter(1);
        let d2 = dict_with_parameter(2);
        let d3 = dict_with_parameter(3);
        let mut error = String::new();
        let mut bad_message = false;
        // Fill the factory with two different objects.
        let c1 = factory.instantiate(TYPE_NAME, &d1, &mut error, &mut bad_message);
        let c2 = factory.instantiate(TYPE_NAME, &d2, &mut error, &mut bad_message);
        let c1 = c1.expect("c1");
        let c2 = c2.expect("c2");
        assert_eq!(1, parameter_of(&c1));
        assert_eq!(2, parameter_of(&c2));
        // This one overflows the cache, which now contains [2, 3].
        let c3 = factory.instantiate(TYPE_NAME, &d3, &mut error, &mut bad_message);
        let c3 = c3.expect("c3");
        assert_eq!(3, parameter_of(&c3));
        // Reusing 2 gives the same instance as c2.
        let c2_b = factory.instantiate(TYPE_NAME, &d2, &mut error, &mut bad_message);
        let c2_b = c2_b.expect("c2_b");
        assert_eq!(2, parameter_of(&c2_b));
        assert!(Rc::ptr_eq(&c2, &c2_b));
        // Reusing 2 moved it to the end, so the cache is now [3, 2] and 3 is
        // discarded before 2. This discards 3, so the cache becomes [2, 1].
        let c1_b = factory.instantiate(TYPE_NAME, &d1, &mut error, &mut bad_message);
        assert!(c1_b.is_some());
        let c2_c = factory.instantiate(TYPE_NAME, &d2, &mut error, &mut bad_message);
        let c2_c = c2_c.expect("c2_c");
        assert_eq!(2, parameter_of(&c2_c));
        assert!(Rc::ptr_eq(&c2, &c2_c));
        assert!(error.is_empty());
        assert!(!bad_message);
    }

    #[test]
    fn instantiation_non_parameterized() {
        let mut factory = FactoryT::new(2);
        factory.register_factory_method(TYPE_NAME, Parameterized::IsNotParameterized, create_foo);
        let d1 = dict_with_parameter(1);
        let d2 = dict_with_parameter(2);
        let mut error = String::new();
        let mut bad_message = false;
        // Two different dictionaries give the same instance, because the type
        // is declared not to be parameterized.
        let c1 = factory
            .instantiate(TYPE_NAME, &d1, &mut error, &mut bad_message)
            .expect("c1");
        let c2 = factory
            .instantiate(TYPE_NAME, &d2, &mut error, &mut bad_message)
            .expect("c2");
        assert_eq!(1, parameter_of(&c1));
        assert_eq!(1, parameter_of(&c2));
        assert!(Rc::ptr_eq(&c1, &c2));
    }

    #[test]
    fn type_names() {
        let mut factory = FactoryT::new(2);
        factory.register_factory_method(TYPE_NAME, Parameterized::IsParameterized, create_foo);
        factory.register_factory_method(TYPE_NAME2, Parameterized::IsParameterized, create_foo);
        let d1 = dict_with_parameter(1);
        let mut error = String::new();
        let mut bad_message = false;
        let c1_a = factory
            .instantiate(TYPE_NAME, &d1, &mut error, &mut bad_message)
            .expect("c1_a");
        let c1_b = factory
            .instantiate(TYPE_NAME2, &d1, &mut error, &mut bad_message)
            .expect("c1_b");
        assert!(!Rc::ptr_eq(&c1_a, &c1_b));
    }

    #[test]
    fn clear() {
        let mut factory = FactoryT::new(2);
        factory.register_factory_method(TYPE_NAME, Parameterized::IsParameterized, create_foo);
        let d1 = dict_with_parameter(1);
        let mut error = String::new();
        let mut bad_message = false;
        let c1_a = factory
            .instantiate(TYPE_NAME, &d1, &mut error, &mut bad_message)
            .expect("c1_a");
        factory.clear_prototypes();
        let c1_b = factory
            .instantiate(TYPE_NAME, &d1, &mut error, &mut bad_message)
            .expect("c1_b");
        assert!(!Rc::ptr_eq(&c1_a, &c1_b));
    }

    #[test]
    fn unknown_type_is_a_bad_message() {
        let mut factory = FactoryT::new(2);
        let d1 = dict_with_parameter(1);
        let mut error = String::new();
        let mut bad_message = false;
        let result = factory.instantiate("Bar", &d1, &mut error, &mut bad_message);
        assert!(result.is_none());
        assert_eq!("Invalid instance type Bar", error);
        assert!(bad_message);
    }
}

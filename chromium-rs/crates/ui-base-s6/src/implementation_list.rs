// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ImplementationList`: an ordered list of implementation-specific
//! singletons that all derive from one base class. Port of
//! `ui/base/interaction/implementation_list.h`.
//!
//! The C++ base class is a `SafeCastable` and the list owns its instances
//! through `std::unique_ptr<BaseClass>`. Here the base class is a trait
//! object type `B` (for example `dyn MyBase`), which must be
//! [`SafeCastable`]. Each registered class implements [`Implementation`] for
//! `B` once, to convert a `Box` of itself into a `Box<B>`.
//!
//! The C++ `MaybeRegister` returns a mutable pointer to the new instance. Here
//! it returns a shared reference, because the list hands out only shared
//! references through [`ImplementationList::get_implementation`].

use std::ops::{Index, IndexMut};

use ui_base_s3::safe_castable::{SafeCastTarget, SafeCastable, SafeCastableExt};

/// A class that can be registered in an [`ImplementationList`] of base `B`.
/// Implement it for each class that the list holds.
pub trait Implementation<B: ?Sized>: SafeCastTarget + Sized {
    /// Converts the boxed instance into a boxed base object.
    fn into_base(self: Box<Self>) -> Box<B>;
}

/// An ordered list of instances of `B`, which is a [`SafeCastable`] base
/// class (often a trait object).
pub struct ImplementationList<B: SafeCastable + ?Sized> {
    instances: Vec<Box<B>>,
}

impl<B: SafeCastable + ?Sized> Default for ImplementationList<B> {
    fn default() -> Self {
        Self::new()
    }
}

impl<B: SafeCastable + ?Sized> ImplementationList<B> {
    /// Makes an empty list.
    pub fn new() -> Self {
        Self {
            instances: Vec::new(),
        }
    }

    /// The number of instances in the list.
    pub fn size(&self) -> usize {
        self.instances.len()
    }

    /// Returns true if the list has no instances.
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Iterates from the first instance to the last.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &B> + ExactSizeIterator {
        self.instances.iter().map(|instance| &**instance)
    }

    /// Iterates mutably from the first instance to the last.
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut B> + ExactSizeIterator {
        self.instances.iter_mut().map(|instance| &mut **instance)
    }

    /// Adds an instance of `D` if no instance of `D` is present yet.
    ///
    /// Returns a reference to the new instance if it was added, or `None` if
    /// an instance of `D` (or of a subclass of `D`) is already present. Use
    /// [`Self::get_implementation`] to retrieve the existing one.
    pub fn maybe_register<D>(&mut self, value: D) -> Option<&D>
    where
        D: Implementation<B>,
    {
        if self.get_implementation::<D>().is_some() {
            return None;
        }
        let boxed: Box<D> = Box::new(value);
        self.instances.push(boxed.into_base());
        // The new instance is the last one once it is pushed.
        let last = self.instances.last()?;
        (**last).as_a::<D>()
    }

    /// Returns the instance of `D` if one is registered. Uses the class
    /// hierarchy of [`SafeCastable`] to find it.
    pub fn get_implementation<D>(&self) -> Option<&D>
    where
        D: SafeCastTarget,
    {
        self.instances
            .iter()
            .find_map(|instance| (**instance).as_a::<D>())
    }
}

impl<B: SafeCastable + ?Sized> Index<usize> for ImplementationList<B> {
    type Output = B;

    /// Returns the instance at `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not less than [`ImplementationList::size`].
    fn index(&self, index: usize) -> &B {
        &self.instances[index]
    }
}

impl<B: SafeCastable + ?Sized> IndexMut<usize> for ImplementationList<B> {
    /// Returns the instance at `index`, mutably.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not less than [`ImplementationList::size`].
    fn index_mut(&mut self, index: usize) -> &mut B {
        &mut self.instances[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_base_s3::{safe_castable_class, safe_castable_subclass};

    trait SingletonBase: SafeCastable {}

    struct SingletonImpl1;
    safe_castable_class!(SingletonImpl1);
    impl SingletonBase for SingletonImpl1 {}
    impl Implementation<dyn SingletonBase> for SingletonImpl1 {
        fn into_base(self: Box<Self>) -> Box<dyn SingletonBase> {
            self
        }
    }

    struct SingletonImpl2;
    safe_castable_class!(SingletonImpl2);
    impl SingletonBase for SingletonImpl2 {}
    impl Implementation<dyn SingletonBase> for SingletonImpl2 {
        fn into_base(self: Box<Self>) -> Box<dyn SingletonBase> {
            self
        }
    }

    struct SubClassImpl1 {
        base: SingletonImpl1,
    }
    safe_castable_subclass!(SubClassImpl1, base);
    impl SingletonBase for SubClassImpl1 {}
    impl Implementation<dyn SingletonBase> for SubClassImpl1 {
        fn into_base(self: Box<Self>) -> Box<dyn SingletonBase> {
            self
        }
    }

    struct SubClassImpl2 {
        base: SingletonImpl1,
    }
    safe_castable_subclass!(SubClassImpl2, base);
    impl SingletonBase for SubClassImpl2 {}
    impl Implementation<dyn SingletonBase> for SubClassImpl2 {
        fn into_base(self: Box<Self>) -> Box<dyn SingletonBase> {
            self
        }
    }

    struct SubClassImpl3 {
        base: SingletonImpl2,
    }
    safe_castable_subclass!(SubClassImpl3, base);
    impl SingletonBase for SubClassImpl3 {}
    impl Implementation<dyn SingletonBase> for SubClassImpl3 {
        fn into_base(self: Box<Self>) -> Box<dyn SingletonBase> {
            self
        }
    }

    struct SubSubClass {
        base: SubClassImpl1,
    }
    safe_castable_subclass!(SubSubClass, base);
    impl SingletonBase for SubSubClass {}

    #[test]
    fn maybe_register() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        assert_eq!(0, registration_list.size());
        assert!(registration_list.maybe_register(SingletonImpl1).is_some());
        assert_eq!(1, registration_list.size());
        assert!(registration_list[0].is_a::<SingletonImpl1>());
    }

    #[test]
    fn maybe_register_twice() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        let first = registration_list.maybe_register(SingletonImpl1).is_some();
        let second = registration_list.maybe_register(SingletonImpl1).is_some();
        assert_eq!(1, registration_list.size());
        assert!(first);
        assert!(!second);
        assert!(registration_list[0].is_a::<SingletonImpl1>());
    }

    #[test]
    fn register_subclass_then_superclass() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        let first = registration_list
            .maybe_register(SubClassImpl1 {
                base: SingletonImpl1,
            })
            .is_some();
        let second = registration_list.maybe_register(SingletonImpl1).is_some();
        assert_eq!(1, registration_list.size());
        assert!(first);
        assert!(!second);
        assert!(registration_list[0].is_a::<SingletonImpl1>());
        assert!(registration_list[0].is_a::<SubClassImpl1>());
    }

    #[test]
    fn maybe_register_two_different() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        let first = registration_list.maybe_register(SingletonImpl1).is_some();
        let second = registration_list.maybe_register(SingletonImpl2).is_some();
        assert!(first);
        assert!(second);
        assert_eq!(2, registration_list.size());
        assert!(registration_list[0].is_a::<SingletonImpl1>());
        assert!(registration_list[1].is_a::<SingletonImpl2>());
    }

    #[test]
    fn iterator() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        assert_eq!(0, registration_list.size());
        registration_list.maybe_register(SingletonImpl1);
        registration_list.maybe_register(SingletonImpl2);
        let mut it = registration_list.iter();
        assert!(it.next().is_some_and(|i| i.is_a::<SingletonImpl1>()));
        assert!(it.next().is_some_and(|i| i.is_a::<SingletonImpl2>()));
        assert!(it.next().is_none());
        let mut back = registration_list.iter().rev();
        assert!(back.next().is_some_and(|i| i.is_a::<SingletonImpl2>()));
        assert!(back.next().is_some_and(|i| i.is_a::<SingletonImpl1>()));
        assert!(back.next().is_none());
    }

    #[test]
    fn get_implementation() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        let first = registration_list.maybe_register(SingletonImpl1).is_some();
        let second = registration_list.maybe_register(SingletonImpl2).is_some();
        assert!(first);
        assert!(second);
        assert!(registration_list
            .get_implementation::<SingletonImpl1>()
            .is_some());
        assert!(registration_list
            .get_implementation::<SingletonImpl2>()
            .is_some());
        assert!(registration_list
            .get_implementation::<SubSubClass>()
            .is_none());
    }

    #[test]
    fn subclasses_of_the_other_base_class_are_found() {
        let mut registration_list = ImplementationList::<dyn SingletonBase>::new();
        assert!(registration_list
            .maybe_register(SubClassImpl2 {
                base: SingletonImpl1,
            })
            .is_some());
        assert!(registration_list
            .maybe_register(SubClassImpl3 {
                base: SingletonImpl2,
            })
            .is_some());
        assert_eq!(2, registration_list.size());
        assert!(registration_list
            .get_implementation::<SingletonImpl1>()
            .is_some());
        assert!(registration_list
            .get_implementation::<SubClassImpl3>()
            .is_some());
        assert!(registration_list
            .get_implementation::<SubClassImpl1>()
            .is_none());
    }
}

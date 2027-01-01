// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/unowned_user_data/scoped_unowned_user_data.h`.
//!
//! [`ScopedUnownedUserData`] registers a value in a host while the guard lives.
//! [`UserData`] gives a type its key, as `DECLARE_USER_DATA` does in C++. Use
//! [`crate::user_data!`] to implement it.
//!
//! The C++ checks at compile time that a class and its descendants do not both
//! declare user data. Rust has no inheritance, so that check is not needed.

use std::any::Any;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use crate::unowned_user_data_host::{Key, UnownedUserDataHost};

/// `DECLARE_USER_DATA`: a type that can be stored in an [`UnownedUserDataHost`].
pub trait UserData: Any + Sized {
    /// `kDataKey`: the key under which the values of this type are registered.
    const DATA_KEY: Key<Self>;

    /// `ClassName::Get(host)`: the value in the host, or none.
    fn get(host: &UnownedUserDataHost) -> Option<Rc<Self>> {
        host.get(Self::DATA_KEY)
    }
}

/// `ui::ScopedUnownedUserData<T>`: registers a value while this guard lives. It
/// keeps the host alive, so the host outlives the registration.
pub struct ScopedUnownedUserData<T: UserData> {
    host: Rc<UnownedUserDataHost>,
    _type: PhantomData<fn() -> T>,
}

impl<T: UserData> ScopedUnownedUserData<T> {
    /// `ScopedUnownedUserData(UnownedUserDataHost&, T&)`. The value is passed as
    /// a `Weak` reference, so that it can be created with its own guard inside
    /// it (through `Rc::new_cyclic`).
    ///
    /// # Panics
    ///
    /// Panics if another value of type `T` is registered in `host`.
    pub fn new(host: Rc<UnownedUserDataHost>, data: Weak<T>) -> Self {
        host.set(T::DATA_KEY, data);
        Self {
            host,
            _type: PhantomData,
        }
    }

    /// `ScopedUnownedUserData::Get(host)`.
    pub fn get(host: &UnownedUserDataHost) -> Option<Rc<T>> {
        T::get(host)
    }
}

impl<T: UserData> Drop for ScopedUnownedUserData<T> {
    fn drop(&mut self) {
        self.host.erase(T::DATA_KEY);
    }
}

/// `DECLARE_USER_DATA(ClassName)` and `DEFINE_USER_DATA(ClassName)`: gives `$type`
/// its key. The key's name is the type name followed by `::kDataKeyImpl`, as the
/// C++ `DEFINE_CLASS_TYPED_IDENTIFIER_VALUE` gives it.
#[macro_export]
macro_rules! user_data {
    ($type:ty) => {
        impl $crate::scoped_unowned_user_data::UserData for $type {
            const DATA_KEY: $crate::unowned_user_data_host::Key<Self> = {
                static PROVIDER: $crate::unique_identifier::UniqueIdentifierProvider =
                    $crate::unique_identifier::UniqueIdentifierProvider {
                        name: concat!(stringify!($type), "::kDataKeyImpl"),
                    };
                $crate::typed_identifier::TypedIdentifier::new(
                    $crate::unowned_user_data_host::UntypedKey::new(&PROVIDER),
                )
            };
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TestScopedUnownedUserData`: one user data class, with a guard member.
    struct TestScopedUnownedUserData {
        _scoped_data_holder: ScopedUnownedUserData<TestScopedUnownedUserData>,
    }

    crate::user_data!(TestScopedUnownedUserData);

    impl TestScopedUnownedUserData {
        fn new(host: &Rc<UnownedUserDataHost>) -> Rc<Self> {
            Rc::new_cyclic(|weak| Self {
                _scoped_data_holder: ScopedUnownedUserData::new(Rc::clone(host), weak.clone()),
            })
        }
    }

    /// `TestScopedUnownedUserData2`: another, different user data class.
    struct TestScopedUnownedUserData2 {
        _scoped_data: ScopedUnownedUserData<TestScopedUnownedUserData2>,
    }

    crate::user_data!(TestScopedUnownedUserData2);

    impl TestScopedUnownedUserData2 {
        fn new(host: &Rc<UnownedUserDataHost>) -> Rc<Self> {
            Rc::new_cyclic(|weak| Self {
                _scoped_data: ScopedUnownedUserData::new(Rc::clone(host), weak.clone()),
            })
        }
    }

    /// `EXPECT_EQ(&value, Get(host))`.
    fn is_same<T>(expected: &Rc<T>, found: Option<Rc<T>>) -> bool {
        found.is_some_and(|found| Rc::ptr_eq(expected, &found))
    }

    // Tests basic functionality of a class with a ScopedUnownedUserData member.
    #[test]
    fn scoped_unowned_user_data() {
        let host = Rc::new(UnownedUserDataHost::new());
        assert!(TestScopedUnownedUserData::get(&host).is_none());
        {
            let test_data = TestScopedUnownedUserData::new(&host);
            assert!(is_same(&test_data, TestScopedUnownedUserData::get(&host)));
        }
        assert!(TestScopedUnownedUserData::get(&host).is_none());
    }

    // The C++ test uses a subclass, which has no user data declaration of its
    // own. In Rust a subclass is a value of the base type, so the derived value
    // is created by the base constructor.
    #[test]
    fn derived_class_uses_base_registration() {
        let host = Rc::new(UnownedUserDataHost::new());
        assert!(TestScopedUnownedUserData::get(&host).is_none());
        {
            let derived_data = TestScopedUnownedUserData::new(&host);
            assert!(is_same(
                &derived_data,
                TestScopedUnownedUserData::get(&host)
            ));
        }
        assert!(TestScopedUnownedUserData::get(&host).is_none());
    }

    #[test]
    fn different_types_are_independent() {
        let host = Rc::new(UnownedUserDataHost::new());
        // At the start, neither type has an associated entry on the host.
        assert!(TestScopedUnownedUserData::get(&host).is_none());
        assert!(TestScopedUnownedUserData2::get(&host).is_none());

        // Create an entry for the first object only.
        let mut test_data1 = Some(TestScopedUnownedUserData::new(&host));

        // The first will have an entry, but the second will not.
        assert!(is_same(
            test_data1.as_ref().expect("test_data1 is set"),
            TestScopedUnownedUserData::get(&host)
        ));
        assert!(TestScopedUnownedUserData2::get(&host).is_none());

        // Now, create an entry for the second.
        let test_data2 = TestScopedUnownedUserData2::new(&host);

        // Both types should have entries.
        assert!(is_same(
            test_data1.as_ref().expect("test_data1 is set"),
            TestScopedUnownedUserData::get(&host)
        ));
        assert!(is_same(&test_data2, TestScopedUnownedUserData2::get(&host)));

        // Unset the first. The other's entry should be unaffected.
        drop(test_data1.take());
        assert!(TestScopedUnownedUserData::get(&host).is_none());
        assert!(is_same(&test_data2, TestScopedUnownedUserData2::get(&host)));

        // Reset the second. Both types should now be unset.
        drop(test_data2);
        assert!(TestScopedUnownedUserData::get(&host).is_none());
        assert!(TestScopedUnownedUserData2::get(&host).is_none());
    }

    // Tests that only one instance of a given type can be set on a host.
    #[test]
    #[should_panic(expected = "Attempted to reinsert data")]
    fn cannot_set_a_type_twice_on_the_same_host() {
        let host = Rc::new(UnownedUserDataHost::new());
        let _test_data1 = TestScopedUnownedUserData::new(&host);
        // Constructing another data of the same type is a CHECK failure.
        let _test_data2 = TestScopedUnownedUserData::new(&host);
    }
}

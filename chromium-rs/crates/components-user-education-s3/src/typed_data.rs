// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/feature_promo/impl/typed_data.h`.
//!
//! [`TypedData`] holds one value of type `T` and is found by a
//! [`TypedIdentifier`] of the same type. The values are stored behind the
//! [`TypedDataBase`] trait object so that collections can hold values of
//! different types. [`TypedDataBase::as_typed`] gets the typed value back.
//!
//! ## Differences from the C++
//!
//! - The C++ `DECLARE_UNIQUE_IDENTIFIER_TYPE(UntypedIdentifier)` inside
//!   `TypedDataBase` is the module-level type [`UntypedIdentifier`].
//! - `TypedData` holds its value directly. The C++ `TypedDataBase` constructors
//!   are the constructors of [`TypedData`], because a Rust trait has none.

use std::any::Any;

use ui_base_s3::typed_identifier::TypedIdentifier;

ui_base_s3::unique_identifier_type!(
    /// `TypedDataBase::UntypedIdentifier`: the identifier of typed data.
    pub UntypedIdentifier
);

/// Base of typed data that can be put into a typed data collection and looked
/// up by a `TypedIdentifier<UntypedIdentifier, T>`. The trait does not contain
/// the data. It allows for polymorphism.
pub trait TypedDataBase: Any {
    /// `identifier()`: the untyped identifier of the data.
    fn identifier(&self) -> UntypedIdentifier;

    /// The data as `Any`, for [`dyn TypedDataBase::as_typed`].
    fn as_any(&self) -> &dyn Any;

    /// The data as mutable `Any`, for [`dyn TypedDataBase::as_typed_mut`].
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// Typed data that can be put into collections and retrieved by a
/// `TypedIdentifier<T>`. Use [`dyn TypedDataBase::as_typed`] to get this type,
/// then [`TypedData::get`] or [`TypedData::get_mut`] to access the value.
///
/// The type is enforced by the identifier, which must be given both to create
/// and to retrieve the data. A `TypedDataBase` is never cast to the wrong type.
pub struct TypedData<T: 'static> {
    identifier: UntypedIdentifier,
    data: T,
}

impl<T: 'static> TypedData<T> {
    /// `TypedData(TypedIdentifier, Args&&...)`: the value is constructed from
    /// `data`, and the data has the identifier `identifier`.
    pub fn new(identifier: TypedIdentifier<UntypedIdentifier, T>, data: T) -> Self {
        Self {
            identifier: identifier.identifier(),
            data,
        }
    }

    /// `operator*() const` and `get() const`: the value.
    pub fn get(&self) -> &T {
        &self.data
    }

    /// `operator*()` and `get()`: the value, mutably.
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.data
    }

    /// `typed_identifier()`: the identifier that finds this data.
    pub fn typed_identifier(&self) -> TypedIdentifier<UntypedIdentifier, T> {
        TypedIdentifier::new(self.identifier)
    }
}

impl<T: Default + 'static> Default for TypedData<T> {
    /// `TypedData() = default`: a null identifier and a default value.
    fn default() -> Self {
        Self {
            identifier: UntypedIdentifier::default(),
            data: T::default(),
        }
    }
}

impl<T: 'static> TypedDataBase for TypedData<T> {
    fn identifier(&self) -> UntypedIdentifier {
        self.identifier
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl dyn TypedDataBase {
    /// `TypedDataBase::AsTyped()`: this data as a `TypedData<T>`.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not the identifier of this data, as the C++ `CHECK_EQ`
    /// does.
    pub fn as_typed<T: 'static>(&self, id: TypedIdentifier<UntypedIdentifier, T>) -> &TypedData<T> {
        assert_eq!(
            id.identifier(),
            self.identifier(),
            "typed identifier does not match the data"
        );
        match self.as_any().downcast_ref::<TypedData<T>>() {
            Some(typed) => typed,
            None => panic!("typed data does not hold the requested type"),
        }
    }

    /// `TypedDataBase::AsTyped()` for mutable data.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not the identifier of this data, as the C++ `CHECK_EQ`
    /// does.
    pub fn as_typed_mut<T: 'static>(
        &mut self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> &mut TypedData<T> {
        assert_eq!(
            id.identifier(),
            self.identifier(),
            "typed identifier does not match the data"
        );
        match self.as_any_mut().downcast_mut::<TypedData<T>>() {
            Some(typed) => typed,
            None => panic!("typed data does not hold the requested type"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    ui_base_s3::typed_identifier_value!(UntypedIdentifier, i32, TEST_INT, "kTestInt");
    ui_base_s3::typed_identifier_value!(UntypedIdentifier, String, TEST_STRING, "kTestString");

    #[test]
    fn typed_data_keeps_its_identifier_and_value() {
        let mut data = TypedData::new(TEST_INT, 7);
        assert_eq!(TEST_INT, data.typed_identifier());
        assert_eq!(7, *data.get());
        *data.get_mut() = 9;
        assert_eq!(9, *data.get());
    }

    #[test]
    fn as_typed_returns_the_typed_data() {
        let mut boxed: Box<dyn TypedDataBase> = Box::new(TypedData::new(TEST_INT, 3));
        assert_eq!(TEST_INT.identifier(), boxed.identifier());
        assert_eq!(3, *boxed.as_typed(TEST_INT).get());
        *boxed.as_typed_mut(TEST_INT).get_mut() = 4;
        assert_eq!(4, *boxed.as_typed(TEST_INT).get());
    }

    #[test]
    #[should_panic(expected = "typed identifier does not match")]
    fn as_typed_with_other_identifier_panics() {
        let boxed: Box<dyn TypedDataBase> = Box::new(TypedData::new(TEST_INT, 3));
        let _ = boxed.as_typed(TEST_STRING);
    }

    #[test]
    fn default_typed_data_has_null_identifier() {
        let data: TypedData<i32> = TypedData::default();
        assert!(!data.typed_identifier().is_set());
        assert_eq!(0, *data.get());
    }
}

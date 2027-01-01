// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/interaction/safe_castable.h` and `.cc`.
//!
//! [`SafeCastable`] is a small run-time type check for a hierarchy of classes,
//! such as the platform-specific subclasses of `TrackedElement`. Each class
//! reports the classes it is, and [`SafeCastableExt::as_a`] returns the object
//! as one of them.
//!
//! Rust has no inheritance. A subclass implements
//! [`SafeCastable::check_implementation_hierarchy`] to report its base classes,
//! and implements [`SafeCastable::safe_cast_base_view`] to return the base object
//! that it contains, so that `as_a` can return it.

use std::any::Any;

crate::unique_identifier_type!(
    /// `SafeCastable::SafeCastTargetIdentifier`: names one class of a hierarchy.
    pub SafeCastTargetIdentifier
);

/// A class that can be the target of [`SafeCastableExt::as_a`]. Implemented by
/// [`crate::safe_castable_target!`].
pub trait SafeCastTarget: Any {
    /// `GetSafeCastTargetIdentifier()`.
    fn safe_cast_target_identifier() -> SafeCastTargetIdentifier;
}

/// `ui::SafeCastable`: the operations of a class in a checked hierarchy.
pub trait SafeCastable: 'static {
    /// `GetSafeCastableClassName()`: the name of the concrete class.
    fn safe_castable_class_name(&self) -> &'static str;

    /// `CheckImplementationHierarchy(id)`: whether `id` names this class or one of
    /// its base classes.
    fn check_implementation_hierarchy(&self, id: SafeCastTargetIdentifier) -> bool;

    /// The object as [`Any`], so that `as_a` can return the concrete class.
    fn as_any(&self) -> &dyn Any;

    /// Returns the base object of the class that `id` names, when it is stored
    /// inside this object. The default returns none.
    fn safe_cast_base_view(&self, _id: SafeCastTargetIdentifier) -> Option<&dyn Any> {
        None
    }

    /// `ToString()`: the name of the class. Classes may say more.
    fn to_string_repr(&self) -> String {
        self.safe_castable_class_name().to_string()
    }
}

/// `IsA<T>()` and `AsA<T>()` for every [`SafeCastable`], including trait
/// objects.
pub trait SafeCastableExt: SafeCastable {
    /// `IsA<T>()`: whether the object is a `T`.
    fn is_a<T: SafeCastTarget>(&self) -> bool {
        self.as_a::<T>().is_some()
    }

    /// `AsA<T>()`: the object as a `T`, or none if it is not one.
    fn as_a<T: SafeCastTarget>(&self) -> Option<&T> {
        if !self.check_implementation_hierarchy(T::safe_cast_target_identifier()) {
            return None;
        }
        if let Some(base) = self.safe_cast_base_view(T::safe_cast_target_identifier()) {
            return base.downcast_ref::<T>();
        }
        self.as_any().downcast_ref::<T>()
    }
}

impl<S: SafeCastable + ?Sized> SafeCastableExt for S {}

/// `DEFINE_SAFE_CAST_TARGET(ClassName)`: makes `$type` a target with its own
/// identifier. The name of the identifier is the name of the type.
///
/// Use it with [`crate::safe_castable_class!`] for classes that report
/// only themselves, or write the [`SafeCastable`] impl by hand.
#[macro_export]
macro_rules! safe_cast_target {
    ($type:ty) => {
        impl $crate::safe_castable::SafeCastTarget for $type {
            fn safe_cast_target_identifier() -> $crate::safe_castable::SafeCastTargetIdentifier {
                static PROVIDER: $crate::unique_identifier::UniqueIdentifierProvider =
                    $crate::unique_identifier::UniqueIdentifierProvider {
                        name: stringify!($type),
                    };
                $crate::safe_castable::SafeCastTargetIdentifier::new(&PROVIDER)
            }
        }
    };
}

/// `DEFINE_SAFE_CAST_TARGET(ClassName)`: a class that reports only itself.
/// Also implements [`SafeCastTarget`].
#[macro_export]
macro_rules! safe_castable_class {
    ($type:ty) => {
        $crate::safe_cast_target!($type);

        impl $crate::safe_castable::SafeCastable for $type {
            fn safe_castable_class_name(&self) -> &'static str {
                stringify!($type)
            }

            fn check_implementation_hierarchy(
                &self,
                id: $crate::safe_castable::SafeCastTargetIdentifier,
            ) -> bool {
                id == <$type as $crate::safe_castable::SafeCastTarget>::safe_cast_target_identifier(
                )
            }

            fn as_any(&self) -> &dyn ::std::any::Any {
                self
            }
        }
    };
}

/// `DEFINE_SAFE_CAST_SUBCLASS(ClassName, BaseClassName)`: a class that reports
/// itself and the base class stored in its field `$field`.
#[macro_export]
macro_rules! safe_castable_subclass {
    ($type:ty, $field:ident) => {
        $crate::safe_cast_target!($type);

        impl $crate::safe_castable::SafeCastable for $type {
            fn safe_castable_class_name(&self) -> &'static str {
                stringify!($type)
            }

            fn check_implementation_hierarchy(
                &self,
                id: $crate::safe_castable::SafeCastTargetIdentifier,
            ) -> bool {
                id == <$type as $crate::safe_castable::SafeCastTarget>::safe_cast_target_identifier()
                    || $crate::safe_castable::SafeCastable::check_implementation_hierarchy(
                        &self.$field,
                        id,
                    )
            }

            fn as_any(&self) -> &dyn ::std::any::Any {
                self
            }

            fn safe_cast_base_view(
                &self,
                id: $crate::safe_castable::SafeCastTargetIdentifier,
            ) -> Option<&dyn ::std::any::Any> {
                if id == <$type as $crate::safe_castable::SafeCastTarget>::safe_cast_target_identifier() {
                    return None;
                }
                $crate::safe_castable::SafeCastable::safe_cast_base_view(&self.$field, id)
                    .or(Some(&self.$field as &dyn ::std::any::Any))
            }
        }
    };
}

#[cfg(test)]
mod tests;

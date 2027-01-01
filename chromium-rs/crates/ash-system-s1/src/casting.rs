// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/wtf/casting.h`: downcasts in a
//! class hierarchy.
//!
//! The C++ `DowncastTraits<Derived>::AllowFrom(const Base&)` becomes the
//! [`DowncastTraits`] trait, implemented once for each base type. The C++
//! `static_cast` of a downcast is the `cast_ref` and `cast_mut` methods of the
//! same trait. Each implementation of the trait casts only the objects that
//! `allow_from` accepts.
//!
//! The C++ specialization for a `Derived` that is itself a base of `Base` (the
//! always-true case) is not ported. In Rust, the caller implements the trait
//! for that pair.

use third_party_blink_s2::security_dcheck;

/// `DowncastTraits<Derived>`: how `Self` is checked and cast from `Base`.
pub trait DowncastTraits<Base: ?Sized>: Sized {
    /// `AllowFrom`: whether `from` may be downcast to `Self`.
    fn allow_from(from: &Base) -> bool;

    /// The `static_cast` of a shared reference to `Self`. Called only after
    /// `allow_from` has returned true. Returns None if the cast is not
    /// possible.
    fn cast_ref(from: &Base) -> Option<&Self>;

    /// The `static_cast` of a mutable reference to `Self`. Called only after
    /// `allow_from` has returned true. Returns None if the cast is not
    /// possible.
    fn cast_mut(from: &mut Base) -> Option<&mut Self>;
}

/// `IsA<Derived>(from)`: true if `from` can be safely downcast to `Derived`.
pub fn is_a<Derived, Base>(from: &Base) -> bool
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    Derived::allow_from(from)
}

/// `IsA<Derived>(const Base*)`: false for a null pointer.
pub fn is_a_ptr<Derived, Base>(from: Option<&Base>) -> bool
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.is_some_and(|from| is_a::<Derived, Base>(from))
}

/// `IsA<Derived>(Base&)`.
pub fn is_a_mut<Derived, Base>(from: &mut Base) -> bool
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    Derived::allow_from(&*from)
}

/// `IsA<Derived>(Base*)`: false for a null pointer.
pub fn is_a_ptr_mut<Derived, Base>(from: Option<&mut Base>) -> bool
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.is_some_and(|from| is_a_mut::<Derived, Base>(from))
}

/// The cast of a reference that the check has accepted.
///
/// # Panics
///
/// Panics if the cast does not produce a `Derived`.
fn cast_checked_ref<Derived, Base>(from: &Base) -> &Derived
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    match Derived::cast_ref(from) {
        Some(derived) => derived,
        None => panic!("downcast to the type that the check accepted failed"),
    }
}

/// The mutable cast of a reference that the check has accepted.
///
/// # Panics
///
/// Panics if the cast does not produce a `Derived`.
fn cast_checked_mut<Derived, Base>(from: &mut Base) -> &mut Derived
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    match Derived::cast_mut(from) {
        Some(derived) => derived,
        None => panic!("downcast to the type that the check accepted failed"),
    }
}

/// `To<Derived>(const Base&)`: downcasts `from`.
///
/// # Panics
///
/// Panics if `from` is not a `Derived` (`CHECK(IsA<Derived>(from))`).
pub fn to<Derived, Base>(from: &Base) -> &Derived
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    assert!(
        is_a::<Derived, Base>(from),
        "To<> called with a value that is not the type"
    );
    cast_checked_ref(from)
}

/// `To<Derived>(const Base*)`: downcasts `from`, or gives None for None.
///
/// # Panics
///
/// Panics if `from` is not a `Derived`.
pub fn to_ptr<Derived, Base>(from: Option<&Base>) -> Option<&Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.map(|from| to::<Derived, Base>(from))
}

/// `To<Derived>(Base&)`.
///
/// # Panics
///
/// Panics if `from` is not a `Derived`.
pub fn to_mut<Derived, Base>(from: &mut Base) -> &mut Derived
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    assert!(
        is_a_mut::<Derived, Base>(from),
        "To<> called with a value that is not the type"
    );
    cast_checked_mut(from)
}

/// `To<Derived>(Base*)`: downcasts `from`, or gives None for None.
///
/// # Panics
///
/// Panics if `from` is not a `Derived`.
pub fn to_ptr_mut<Derived, Base>(from: Option<&mut Base>) -> Option<&mut Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.map(|from| to_mut::<Derived, Base>(from))
}

/// `DynamicTo<Derived>(const Base*)`: downcasts `from` if it is a `Derived`,
/// and gives None otherwise.
pub fn dynamic_to_ptr<Derived, Base>(from: Option<&Base>) -> Option<&Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.and_then(dynamic_to::<Derived, Base>)
}

/// `DynamicTo<Derived>(const Base&)`.
pub fn dynamic_to<Derived, Base>(from: &Base) -> Option<&Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    if is_a::<Derived, Base>(from) {
        Derived::cast_ref(from)
    } else {
        None
    }
}

/// `DynamicTo<Derived>(Base*)`.
pub fn dynamic_to_ptr_mut<Derived, Base>(from: Option<&mut Base>) -> Option<&mut Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.and_then(dynamic_to_mut::<Derived, Base>)
}

/// `DynamicTo<Derived>(Base&)`.
pub fn dynamic_to_mut<Derived, Base>(from: &mut Base) -> Option<&mut Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    if is_a_mut::<Derived, Base>(from) {
        Derived::cast_mut(from)
    } else {
        None
    }
}

/// `UnsafeTo<Derived>(const Base&)`: downcasts `from`. The check is a
/// `SECURITY_DCHECK`, so it runs only in builds with security checks.
///
/// # Panics
///
/// Panics if the check is on and `from` is not a `Derived`.
pub fn unsafe_to<Derived, Base>(from: &Base) -> &Derived
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    security_dcheck!(is_a::<Derived, Base>(from));
    cast_checked_ref(from)
}

/// `UnsafeTo<Derived>(const Base*)`: None for None.
///
/// # Panics
///
/// Panics if the check is on and `from` is not a `Derived`.
pub fn unsafe_to_ptr<Derived, Base>(from: Option<&Base>) -> Option<&Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.map(|from| unsafe_to::<Derived, Base>(from))
}

/// `UnsafeTo<Derived>(Base&)`.
///
/// # Panics
///
/// Panics if the check is on and `from` is not a `Derived`.
pub fn unsafe_to_mut<Derived, Base>(from: &mut Base) -> &mut Derived
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    security_dcheck!(is_a_mut::<Derived, Base>(from));
    cast_checked_mut(from)
}

/// `UnsafeTo<Derived>(Base*)`: None for None.
///
/// # Panics
///
/// Panics if the check is on and `from` is not a `Derived`.
pub fn unsafe_to_ptr_mut<Derived, Base>(from: Option<&mut Base>) -> Option<&mut Derived>
where
    Derived: DowncastTraits<Base>,
    Base: ?Sized,
{
    from.map(|from| unsafe_to_mut::<Derived, Base>(from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::Any;

    /// The base class of the test hierarchy.
    trait Base: Any {
        fn is_derived(&self) -> bool {
            false
        }
        fn as_any(&self) -> &dyn Any;
        fn as_any_mut(&mut self) -> &mut dyn Any;
    }

    /// The intermediate class of the C++ test, which derives from `Base`. The
    /// object of `Derived` is also viewed through this trait, where the C++
    /// test views it through an `Intermediate` pointer.
    trait Intermediate: Base {}

    /// A class that derives from `Base` and is not a `Derived`.
    struct PlainIntermediate;

    impl Base for PlainIntermediate {
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    impl Intermediate for PlainIntermediate {}

    struct Derived;

    impl Base for Derived {
        fn is_derived(&self) -> bool {
            true
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }

    impl Intermediate for Derived {}

    impl DowncastTraits<dyn Base> for Derived {
        fn allow_from(from: &dyn Base) -> bool {
            from.is_derived()
        }
        fn cast_ref(from: &dyn Base) -> Option<&Self> {
            from.as_any().downcast_ref::<Derived>()
        }
        fn cast_mut(from: &mut dyn Base) -> Option<&mut Self> {
            from.as_any_mut().downcast_mut::<Derived>()
        }
    }

    impl DowncastTraits<dyn Intermediate> for Derived {
        fn allow_from(from: &dyn Intermediate) -> bool {
            from.is_derived()
        }
        fn cast_ref(from: &dyn Intermediate) -> Option<&Self> {
            from.as_any().downcast_ref::<Derived>()
        }
        fn cast_mut(from: &mut dyn Intermediate) -> Option<&mut Self> {
            from.as_any_mut().downcast_mut::<Derived>()
        }
    }

    /// `CastingTest.Basic`.
    #[test]
    fn basic() {
        let derived = Derived;

        let base: &dyn Base = &derived;
        let intermediate: &dyn Intermediate = &derived;

        assert!(std::ptr::eq(to::<Derived, dyn Base>(base), &derived));
        assert!(std::ptr::eq(
            to::<Derived, dyn Intermediate>(intermediate),
            &derived
        ));

        let plain = PlainIntermediate;
        let other: &dyn Intermediate = &plain;
        assert!(!is_a::<Derived, dyn Intermediate>(other));
    }

    #[test]
    fn dynamic_casts_return_none_for_other_types() {
        let derived = Derived;
        let base: &dyn Base = &derived;
        assert!(dynamic_to::<Derived, dyn Base>(base).is_some());
        assert!(is_a::<Derived, dyn Base>(base));

        let intermediate = PlainIntermediate;
        let other: &dyn Base = &intermediate;
        assert!(!is_a::<Derived, dyn Base>(other));
        assert!(dynamic_to::<Derived, dyn Base>(other).is_none());
    }

    #[test]
    fn null_pointers() {
        assert!(!is_a_ptr::<Derived, dyn Base>(None));
        assert!(to_ptr::<Derived, dyn Base>(None).is_none());
        assert!(dynamic_to_ptr::<Derived, dyn Base>(None).is_none());
        assert!(unsafe_to_ptr::<Derived, dyn Base>(None).is_none());
        assert!(!is_a_ptr_mut::<Derived, dyn Base>(None));
        assert!(to_ptr_mut::<Derived, dyn Base>(None).is_none());
        assert!(dynamic_to_ptr_mut::<Derived, dyn Base>(None).is_none());
        assert!(unsafe_to_ptr_mut::<Derived, dyn Base>(None).is_none());
    }

    #[test]
    fn mutable_casts() {
        let mut derived = Derived;
        let base: &mut dyn Base = &mut derived;
        assert!(is_a_mut::<Derived, dyn Base>(base));
        let cast: &mut Derived = to_mut::<Derived, dyn Base>(base);
        assert!(std::ptr::eq(cast, &derived));
    }

    #[test]
    fn mutable_pointer_forms() {
        let mut derived = Derived;
        let mut intermediate = PlainIntermediate;
        {
            let base: &mut dyn Base = &mut derived;
            assert!(is_a_ptr_mut::<Derived, dyn Base>(Some(&mut *base)));
            assert!(dynamic_to_ptr_mut::<Derived, dyn Base>(Some(&mut *base)).is_some());
            assert!(to_ptr_mut::<Derived, dyn Base>(Some(&mut *base)).is_some());
            assert!(unsafe_to_ptr_mut::<Derived, dyn Base>(Some(&mut *base)).is_some());
            assert!(dynamic_to_mut::<Derived, dyn Base>(&mut *base).is_some());
            let _: &mut Derived = unsafe_to_mut::<Derived, dyn Base>(&mut *base);
        }
        let other: &mut dyn Base = &mut intermediate;
        assert!(!is_a_ptr_mut::<Derived, dyn Base>(Some(other)));
        assert!(dynamic_to_ptr_mut::<Derived, dyn Base>(Some(other)).is_none());
    }

    #[test]
    #[should_panic(expected = "To<>")]
    fn to_rejects_other_types() {
        let intermediate = PlainIntermediate;
        let other: &dyn Base = &intermediate;
        let _ = to::<Derived, dyn Base>(other);
    }
}

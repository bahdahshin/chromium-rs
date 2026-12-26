// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/native_ui_types.h`, the Linux and ChromeOS side (Aura, Ozone).
//!
//! The C++ types are pointers and values that other crates define: `aura::Window`,
//! `ui::Event`, `ui::Cursor` and the accessibility objects. This crate cannot name
//! them, so it does not define them either.
//!
//! - A pointer becomes [`NativeHandle<T>`]. It stores the address as a number, so
//!   it can be copied, compared, ordered, hashed and kept in maps, as the C++
//!   pointers can. It cannot be dereferenced. `T` is the type it points to. It is
//!   only a marker, so the caller names its own type, such as `aura::Window`, and
//!   `T` need not exist in this crate.
//! - A C++ value type, such as `ui::Cursor` for `NativeCursor`, becomes the type
//!   the caller passes in. The alias below only spells this out.
//!
//! The aliases below take the type as a parameter. For example
//! `NativeWindow<aura::Window>` is `aura::Window*` on Aura.

use std::marker::PhantomData;

/// An opaque handle to an object that another crate owns. Where the C++ has a
/// pointer, this holds the address. It is never dereferenced.
pub struct NativeHandle<T: ?Sized> {
    address: usize,
    // `fn() -> *const T` keeps the handle `Send`, `Sync` and `Copy` whatever `T`
    // is, and does not make `T` need to exist.
    marker: PhantomData<fn() -> *const T>,
}

impl<T: ?Sized> NativeHandle<T> {
    /// The null handle, as `nullptr`.
    pub const fn null() -> Self {
        Self::from_address(0)
    }

    /// A handle with this address. The caller guarantees that the address is
    /// that of a `T` owned elsewhere, or that it is zero.
    pub const fn from_address(address: usize) -> Self {
        Self {
            address,
            marker: PhantomData,
        }
    }

    /// The address that the handle holds.
    pub const fn address(self) -> usize {
        self.address
    }

    /// True for the null handle.
    pub const fn is_null(self) -> bool {
        self.address == 0
    }
}

// The impls are written out, because `derive` would require `T` to implement
// the same traits.
impl<T: ?Sized> Clone for NativeHandle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for NativeHandle<T> {}

impl<T: ?Sized> Default for NativeHandle<T> {
    fn default() -> Self {
        Self::null()
    }
}

impl<T: ?Sized> PartialEq for NativeHandle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.address == other.address
    }
}

impl<T: ?Sized> Eq for NativeHandle<T> {}

impl<T: ?Sized> PartialOrd for NativeHandle<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: ?Sized> Ord for NativeHandle<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.address.cmp(&other.address)
    }
}

impl<T: ?Sized> std::hash::Hash for NativeHandle<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.address.hash(state);
    }
}

impl<T: ?Sized> std::fmt::Debug for NativeHandle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NativeHandle({:#x})", self.address)
    }
}

/// `gfx::NativeCursor` on Aura: `ui::Cursor`, a value. `C` is that type.
pub type NativeCursor<C> = C;

/// `gfx::NativeView` on Aura: `aura::Window*`. `W` is `aura::Window`.
pub type NativeView<W> = NativeHandle<W>;

/// `gfx::NativeWindow` on Aura: `aura::Window*`. `W` is `aura::Window`.
pub type NativeWindow<W> = NativeHandle<W>;

/// `gfx::NativeEvent` on Aura: `ui::Event*`. `E` is `ui::Event`.
pub type NativeEvent<E> = NativeHandle<E>;

/// `gfx::NativeViewAccessible`. On Linux this is `AtkObject*`. On ChromeOS it is
/// `_UnimplementedNativeViewAccessible*`. `A` is the type the caller uses for it.
pub type NativeViewAccessible<A> = NativeHandle<A>;

/// `gfx::NativeViewId`: `intptr_t`. The C++ packs a pointer into it for
/// test_shell, so it is as wide as a pointer.
pub type NativeViewId = isize;

/// `gfx::AcceleratedWidget` with Ozone: `uint32_t`.
pub type AcceleratedWidget = u32;

/// `gfx::kNullAcceleratedWidget`.
pub const NULL_ACCELERATED_WIDGET: AcceleratedWidget = 0;

#[cfg(test)]
mod tests {
    use super::*;

    struct Window;

    #[test]
    fn handles_compare_by_address() {
        let null = NativeWindow::<Window>::null();
        assert!(null.is_null());
        assert_eq!(null, NativeHandle::default());
        let handle = NativeWindow::<Window>::from_address(0x1000);
        assert!(!handle.is_null());
        assert_eq!(0x1000, handle.address());
        assert_eq!(handle, handle.clone());
        assert!(null < handle);
        assert_eq!("NativeHandle(0x1000)", format!("{handle:?}"));
    }
}

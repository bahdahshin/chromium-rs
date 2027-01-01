// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/interaction/anchored_dialog_registry.{h,cc}`.
//!
//! The C++ `FocusTarget` is borrowed by the caller and must outlive the
//! registration. A Rust registration cannot hold a borrow that the backend
//! stores, so the target is passed as an `Rc<dyn FocusTarget>`. The
//! registration keeps it alive, and the backend keeps a `Weak` to it.
//! `FocusFromAnchor` takes `&self`, so a target that changes state uses
//! interior mutability.
//!
//! `GetInstance()` is a per-thread instance, because the backends are
//! trait objects that are not `Send`. [`AnchoredDialogRegistry::with_instance`]
//! and [`AnchoredDialogRegistry::with_instance_mut`] take the place of the
//! C++ pointer. The instance is borrowed while a backend runs, so a backend
//! must not use the registry again during its `register` call.

use std::cell::RefCell;
use std::rc::Rc;

use ui_base_s3::element_tracker::TrackedElement;
use ui_base_s3::safe_castable::{SafeCastTarget, SafeCastable};
use ui_base_s6::implementation_list::{Implementation, ImplementationList};

/// `AnchoredDialogRegistry::FocusTarget`: implemented by the anchored dialog.
pub trait FocusTarget {
    /// Moves focus into the dialog: to its first focusable item, or to its
    /// last one if `reverse` is true. Returns whether focus was moved.
    fn focus_from_anchor(&self, reverse: bool) -> bool;
}

/// `AnchoredDialogRegistry::Registration`: the dialog stays in the anchor's
/// focus order while this is alive. Dropping it removes the dialog.
pub trait Registration {}

/// `AnchoredDialogRegistry::Backend`: provides support for `TrackedElement`s
/// from one UI framework.
pub trait Backend: SafeCastable {
    /// Returns none if `anchor` is not supported, including because it is
    /// from a different framework. If more than one dialog is registered for
    /// the same anchor, the most recently registered one should be entered.
    #[must_use]
    fn register(
        &self,
        anchor: &dyn TrackedElement,
        target: &Rc<dyn FocusTarget>,
    ) -> Option<Box<dyn Registration>>;
}

thread_local! {
    static INSTANCE: RefCell<AnchoredDialogRegistry> =
        RefCell::new(AnchoredDialogRegistry::new());
}

/// `ui::AnchoredDialogRegistry`.
pub struct AnchoredDialogRegistry {
    backends: ImplementationList<dyn Backend>,
}

impl AnchoredDialogRegistry {
    fn new() -> Self {
        Self {
            backends: ImplementationList::new(),
        }
    }

    /// `AnchoredDialogRegistry::GetInstance()`: runs `f` with this thread's
    /// instance.
    pub fn with_instance<R>(f: impl FnOnce(&AnchoredDialogRegistry) -> R) -> R {
        INSTANCE.with(|instance| f(&instance.borrow()))
    }

    /// Runs `f` with this thread's instance, for changes such as
    /// [`Self::maybe_register_backend`].
    pub fn with_instance_mut<R>(f: impl FnOnce(&mut AnchoredDialogRegistry) -> R) -> R {
        INSTANCE.with(|instance| f(&mut instance.borrow_mut()))
    }

    /// `AnchoredDialogRegistry::MakeInstanceForTesting()`.
    pub fn make_instance_for_testing() -> Box<Self> {
        Box::new(Self::new())
    }

    /// Inserts `target` into the focus order of `anchor` until the returned
    /// registration is dropped.
    ///
    /// Returns none if `anchor` is none or no backend supports it. The
    /// backends are tried in the order they were registered.
    #[must_use]
    pub fn register(
        &self,
        anchor: Option<&dyn TrackedElement>,
        target: &Rc<dyn FocusTarget>,
    ) -> Option<Box<dyn Registration>> {
        let anchor = anchor?;
        self.backends
            .iter()
            .find_map(|backend| backend.register(anchor, target))
    }

    /// `MaybeRegisterBackend<T>`: adds `backend` if no backend of type `T` is
    /// present yet. The C++ constructs `T` from its arguments; here the caller
    /// constructs it.
    pub fn maybe_register_backend<T>(&mut self, backend: T)
    where
        T: Implementation<dyn Backend>,
    {
        self.backends.maybe_register(backend);
    }

    /// `GetBackend<T>()`: the backend of type `T`, or none if none is
    /// registered.
    pub fn get_backend<T: SafeCastTarget>(&self) -> Option<&T> {
        self.backends.get_implementation::<T>()
    }
}

#[cfg(test)]
mod tests;

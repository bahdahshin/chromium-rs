// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/handle.h`.
//!
//! [`Handle`] is a copyable wrapper of a `MojoHandle`, and [`ScopedHandleBase`]
//! owns one and closes it when it is dropped. The C++ functions `MojoClose` and
//! `MojoQueryHandleSignalsState` are the trait [`MojoLegacySystem`] of
//! `chromeos-ash-s6`.
//!
//! The C++ destructor calls the global `MojoClose`. Rust has no global, so each
//! thread has a Mojo system that it installs with [`set_mojo_system`]. A
//! [`ScopedHandleBase`] closes its handle through that system when it is dropped
//! or reset. If no system is installed on the thread, the handle is not closed,
//! and nothing is reported. The explicit operations ([`Handle::close`],
//! [`close_raw`], [`Handle::query_signals_state`]) take the system as a parameter.

use std::cell::RefCell;
use std::ops::Deref;

use chromeos_ash_s1::mojo_types::{
    MojoHandle, MojoHandleSignalsState, MojoResult, MOJO_LEGACY_HANDLE_INVALID,
    MOJO_LEGACY_RESULT_OK,
};
use chromeos_ash_s6::mojo_legacy_functions::MojoLegacySystem;

use crate::handle_signals_state::HandleSignalsState;

thread_local! {
    /// The Mojo system that the scoped handles of this thread close through.
    static SYSTEM: RefCell<Option<Box<dyn MojoLegacySystem>>> = const { RefCell::new(None) };
}

/// Installs the Mojo system that this thread closes scoped handles through.
/// Returns the system that was installed before, if any.
pub fn set_mojo_system(
    system: Option<Box<dyn MojoLegacySystem>>,
) -> Option<Box<dyn MojoLegacySystem>> {
    SYSTEM.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), system))
}

/// `kInvalidHandleValue`.
pub const INVALID_HANDLE_VALUE: MojoHandle = MOJO_LEGACY_HANDLE_INVALID;

/// `MojoClose` through the system of this thread. Does nothing if no system is
/// installed, or if the system is in use on this thread at the moment.
fn close_through_installed_system(value: MojoHandle) {
    SYSTEM.with(|slot| {
        if let Ok(mut installed) = slot.try_borrow_mut() {
            if let Some(system) = installed.as_mut() {
                let result = system.mojo_close(value);
                debug_assert_eq!(result, MOJO_LEGACY_RESULT_OK);
            }
        }
    });
}

/// The types of handle that a [`ScopedHandleBase`] can own. They all wrap a
/// `MojoHandle`, as the C++ subclasses of `Handle` do.
pub trait HandleLike: Copy {
    /// Wraps a `MojoHandle`, as the explicit C++ constructor does.
    fn from_value(value: MojoHandle) -> Self;

    /// The wrapped `MojoHandle`, as `value()`.
    fn value(&self) -> MojoHandle;

    /// `is_valid()`: the handle is not the invalid value.
    fn is_valid(&self) -> bool {
        self.value() != INVALID_HANDLE_VALUE
    }
}

/// `Handle`: a copyable wrapper of a `MojoHandle`. It does not own the handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle {
    value: MojoHandle,
}

impl Default for Handle {
    /// `Handle()`: the invalid handle.
    fn default() -> Self {
        Self {
            value: INVALID_HANDLE_VALUE,
        }
    }
}

impl Handle {
    /// `explicit Handle(MojoHandle value)`.
    pub fn new(value: MojoHandle) -> Self {
        Self { value }
    }

    /// `swap(Handle& other)`.
    pub fn swap(&mut self, other: &mut Handle) {
        std::mem::swap(&mut self.value, &mut other.value);
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.value != INVALID_HANDLE_VALUE
    }

    /// `value()`: the `MojoHandle`, which the C++ returns by const reference.
    pub fn value(&self) -> MojoHandle {
        self.value
    }

    /// `mutable_value()`.
    pub fn mutable_value(&mut self) -> &mut MojoHandle {
        &mut self.value
    }

    /// `set_value(MojoHandle value)`.
    pub fn set_value(&mut self, value: MojoHandle) {
        self.value = value;
    }

    /// `Close()`: `MojoClose` of the handle, through `system`. The handle must
    /// be valid. The value of `Handle` does not change, as in the C++.
    pub fn close(&self, system: &mut dyn MojoLegacySystem) {
        debug_assert!(self.is_valid(), "closing an invalid handle");
        let result = system.mojo_close(self.value);
        debug_assert_eq!(result, MOJO_LEGACY_RESULT_OK);
    }

    /// `QuerySignalsState()`: the signals of the handle, from `system`.
    pub fn query_signals_state(&self, system: &dyn MojoLegacySystem) -> HandleSignalsState {
        let mut mojo_state = MojoHandleSignalsState::default();
        let result = system.mojo_query_handle_signals_state(self.value, Some(&mut mojo_state));
        debug_assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        HandleSignalsState::new(mojo_state.satisfied_signals, mojo_state.satisfiable_signals)
    }
}

impl HandleLike for Handle {
    fn from_value(value: MojoHandle) -> Self {
        Self::new(value)
    }

    fn value(&self) -> MojoHandle {
        self.value
    }
}

/// `ScopedHandleBase<HandleType>`: owns a handle and closes it on drop. It is
/// move-only, as the C++ class is.
#[derive(Debug)]
pub struct ScopedHandleBase<H: HandleLike> {
    handle: H,
}

/// `ScopedHandle`: a scoped `Handle`.
pub type ScopedHandle = ScopedHandleBase<Handle>;

impl<H: HandleLike> ScopedHandleBase<H> {
    /// `explicit ScopedHandleBase(HandleType handle)`.
    pub fn new(handle: H) -> Self {
        Self { handle }
    }

    /// The explicit template constructor `ScopedHandleBase(ScopedHandleBase<
    /// CompatibleHandleType> other)`, and `From`: the handle of `other` is
    /// taken, so `other` no longer owns it.
    pub fn from_compatible<C: HandleLike>(mut other: ScopedHandleBase<C>) -> Self {
        Self::new(H::from_value(other.release().value()))
    }

    /// `get()`: the handle, which the scope still owns.
    pub fn get(&self) -> &H {
        &self.handle
    }

    /// `swap(ScopedHandleBase& other)`.
    pub fn swap(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.handle, &mut other.handle);
    }

    /// `release()`: gives the handle away, and leaves the scope with the
    /// invalid handle. The handle is not closed.
    #[must_use]
    pub fn release(&mut self) -> H {
        let invalid = H::from_value(INVALID_HANDLE_VALUE);
        std::mem::replace(&mut self.handle, invalid)
    }

    /// `reset(HandleType handle)`: closes the owned handle, then owns `handle`.
    /// `None` stands for the C++ default argument, the invalid handle.
    pub fn reset(&mut self, handle: Option<H>) {
        self.close_if_necessary();
        self.handle = handle.unwrap_or_else(|| H::from_value(INVALID_HANDLE_VALUE));
    }

    /// `is_valid()`, which the C++ also gives as `explicit operator bool`.
    pub fn is_valid(&self) -> bool {
        self.handle.is_valid()
    }

    /// `CloseIfNecessary()`: closes the handle if it is valid. The handle is
    /// closed through the Mojo system of this thread.
    fn close_if_necessary(&mut self) {
        if self.handle.is_valid() {
            close_through_installed_system(self.handle.value());
        }
    }
}

impl<H: HandleLike> Default for ScopedHandleBase<H> {
    /// `ScopedHandleBase()`: owns the invalid handle.
    fn default() -> Self {
        Self::new(H::from_value(INVALID_HANDLE_VALUE))
    }
}

impl<H: HandleLike> Deref for ScopedHandleBase<H> {
    type Target = H;

    /// `operator->`: the handle, which must be valid.
    fn deref(&self) -> &H {
        debug_assert!(self.handle.is_valid(), "the scoped handle is invalid");
        &self.handle
    }
}

impl<H: HandleLike> PartialEq for ScopedHandleBase<H> {
    /// `operator==`: compares the wrapped values.
    fn eq(&self, other: &Self) -> bool {
        self.handle.value() == other.handle.value()
    }
}

impl<H: HandleLike> Eq for ScopedHandleBase<H> {}

impl<H: HandleLike> Drop for ScopedHandleBase<H> {
    /// `~ScopedHandleBase()`.
    fn drop(&mut self) {
        self.close_if_necessary();
    }
}

/// `MakeScopedHandle(HandleType handle)`.
pub fn make_scoped_handle<H: HandleLike>(handle: H) -> ScopedHandleBase<H> {
    ScopedHandleBase::new(handle)
}

/// `Close(ScopedHandleBase<HandleType>)`: takes the scoper, which closes its
/// handle when it goes out of scope.
pub fn close<H: HandleLike>(_handle: ScopedHandleBase<H>) {}

/// `CloseRaw(Handle handle)`: `MojoClose` of `handle`, through `system`. The
/// result is returned, not checked.
pub fn close_raw(handle: Handle, system: &mut dyn MojoLegacySystem) -> MojoResult {
    system.mojo_close(handle.value())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s1::mojo_types::{
        MojoInitializeOptions, MojoShutdownOptions, MojoTimeTicks,
        MOJO_LEGACY_HANDLE_SIGNAL_READABLE, MOJO_LEGACY_HANDLE_SIGNAL_WRITABLE,
        MOJO_LEGACY_RESULT_FAILED_PRECONDITION, MOJO_LEGACY_RESULT_UNIMPLEMENTED,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A Mojo system that records the handles it closes, and gives a fixed
    /// signals state.
    struct FakeSystem {
        closed: Rc<RefCell<Vec<MojoHandle>>>,
        close_result: MojoResult,
        signals: MojoHandleSignalsState,
    }

    impl FakeSystem {
        fn new(closed: Rc<RefCell<Vec<MojoHandle>>>) -> Self {
            Self {
                closed,
                close_result: MOJO_LEGACY_RESULT_OK,
                signals: MojoHandleSignalsState::default(),
            }
        }
    }

    impl MojoLegacySystem for FakeSystem {
        fn mojo_initialize(&mut self, _options: Option<&MojoInitializeOptions>) -> MojoResult {
            MOJO_LEGACY_RESULT_UNIMPLEMENTED
        }

        fn mojo_shutdown(&mut self, _options: Option<&MojoShutdownOptions>) -> MojoResult {
            MOJO_LEGACY_RESULT_UNIMPLEMENTED
        }

        fn mojo_get_time_ticks_now(&self) -> MojoTimeTicks {
            0
        }

        fn mojo_close(&mut self, handle: MojoHandle) -> MojoResult {
            self.closed.borrow_mut().push(handle);
            self.close_result
        }

        fn mojo_query_handle_signals_state(
            &self,
            _handle: MojoHandle,
            signals_state: Option<&mut MojoHandleSignalsState>,
        ) -> MojoResult {
            if let Some(state) = signals_state {
                *state = self.signals;
            }
            MOJO_LEGACY_RESULT_OK
        }
    }

    /// Installs a fake system on this thread and returns the list of closed
    /// handles. The system is removed when the test ends.
    fn install(closed: &Rc<RefCell<Vec<MojoHandle>>>) {
        set_mojo_system(Some(Box::new(FakeSystem::new(closed.clone()))));
    }

    fn uninstall() {
        set_mojo_system(None);
    }

    #[test]
    fn default_handle_is_invalid_and_wraps_the_value() {
        let handle = Handle::default();
        assert!(!handle.is_valid());
        assert_eq!(handle.value(), MOJO_LEGACY_HANDLE_INVALID);
        let mut handle = Handle::new(5);
        assert!(handle.is_valid());
        assert_eq!(handle.value(), 5);
        *handle.mutable_value() = 6;
        assert_eq!(handle.value(), 6);
        handle.set_value(MOJO_LEGACY_HANDLE_INVALID);
        assert!(!handle.is_valid());
    }

    #[test]
    fn swap_exchanges_the_values() {
        let mut first = Handle::new(1);
        let mut second = Handle::new(2);
        first.swap(&mut second);
        assert_eq!(first.value(), 2);
        assert_eq!(second.value(), 1);
    }

    #[test]
    fn handles_order_and_compare_by_value() {
        assert!(Handle::new(1) < Handle::new(2));
        assert_eq!(Handle::new(3), Handle::new(3));
        assert_ne!(Handle::new(3), Handle::new(4));
    }

    #[test]
    fn explicit_close_and_close_raw_call_the_system() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        let mut system = FakeSystem::new(closed.clone());
        Handle::new(7).close(&mut system);
        assert_eq!(*closed.borrow(), vec![7]);
        system.close_result = MOJO_LEGACY_RESULT_FAILED_PRECONDITION;
        assert_eq!(
            close_raw(Handle::new(8), &mut system),
            MOJO_LEGACY_RESULT_FAILED_PRECONDITION
        );
        assert_eq!(*closed.borrow(), vec![7, 8]);
    }

    #[test]
    fn query_signals_state_reads_the_system_state() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        let mut system = FakeSystem::new(closed);
        system.signals = MojoHandleSignalsState {
            satisfied_signals: MOJO_LEGACY_HANDLE_SIGNAL_READABLE,
            satisfiable_signals: MOJO_LEGACY_HANDLE_SIGNAL_READABLE
                | MOJO_LEGACY_HANDLE_SIGNAL_WRITABLE,
        };
        let state = Handle::new(9).query_signals_state(&system);
        assert!(state.readable());
        assert!(!state.writable());
        assert!(state.can_satisfy_any(MOJO_LEGACY_HANDLE_SIGNAL_WRITABLE));
    }

    #[test]
    fn dropping_a_valid_scope_closes_its_handle() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        install(&closed);
        {
            let scoped: ScopedHandle = make_scoped_handle(Handle::new(11));
            assert!(scoped.is_valid());
            assert_eq!(scoped.value(), 11);
        }
        uninstall();
        assert_eq!(*closed.borrow(), vec![11]);
    }

    #[test]
    fn dropping_an_invalid_scope_closes_nothing() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        install(&closed);
        {
            let scoped: ScopedHandle = ScopedHandle::default();
            assert!(!scoped.is_valid());
        }
        uninstall();
        assert!(closed.borrow().is_empty());
    }

    #[test]
    fn release_gives_the_handle_away_without_closing_it() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        install(&closed);
        let mut scoped = ScopedHandle::new(Handle::new(12));
        let released = scoped.release();
        assert_eq!(released.value(), 12);
        assert!(!scoped.is_valid());
        drop(scoped);
        uninstall();
        assert!(closed.borrow().is_empty());
    }

    #[test]
    fn reset_closes_the_old_handle_and_keeps_the_new_one() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        install(&closed);
        let mut scoped = ScopedHandle::new(Handle::new(13));
        scoped.reset(Some(Handle::new(14)));
        assert_eq!(*closed.borrow(), vec![13]);
        assert_eq!(scoped.value(), 14);
        scoped.reset(None);
        assert_eq!(*closed.borrow(), vec![13, 14]);
        assert!(!scoped.is_valid());
        uninstall();
    }

    #[test]
    fn from_compatible_takes_the_handle_of_the_other_scope() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        install(&closed);
        let source = ScopedHandleBase::new(Handle::new(15));
        let taken: ScopedHandleBase<Handle> = ScopedHandleBase::from_compatible(source);
        assert_eq!(taken.value(), 15);
        // The source no longer owns the handle, and closing happens once.
        assert!(closed.borrow().is_empty());
        drop(taken);
        uninstall();
        assert_eq!(*closed.borrow(), vec![15]);
    }

    #[test]
    fn scoped_handles_compare_by_value() {
        let first = ScopedHandle::new(Handle::new(16));
        let same = ScopedHandle::new(Handle::new(16));
        let other = ScopedHandle::new(Handle::new(17));
        assert!(first == same);
        assert!(first != other);
    }

    #[test]
    fn close_takes_the_scope_and_closes_it() {
        let closed = Rc::new(RefCell::new(Vec::new()));
        install(&closed);
        close(ScopedHandle::new(Handle::new(18)));
        uninstall();
        assert_eq!(*closed.borrow(), vec![18]);
    }

    #[test]
    fn scope_without_an_installed_system_does_not_fail() {
        uninstall();
        let scoped = ScopedHandle::new(Handle::new(19));
        drop(scoped);
    }
}

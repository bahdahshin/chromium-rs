// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::GlibOnceCallback` and `ui::WrapGlibOnceCallback`: one-shot callbacks
//! that GLib and GTK call with an opaque `gpointer user_data`. Port of
//! `ui/base/glib/glib_callback.h`.
//!
//! The C++ passes a C function pointer to GLib, and GLib passes the
//! `user_data` back to it. Rust has no such pointer without `unsafe`, so this
//! port keeps the callback in a registry, and the `user_data` is a handle
//! into it (never 0, which stands for a null pointer):
//!
//! - [`wrap_glib_once_callback`] stores the callback and returns the handle,
//!   the [`GDestroyNotify`] and the [`GlibOnceCallbackThunk`].
//! - [`GlibOnceCallbackThunk::invoke`] takes the callback out of the registry
//!   and runs it once. The C++ thunk takes the `user_data` at the position of
//!   the `gpointer` in the C signature. Here the handle is always the first
//!   argument, and the other arguments follow as one tuple.
//! - [`destroy_glib_callback`] drops the callback if it has not run. Its
//!   captured values are dropped at that point, as in the C++.
//!
//! The registry is per thread, so a callback must run on the thread that
//! wrapped it. The C++ does not have this limit.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicUsize, Ordering};

/// `gpointer`: an opaque handle that GLib passes back. 0 is the null pointer.
pub type Gpointer = usize;

/// `GDestroyNotify`: frees the data behind a `gpointer`.
pub type GDestroyNotify = fn(Gpointer);

/// A boxed one-shot callback, the `base::OnceCallback` of this port.
pub type OnceCallbackBox<Ret, Args> = Box<dyn FnOnce(Args) -> Ret>;

thread_local! {
    static REGISTRY: RefCell<HashMap<Gpointer, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

/// The C function that GLib calls. It takes the handle of the registry and
/// the callback arguments. Returns `None` when the callback has already run or
/// was destroyed.
pub struct GlibOnceCallbackThunk<Ret, Args> {
    _marker: PhantomData<fn(Args) -> Ret>,
}

impl<Ret: 'static, Args: 'static> GlibOnceCallbackThunk<Ret, Args> {
    /// Runs the callback that `user_data` names, once. Returns `None` if that
    /// callback has already run or was destroyed, or if `user_data` was made
    /// for another callback type.
    pub fn invoke(&self, user_data: Gpointer, args: Args) -> Option<Ret> {
        let entry = REGISTRY.with(|registry| {
            let mut registry = registry.borrow_mut();
            // Only remove the entry when it has the right type, so that a
            // wrong type does not destroy the callback.
            let is_right_type = registry
                .get(&user_data)
                .is_some_and(|boxed| boxed.is::<OnceCallbackBox<Ret, Args>>());
            if is_right_type {
                registry.remove(&user_data)
            } else {
                None
            }
        })?;
        // The borrow of the registry is released before the callback runs, so
        // that the callback may wrap or destroy other callbacks.
        let callback = entry.downcast::<OnceCallbackBox<Ret, Args>>().ok()?;
        Some((*callback)(args))
    }
}

impl<Ret, Args> Clone for GlibOnceCallbackThunk<Ret, Args> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Ret, Args> Copy for GlibOnceCallbackThunk<Ret, Args> {}

/// `ui::GlibOnceCallback`: the thunk, the handle of the callback and the
/// function that frees it.
pub struct GlibOnceCallback<Ret, Args> {
    /// The function that GLib calls.
    pub callback: GlibOnceCallbackThunk<Ret, Args>,
    /// The `user_data` to pass with `callback`.
    pub user_data: Gpointer,
    /// Frees `user_data` if the callback never runs.
    pub destroy: GDestroyNotify,
}

/// `ui::WrapGlibOnceCallback`: stores `callback` and returns what GLib needs to
/// call it once. The callback is destroyed by `destroy` or after it runs.
pub fn wrap_glib_once_callback<Ret, Args>(
    callback: OnceCallbackBox<Ret, Args>,
) -> GlibOnceCallback<Ret, Args>
where
    Ret: 'static,
    Args: 'static,
{
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let boxed: Box<dyn Any> = Box::new(callback);
    REGISTRY.with(|registry| {
        registry.borrow_mut().insert(handle, boxed);
    });
    GlibOnceCallback {
        callback: GlibOnceCallbackThunk {
            _marker: PhantomData,
        },
        user_data: handle,
        destroy: destroy_glib_callback,
    }
}

/// The destroy function of [`wrap_glib_once_callback`]. Drops the callback
/// that `user_data` names, if it has not run. Does nothing for a handle that
/// is not in the registry.
pub fn destroy_glib_callback(user_data: Gpointer) {
    // The removed value is dropped after the borrow ends, because dropping
    // captured values may run code that wraps or destroys callbacks.
    let removed = REGISTRY.with(|registry| registry.borrow_mut().remove(&user_data));
    drop(removed);
}

/// `ui::CallGlibWithCallback`: wraps `callback` and calls `func` with the
/// `leading` arguments, the thunk, the handle and the destroy function.
/// Returns what `func` returns.
pub fn call_glib_with_callback<FuncRet, Leading, Ret, Args, F>(
    func: F,
    callback: OnceCallbackBox<Ret, Args>,
    leading: Leading,
) -> FuncRet
where
    F: FnOnce(Leading, GlibOnceCallbackThunk<Ret, Args>, Gpointer, GDestroyNotify) -> FuncRet,
    Ret: 'static,
    Args: 'static,
{
    let wrapped = wrap_glib_once_callback(callback);
    func(
        leading,
        wrapped.callback,
        wrapped.user_data,
        wrapped.destroy,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::{Rc, Weak};

    /// Sets a flag when it is dropped, like `base::ScopedClosureRunner`.
    struct Runner(Rc<Cell<bool>>);

    impl Drop for Runner {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }

    struct DummyPrintJob;

    struct GError;

    #[derive(Default)]
    struct Receiver {
        called: Rc<Cell<bool>>,
        last_job: Option<Rc<DummyPrintJob>>,
        last_error: Option<Rc<GError>>,
    }

    impl Receiver {
        fn on_completed(&mut self, job: Rc<DummyPrintJob>, error: Option<Rc<GError>>) {
            self.called.set(true);
            self.last_job = Some(job);
            self.last_error = error;
        }

        fn clear_pointers(&mut self) {
            self.last_job = None;
            self.last_error = None;
        }
    }

    type OnCompletedArgs = (Rc<DummyPrintJob>, Option<Rc<GError>>);

    /// Makes a callback that calls `receiver` while it is alive.
    fn receiver_callback(
        receiver: &Rc<std::cell::RefCell<Receiver>>,
    ) -> OnceCallbackBox<(), OnCompletedArgs> {
        let weak: Weak<std::cell::RefCell<Receiver>> = Rc::downgrade(receiver);
        Box::new(move |(job, error): OnCompletedArgs| {
            if let Some(receiver) = weak.upgrade() {
                receiver.borrow_mut().on_completed(job, error);
            }
        })
    }

    #[test]
    fn trailing_user_data() {
        let resource_destroyed = Rc::new(Cell::new(false));
        let guard = Runner(Rc::clone(&resource_destroyed));
        let wrapped = wrap_glib_once_callback::<i32, (i32, String)>(Box::new(
            move |(x, s): (i32, String)| {
                let _guard = guard;
                x + s.len() as i32
            },
        ));
        assert_ne!(wrapped.user_data, 0);
        assert!(!resource_destroyed.get());
        assert_eq!(
            wrapped
                .callback
                .invoke(wrapped.user_data, (10, "glib".to_string())),
            Some(14)
        );
        assert!(resource_destroyed.get());
        (wrapped.destroy)(wrapped.user_data);
    }

    #[test]
    fn middle_user_data() {
        let receiver = Rc::new(std::cell::RefCell::new(Receiver::default()));
        let called = Rc::clone(&receiver.borrow().called);
        let job = Rc::new(DummyPrintJob);
        let error = Rc::new(GError);
        let wrapped = wrap_glib_once_callback(receiver_callback(&receiver));
        wrapped.callback.invoke(
            wrapped.user_data,
            (Rc::clone(&job), Some(Rc::clone(&error))),
        );
        (wrapped.destroy)(wrapped.user_data);
        assert!(called.get());
        let recorded = receiver.borrow();
        assert!(recorded
            .last_job
            .as_ref()
            .is_some_and(|j| Rc::ptr_eq(j, &job)));
        assert!(recorded
            .last_error
            .as_ref()
            .is_some_and(|e| Rc::ptr_eq(e, &error)));
        drop(recorded);
        receiver.borrow_mut().clear_pointers();
    }

    #[test]
    fn zero_args_g_source_func() {
        let invoked = Rc::new(Cell::new(false));
        let ran = Rc::clone(&invoked);
        // G_SOURCE_REMOVE is FALSE, which is 0.
        let wrapped = wrap_glib_once_callback::<i32, ()>(Box::new(move |()| {
            ran.set(true);
            0
        }));
        assert_eq!(wrapped.callback.invoke(wrapped.user_data, ()), Some(0));
        assert!(invoked.get());
        (wrapped.destroy)(wrapped.user_data);
    }

    #[test]
    fn destroyed_without_invocation() {
        let invoked = Rc::new(Cell::new(false));
        let resource_destroyed = Rc::new(Cell::new(false));
        let guard = Runner(Rc::clone(&resource_destroyed));
        let ran = Rc::clone(&invoked);
        let wrapped = wrap_glib_once_callback::<(), ()>(Box::new(move |()| {
            let _guard = guard;
            ran.set(true);
        }));
        assert!(!resource_destroyed.get());
        // Simulate GLib cancelling and freeing `user_data` without calling back.
        (wrapped.destroy)(wrapped.user_data);
        assert!(!invoked.get());
        assert!(resource_destroyed.get());
        // The callback is gone, so a later invocation does nothing.
        assert_eq!(wrapped.callback.invoke(wrapped.user_data, ()), None);
    }

    #[test]
    fn weak_ptr_invalidated_before_invocation() {
        let receiver = Rc::new(std::cell::RefCell::new(Receiver::default()));
        let called = Rc::clone(&receiver.borrow().called);
        let job = Rc::new(DummyPrintJob);
        let wrapped = wrap_glib_once_callback(receiver_callback(&receiver));
        // Invalidate the weak pointers by dropping the only strong reference.
        drop(receiver);
        wrapped
            .callback
            .invoke(wrapped.user_data, (Rc::clone(&job), None));
        (wrapped.destroy)(wrapped.user_data);
        assert!(!called.get());
    }

    #[test]
    fn a_handle_runs_only_once() {
        let runs = Rc::new(Cell::new(0));
        let counter = Rc::clone(&runs);
        let wrapped = wrap_glib_once_callback::<(), ()>(Box::new(move |()| {
            counter.set(counter.get() + 1);
        }));
        assert_eq!(wrapped.callback.invoke(wrapped.user_data, ()), Some(()));
        assert_eq!(wrapped.callback.invoke(wrapped.user_data, ()), None);
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn call_glib_with_callback_invokes() {
        let receiver = Rc::new(std::cell::RefCell::new(Receiver::default()));
        let called = Rc::clone(&receiver.borrow().called);
        let job = Rc::new(DummyPrintJob);
        let returned_job = Rc::clone(&job);
        // The fake sends the job and completes at once, like
        // FakeSendAndComplete.
        call_glib_with_callback(
            |job: Rc<DummyPrintJob>,
             callback: GlibOnceCallbackThunk<(), OnCompletedArgs>,
             user_data: Gpointer,
             destroy: GDestroyNotify| {
                callback.invoke(user_data, (job, None));
                destroy(user_data);
            },
            receiver_callback(&receiver),
            returned_job,
        );
        assert!(called.get());
        let recorded = receiver.borrow();
        assert!(recorded
            .last_job
            .as_ref()
            .is_some_and(|j| Rc::ptr_eq(j, &job)));
        assert!(recorded.last_error.is_none());
        drop(recorded);
        receiver.borrow_mut().clear_pointers();
    }

    #[test]
    fn call_glib_with_callback_destroys_without_invocation() {
        let invoked = Rc::new(Cell::new(false));
        let resource_destroyed = Rc::new(Cell::new(false));
        let guard = Runner(Rc::clone(&resource_destroyed));
        let ran = Rc::clone(&invoked);
        // The fake cancels the request and frees `user_data` without calling
        // back, like FakeCancel.
        let result = call_glib_with_callback(
            |(value, name): (i32, String),
             _callback: GlibOnceCallbackThunk<(), ()>,
             user_data: Gpointer,
             destroy: GDestroyNotify| {
                destroy(user_data);
                value + name.len() as i32
            },
            Box::new(move |()| {
                let _guard = guard;
                ran.set(true);
            }),
            (10, "glib".to_string()),
        );
        assert_eq!(result, 14);
        assert!(!invoked.get());
        assert!(resource_destroyed.get());
    }
}

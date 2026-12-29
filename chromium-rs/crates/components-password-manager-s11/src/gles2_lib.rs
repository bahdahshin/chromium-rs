// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/client/gles2_lib.h` and `.cc`.
//!
//! The C++ library looks up GL functions in a table that the build generates
//! (`g_gles2_function_table`). That table is not in the source tree, so the
//! embedder gives it with [`set_function_table`]. The table is a slice with no
//! terminating null entry.
//!
//! The C++ keeps the current GL context in a thread-local slot, as an integer
//! that is a pointer. Here the slot holds the context itself, in a
//! thread-local `Rc`, so no raw pointer is kept. The slot is per thread, as in
//! C++.
//!
//! Differences from the C++:
//! - `Initialize` and `Terminate` record whether the library is initialized.
//!   The thread-local key of the C++ is not allocated, since the slot is a
//!   Rust thread-local. `Terminate` clears the context of the calling thread
//!   only; C++ frees the key, which drops the context of every thread.
//! - `GetGLFunctionPointer` returns `None` where C++ returns `nullptr`.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

/// `gles2::GLES2FunctionPointer`. The C++ type is a `void (GL_APIENTRY *)(void)`.
/// Here it is a plain function pointer, which the caller casts to the GL
/// function type it needs.
pub type GLES2FunctionPointer = fn();

/// `gles2::NameToFunc`: one entry of the function table.
#[derive(Clone, Copy)]
pub struct NameToFunc {
    /// The name of the GL function, for example `glClear`.
    pub name: &'static str,
    /// The function.
    pub func: GLES2FunctionPointer,
}

/// `g_gles2_function_table`: the table that the build generates. Empty until
/// the embedder gives it.
static FUNCTION_TABLE: RwLock<&'static [NameToFunc]> = RwLock::new(&[]);

/// Whether [`initialize`] has run and [`terminate`] has not.
static INITIALIZED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// `g_gl_context_key`: the current GL context of this thread. The context
    /// is kept as `Any`, since `GLES2Interface` has generic methods and is not
    /// dyn compatible. [`get_gl_context`] downcasts it.
    static GL_CONTEXT: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// Gives the generated function table of the library.
pub fn set_function_table(table: &'static [NameToFunc]) {
    let mut guard = FUNCTION_TABLE
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = table;
}

/// `gles2::Initialize()`.
pub fn initialize() {
    INITIALIZED.store(true, Ordering::SeqCst);
}

/// `gles2::Terminate()`. It clears the context of the calling thread.
pub fn terminate() {
    INITIALIZED.store(false, Ordering::SeqCst);
    GL_CONTEXT.with(|slot| *slot.borrow_mut() = None);
}

/// Whether the library is initialized.
pub fn is_initialized() -> bool {
    INITIALIZED.load(Ordering::SeqCst)
}

/// `gles2::GetGLContext()`: the GL context of this thread, if one is set and
/// it has the type `T`. `T` is the `GLES2Interface` implementation that was
/// given to [`set_gl_context`].
pub fn get_gl_context<T: Any>() -> Option<Rc<T>> {
    let context = GL_CONTEXT.with(|slot| slot.borrow().clone())?;
    context.downcast::<T>().ok()
}

/// `gles2::SetGLContext(impl)`: sets the GL context of this thread. `None`
/// clears it.
pub fn set_gl_context<T: Any>(context: Option<Rc<T>>) {
    let erased: Option<Rc<dyn Any>> = context.map(|context| context as Rc<dyn Any>);
    GL_CONTEXT.with(|slot| *slot.borrow_mut() = erased);
}

/// `gles2::GetGLFunctionPointer(name)`: the function with `name` in the
/// function table, or `None`.
pub fn get_gl_function_pointer(name: &str) -> Option<GLES2FunctionPointer> {
    let table = FUNCTION_TABLE
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    table
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.func)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    static FIRST_CALLS: AtomicUsize = AtomicUsize::new(0);
    static SECOND_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn first_function() {
        FIRST_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    fn second_function() {
        SECOND_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    static TABLE: [NameToFunc; 2] = [
        NameToFunc {
            name: "glFirst",
            func: first_function,
        },
        NameToFunc {
            name: "glSecond",
            func: second_function,
        },
    ];

    #[test]
    fn looks_up_functions_in_the_table() {
        set_function_table(&TABLE);
        let first = get_gl_function_pointer("glFirst").expect("glFirst is in the table");
        first();
        assert_eq!(FIRST_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(SECOND_CALLS.load(Ordering::SeqCst), 0);
        let second = get_gl_function_pointer("glSecond").expect("glSecond is in the table");
        second();
        assert_eq!(SECOND_CALLS.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn unknown_name_gives_none() {
        set_function_table(&TABLE);
        assert!(get_gl_function_pointer("glMissing").is_none());
        assert!(get_gl_function_pointer("glfirst").is_none());
        assert!(get_gl_function_pointer("").is_none());
    }

    #[test]
    fn context_is_set_read_and_cleared_by_terminate() {
        assert!(get_gl_context::<u32>().is_none());
        set_gl_context(Some(Rc::new(7u32)));
        assert_eq!(get_gl_context::<u32>().as_deref(), Some(&7));
        // A context of another type is not returned.
        assert!(get_gl_context::<i64>().is_none());
        set_gl_context::<u32>(None);
        assert!(get_gl_context::<u32>().is_none());

        initialize();
        assert!(is_initialized());
        set_gl_context(Some(Rc::new(9u32)));
        terminate();
        assert!(!is_initialized());
        assert!(get_gl_context::<u32>().is_none());
    }

    #[test]
    fn context_is_per_thread() {
        set_gl_context(Some(Rc::new(3u32)));
        let other_thread = std::thread::spawn(|| get_gl_context::<u32>().is_none())
            .join()
            .unwrap_or(false);
        assert!(other_thread);
        assert_eq!(get_gl_context::<u32>().as_deref(), Some(&3));
        set_gl_context::<u32>(None);
    }
}

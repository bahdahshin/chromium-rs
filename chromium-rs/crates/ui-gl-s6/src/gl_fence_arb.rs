// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_fence_arb.h` and `ui/gl/gl_fence_arb.cc`.
//!
//! `GLFenceARB` is a fence made with `glFenceSync`. The GL calls are the trait
//! [`GlFenceFunctions`], which the caller supplies. Its implementation has the
//! GL constants of the C++ calls: `GL_SYNC_GPU_COMMANDS_COMPLETE`,
//! `GL_SYNC_FLUSH_COMMANDS_BIT` and `GL_TIMEOUT_IGNORED`. The result of
//! `glClientWaitSync` is given as a [`SyncWaitResult`].

use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;

use ui_gl_s1::gl_context::GlContext;
use ui_gl_s3::gl_fence::GlFence;

/// The result of `glClientWaitSync`. The implementation maps the GL values
/// `GL_WAIT_FAILED` and `GL_TIMEOUT_EXPIRED` to the first two variants. Every
/// other value is `ConditionSatisfied`, which is what `HasCompleted()` takes as
/// completed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncWaitResult {
    ConditionSatisfied,
    AlreadySignaled,
    TimeoutExpired,
    WaitFailed,
}

/// The GL calls that `GLFenceARB` makes. Each method is the GL call of the same
/// name in the C++ code, with the constants written into its implementation.
pub trait GlFenceFunctions {
    /// `glFlush()`.
    fn flush(&self);

    /// `glGetError()`: the next error, or `None` when there is none.
    fn take_error(&self) -> Option<u32>;

    /// `glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0)`. Returns the sync object,
    /// which is 0 when it could not be made.
    fn fence_sync(&self) -> usize;

    /// `glIsSync(sync) == GL_TRUE`.
    fn is_sync(&self, sync: usize) -> bool;

    /// `glClientWaitSync(sync, 0, 0)`: a poll that does not wait.
    fn client_wait_sync_poll(&self, sync: usize) -> SyncWaitResult;

    /// `glClientWaitSync(sync, GL_SYNC_FLUSH_COMMANDS_BIT, GL_TIMEOUT_IGNORED)`.
    fn client_wait_sync_flush(&self, sync: usize) -> SyncWaitResult;

    /// `glWaitSync(sync, 0, GL_TIMEOUT_IGNORED)`.
    fn wait_sync(&self, sync: usize);

    /// `glDeleteSync(sync)`.
    fn delete_sync(&self, sync: usize);
}

/// `GetGLErrors()`: clears and collects all current GL errors, each as
/// `0x<hex> `.
fn get_gl_errors(gl: &dyn GlFenceFunctions) -> String {
    let mut accumulated_errors = String::new();
    while let Some(error) = gl.take_error() {
        // Writing to a String does not fail.
        let _ = write!(accumulated_errors, "0x{error:x} ");
    }
    accumulated_errors
}

/// `GLFenceARB`: a fence made with `glFenceSync`.
///
/// A sync of 0 means there is no fence. The C++ `Invalidate()` sets it to 0.
pub struct GlFenceArb {
    gl: Rc<dyn GlFenceFunctions>,
    sync: Cell<usize>,
}

impl GlFenceArb {
    /// Makes a fence and flushes the commands, as the C++ constructor does.
    pub fn new(gl: Rc<dyn GlFenceFunctions>) -> Self {
        let sync = gl.fence_sync();
        debug_assert!(gl.is_sync(sync));
        gl.flush();
        Self {
            gl,
            sync: Cell::new(sync),
        }
    }

    /// `HandleClientWaitFailure()`: a failed wait with a context that has lost
    /// its graphics reset status only logs the errors. Otherwise the process
    /// is stopped with the GL errors, as `LOG(FATAL)` does.
    ///
    /// The log line of the C++ `LOG(ERROR)` is not ported.
    fn handle_client_wait_failure(&self) {
        let context: Option<Rc<GlContext>> = GlContext::get_current();
        debug_assert!(context.is_some());
        let Some(context) = context else {
            panic!("Failed to wait for GLFence; there is no current GL context");
        };
        let errors = get_gl_errors(self.gl.as_ref());
        if context.check_sticky_graphics_reset_status() != 0 {
            // The C++ logs "context was lost" with these errors.
            return;
        }
        // There is no way to report these failures to the caller, and some
        // callers are deep in the stack. The C++ ends the process here.
        panic!("Failed to wait for GLFence. Error code: {errors}");
    }
}

impl GlFence for GlFenceArb {
    /// `HasCompleted()`: a failed wait makes the fence not completed.
    fn has_completed(&self) -> bool {
        let sync = self.sync.get();
        // The fence could not be made, so it is completed.
        if sync == 0 {
            return true;
        }
        debug_assert!(self.gl.is_sync(sync));
        match self.gl.client_wait_sync_poll(sync) {
            SyncWaitResult::WaitFailed => {
                self.handle_client_wait_failure();
                false
            }
            SyncWaitResult::TimeoutExpired => false,
            SyncWaitResult::ConditionSatisfied | SyncWaitResult::AlreadySignaled => true,
        }
    }

    fn client_wait(&self) {
        let sync = self.sync.get();
        debug_assert!(self.gl.is_sync(sync));
        let result = self.gl.client_wait_sync_flush(sync);
        debug_assert_ne!(result, SyncWaitResult::TimeoutExpired);
        if result == SyncWaitResult::WaitFailed {
            self.handle_client_wait_failure();
        }
    }

    fn server_wait(&self) {
        let sync = self.sync.get();
        debug_assert!(self.gl.is_sync(sync));
        self.gl.wait_sync(sync);
    }

    fn invalidate(&self) {
        self.sync.set(0);
    }
}

impl Drop for GlFenceArb {
    fn drop(&mut self) {
        let sync = self.sync.get();
        if sync != 0 {
            debug_assert!(self.gl.is_sync(sync));
            self.gl.delete_sync(sync);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A GL that records the calls and has the sync signaled.
    struct FakeGl {
        calls: RefCell<Vec<&'static str>>,
        poll_result: SyncWaitResult,
        errors: RefCell<Vec<u32>>,
    }

    impl FakeGl {
        fn new(poll_result: SyncWaitResult) -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
                poll_result,
                errors: RefCell::new(Vec::new()),
            }
        }
    }

    impl GlFenceFunctions for FakeGl {
        fn flush(&self) {
            self.calls.borrow_mut().push("flush");
        }
        fn take_error(&self) -> Option<u32> {
            let mut errors = self.errors.borrow_mut();
            if errors.is_empty() {
                None
            } else {
                Some(errors.remove(0))
            }
        }
        fn fence_sync(&self) -> usize {
            self.calls.borrow_mut().push("fence_sync");
            7
        }
        fn is_sync(&self, sync: usize) -> bool {
            sync != 0
        }
        fn client_wait_sync_poll(&self, _sync: usize) -> SyncWaitResult {
            self.calls.borrow_mut().push("poll");
            self.poll_result
        }
        fn client_wait_sync_flush(&self, _sync: usize) -> SyncWaitResult {
            self.calls.borrow_mut().push("client_wait");
            SyncWaitResult::ConditionSatisfied
        }
        fn wait_sync(&self, _sync: usize) {
            self.calls.borrow_mut().push("wait");
        }
        fn delete_sync(&self, _sync: usize) {
            self.calls.borrow_mut().push("delete");
        }
    }

    #[test]
    fn construction_makes_sync_and_flushes() {
        let gl = Rc::new(FakeGl::new(SyncWaitResult::ConditionSatisfied));
        let fence = GlFenceArb::new(gl.clone());
        assert_eq!(*gl.calls.borrow(), vec!["fence_sync", "flush"]);
        assert!(fence.has_completed());
    }

    #[test]
    fn timeout_is_not_completed() {
        let gl = Rc::new(FakeGl::new(SyncWaitResult::TimeoutExpired));
        let fence = GlFenceArb::new(gl.clone());
        assert!(!fence.has_completed());
    }

    #[test]
    fn invalidated_fence_is_not_deleted() {
        let gl = Rc::new(FakeGl::new(SyncWaitResult::ConditionSatisfied));
        let fence = GlFenceArb::new(gl.clone());
        fence.invalidate();
        drop(fence);
        assert!(!gl.calls.borrow().contains(&"delete"));
    }

    #[test]
    fn drop_deletes_sync() {
        let gl = Rc::new(FakeGl::new(SyncWaitResult::ConditionSatisfied));
        let fence = GlFenceArb::new(gl.clone());
        drop(fence);
        assert_eq!(gl.calls.borrow().last(), Some(&"delete"));
    }

    #[test]
    fn server_wait_waits_on_sync() {
        let gl = Rc::new(FakeGl::new(SyncWaitResult::ConditionSatisfied));
        let fence = GlFenceArb::new(gl.clone());
        fence.server_wait();
        assert!(gl.calls.borrow().contains(&"wait"));
    }

    #[test]
    fn get_gl_errors_collects_hex_and_clears() {
        let gl = FakeGl::new(SyncWaitResult::ConditionSatisfied);
        gl.errors.borrow_mut().extend([0x0502, 0x0506]);
        assert_eq!(get_gl_errors(&gl), "0x502 0x506 ");
        assert_eq!(get_gl_errors(&gl), "");
    }
}

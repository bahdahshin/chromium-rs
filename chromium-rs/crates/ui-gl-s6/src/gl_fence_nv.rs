// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_fence_nv.h` and `ui/gl/gl_fence_nv.cc`.
//!
//! `GLFenceNV` is a fence of the `GL_NV_fence` extension. The GL calls are the
//! trait [`GlFenceNvFunctions`], which the caller supplies. Its implementation
//! has the constant `GL_ALL_COMPLETED_NV` of `glSetFenceNV`.

use std::cell::Cell;
use std::rc::Rc;

use ui_gl_s3::gl_fence::GlFence;

/// The GL calls that `GLFenceNV` makes. Each method is the GL call of the same
/// name in the C++ code.
pub trait GlFenceNvFunctions {
    /// `glFlush()`.
    fn flush(&self);

    /// `glGenFencesNV(1, &fence)`: returns the new fence name.
    fn gen_fence(&self) -> u32;

    /// `glSetFenceNV(fence, GL_ALL_COMPLETED_NV)`.
    fn set_fence_all_completed(&self, fence: u32);

    /// `glIsFenceNV(fence)`.
    fn is_fence(&self, fence: u32) -> bool;

    /// `glTestFenceNV(fence)`: whether the fence has completed.
    fn test_fence(&self, fence: u32) -> bool;

    /// `glFinishFenceNV(fence)`: waits until the fence has completed.
    fn finish_fence(&self, fence: u32);

    /// `glDeleteFencesNV(1, &fence)`.
    fn delete_fence(&self, fence: u32);
}

/// `GLFenceNV`: a fence of `GL_NV_fence`.
///
/// A fence of 0 means there is no fence. The C++ `Invalidate()` sets it to 0.
pub struct GlFenceNv {
    gl: Rc<dyn GlFenceNvFunctions>,
    fence: Cell<u32>,
}

impl GlFenceNv {
    /// Generates a fence and resets it to the completed state, as the C++
    /// constructor does.
    ///
    /// The C++ comment about `glTestFenceNV` before `glSetFenceNV` is kept in
    /// the GL implementation, which is outside this file.
    pub fn new(gl: Rc<dyn GlFenceNvFunctions>) -> Self {
        let fence = gl.gen_fence();
        let fence = Self {
            gl,
            fence: Cell::new(fence),
        };
        fence.reset_state();
        fence
    }
}

impl GlFence for GlFenceNv {
    fn reset_supported(&self) -> bool {
        true
    }

    fn reset_state(&self) {
        let fence = self.fence.get();
        self.gl.set_fence_all_completed(fence);
        debug_assert!(self.gl.is_fence(fence));
        self.gl.flush();
    }

    fn has_completed(&self) -> bool {
        let fence = self.fence.get();
        debug_assert!(self.gl.is_fence(fence));
        self.gl.test_fence(fence)
    }

    fn client_wait(&self) {
        let fence = self.fence.get();
        debug_assert!(self.gl.is_fence(fence));
        self.gl.finish_fence(fence);
    }

    fn server_wait(&self) {
        let fence = self.fence.get();
        debug_assert!(self.gl.is_fence(fence));
        self.client_wait();
    }

    fn invalidate(&self) {
        self.fence.set(0);
    }
}

impl Drop for GlFenceNv {
    fn drop(&mut self) {
        let fence = self.fence.get();
        if fence != 0 {
            debug_assert!(self.gl.is_fence(fence));
            self.gl.delete_fence(fence);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A GL that records its calls. Fence names start at 1.
    struct FakeNvGl {
        calls: RefCell<Vec<String>>,
        completed: bool,
    }

    impl GlFenceNvFunctions for FakeNvGl {
        fn flush(&self) {
            self.calls.borrow_mut().push("flush".to_owned());
        }
        fn gen_fence(&self) -> u32 {
            self.calls.borrow_mut().push("gen".to_owned());
            1
        }
        fn set_fence_all_completed(&self, fence: u32) {
            self.calls.borrow_mut().push(format!("set {fence}"));
        }
        fn is_fence(&self, fence: u32) -> bool {
            fence != 0
        }
        fn test_fence(&self, _fence: u32) -> bool {
            self.calls.borrow_mut().push("test".to_owned());
            self.completed
        }
        fn finish_fence(&self, fence: u32) {
            self.calls.borrow_mut().push(format!("finish {fence}"));
        }
        fn delete_fence(&self, fence: u32) {
            self.calls.borrow_mut().push(format!("delete {fence}"));
        }
    }

    #[test]
    fn construction_generates_and_resets() {
        let gl = Rc::new(FakeNvGl {
            calls: RefCell::new(Vec::new()),
            completed: true,
        });
        let _fence = GlFenceNv::new(gl.clone());
        assert_eq!(*gl.calls.borrow(), vec!["gen", "set 1", "flush"]);
    }

    #[test]
    fn has_completed_tests_fence() {
        let gl = Rc::new(FakeNvGl {
            calls: RefCell::new(Vec::new()),
            completed: false,
        });
        let fence = GlFenceNv::new(gl.clone());
        assert!(!fence.has_completed());
        assert!(fence.reset_supported());
    }

    #[test]
    fn invalidated_fence_is_not_deleted() {
        let gl = Rc::new(FakeNvGl {
            calls: RefCell::new(Vec::new()),
            completed: true,
        });
        let fence = GlFenceNv::new(gl.clone());
        fence.invalidate();
        drop(fence);
        assert!(!gl.calls.borrow().iter().any(|c| c.starts_with("delete")));
    }

    #[test]
    fn client_and_server_wait_finish_fence() {
        let gl = Rc::new(FakeNvGl {
            calls: RefCell::new(Vec::new()),
            completed: true,
        });
        let fence = GlFenceNv::new(gl.clone());
        fence.client_wait();
        fence.server_wait();
        let calls = gl.calls.borrow();
        assert_eq!(calls.iter().filter(|c| *c == "finish 1").count(), 2);
    }

    #[test]
    fn drop_deletes_fence() {
        let gl = Rc::new(FakeNvGl {
            calls: RefCell::new(Vec::new()),
            completed: true,
        });
        drop(GlFenceNv::new(gl.clone()));
        assert_eq!(
            gl.calls.borrow().last().map(String::as_str),
            Some("delete 1")
        );
    }
}

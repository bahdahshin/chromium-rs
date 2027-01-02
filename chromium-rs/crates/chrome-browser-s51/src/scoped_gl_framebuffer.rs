// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/scoped_gl_framebuffer.h` and `.cc`.
//!
//! The GL entry points are the trait [`GlFramebufferApi`]. The C++ code deletes
//! a framebuffer through `g_current_gl_context`, which is a global. Here that
//! global is a `thread_local!` slot, set with [`set_current_gl_api`]. A
//! thread-local is used because the API object is not `Send`, and because each
//! test thread must have its own context.

use std::cell::RefCell;
use std::rc::Rc;

/// `GLuint`.
pub type GLuint = u32;

/// The GL calls that the scoped framebuffer makes.
pub trait GlFramebufferApi {
    /// `glGenFramebuffersEXT(1, &id)`: returns the new framebuffer id.
    fn gen_framebuffer(&self) -> GLuint;
    /// `glDeleteFramebuffersEXT(1, &framebuffer)`.
    fn delete_framebuffer(&self, framebuffer: GLuint);
}

thread_local! {
    /// `g_current_gl_context`'s API: the API that deletes a framebuffer when a
    /// `ScopedGlFramebuffer` is dropped.
    static CURRENT_GL_API: RefCell<Option<Rc<dyn GlFramebufferApi>>> =
        const { RefCell::new(None) };
}

/// Sets the API of the current context on this thread. Pass `None` when the
/// context is no longer current.
pub fn set_current_gl_api(api: Option<Rc<dyn GlFramebufferApi>>) {
    CURRENT_GL_API.with(|current| *current.borrow_mut() = api);
}

/// `gl::ScopedGLFramebuffer`: a `base::ScopedGeneric<GLuint,
/// DeleteGLFramebufferTraits>`. The invalid value is 0. Dropping a valid
/// framebuffer deletes it through the current API.
#[derive(Debug, PartialEq, Eq)]
pub struct ScopedGlFramebuffer {
    framebuffer: GLuint,
}

/// `DeleteGLFramebufferTraits::InvalidValue`.
pub const INVALID_FRAMEBUFFER: GLuint = 0;

impl ScopedGlFramebuffer {
    /// `ScopedGeneric(data)`: takes ownership of `framebuffer`.
    pub fn new(framebuffer: GLuint) -> Self {
        Self { framebuffer }
    }

    /// `ScopedGeneric::get`.
    pub fn get(&self) -> GLuint {
        self.framebuffer
    }

    /// `ScopedGeneric::release`: gives up ownership without deleting.
    pub fn release(mut self) -> GLuint {
        std::mem::replace(&mut self.framebuffer, INVALID_FRAMEBUFFER)
    }
}

impl Drop for ScopedGlFramebuffer {
    /// `DeleteGLFramebufferTraits::Free`. Does nothing for 0. Otherwise it
    /// needs a current context, as in C++.
    fn drop(&mut self) {
        let framebuffer = std::mem::replace(&mut self.framebuffer, INVALID_FRAMEBUFFER);
        if framebuffer == INVALID_FRAMEBUFFER {
            return;
        }
        // Clone the handle and end the borrow before the call, in case the
        // API drops a framebuffer of its own.
        let api = CURRENT_GL_API.with(|current| current.borrow().clone());
        debug_assert!(
            api.is_some(),
            "a GL context must be current to delete a framebuffer"
        );
        if let Some(api) = api {
            api.delete_framebuffer(framebuffer);
        }
    }
}

/// `gl::CreateScopedGLFramebuffer(api)`: generates one framebuffer through
/// `api` and takes ownership of it.
pub fn create_scoped_gl_framebuffer(api: &dyn GlFramebufferApi) -> ScopedGlFramebuffer {
    ScopedGlFramebuffer::new(api.gen_framebuffer())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A fake GL API. It returns `next_id` from `gen_framebuffer`, and records
    /// every framebuffer that is deleted.
    struct FakeGl {
        next_id: Cell<GLuint>,
        deleted: RefCell<Vec<GLuint>>,
    }

    impl FakeGl {
        fn new(next_id: GLuint) -> Rc<Self> {
            Rc::new(Self {
                next_id: Cell::new(next_id),
                deleted: RefCell::new(Vec::new()),
            })
        }
    }

    impl GlFramebufferApi for FakeGl {
        fn gen_framebuffer(&self) -> GLuint {
            self.next_id.get()
        }

        fn delete_framebuffer(&self, framebuffer: GLuint) {
            self.deleted.borrow_mut().push(framebuffer);
        }
    }

    #[test]
    fn helper_deletes_framebuffer() {
        let gl = FakeGl::new(42);
        set_current_gl_api(Some(gl.clone()));
        {
            let framebuffer = ScopedGlFramebuffer::new(42);
            assert_eq!(framebuffer.get(), 42);
        }
        assert_eq!(*gl.deleted.borrow(), vec![42]);
        set_current_gl_api(None);
    }

    #[test]
    fn helper_does_not_delete_invalid_framebuffer() {
        let gl = FakeGl::new(42);
        set_current_gl_api(Some(gl.clone()));
        {
            let framebuffer = ScopedGlFramebuffer::new(0);
            assert_eq!(framebuffer.get(), 0);
        }
        assert!(gl.deleted.borrow().is_empty());
        set_current_gl_api(None);
    }

    #[test]
    fn create_scoped_gl_framebuffer_helper() {
        let gl = FakeGl::new(42);
        set_current_gl_api(Some(gl.clone()));
        {
            let framebuffer = create_scoped_gl_framebuffer(gl.as_ref());
            assert_eq!(framebuffer.get(), 42);
            assert!(gl.deleted.borrow().is_empty());
        }
        assert_eq!(*gl.deleted.borrow(), vec![42]);
        set_current_gl_api(None);
    }

    #[test]
    fn release_keeps_the_framebuffer() {
        let gl = FakeGl::new(7);
        set_current_gl_api(Some(gl.clone()));
        let framebuffer = create_scoped_gl_framebuffer(gl.as_ref());
        assert_eq!(framebuffer.release(), 7);
        assert!(gl.deleted.borrow().is_empty());
        set_current_gl_api(None);
    }
}

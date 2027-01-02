// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/scoped_egl_image.{h,cc}`.
//!
//! The C++ calls `eglCreateImageKHR` and `eglDestroyImageKHR` on the display of
//! `GLSurfaceEGL`. Here those calls are the trait [`EglImageCalls`], and the
//! caller gives the implementation for its display.
//!
//! The handle of an `EGLImageKHR` is a pointer in EGL. Here it is a `usize`,
//! and `EGL_NO_IMAGE_KHR` is 0, which is the null pointer.

/// `EGLImageKHR`, as an opaque handle.
pub type EglImageKhr = usize;

/// `EGL_NO_IMAGE_KHR`: the null image.
pub const EGL_NO_IMAGE_KHR: EglImageKhr = 0;

/// The EGL image calls, on one display.
pub trait EglImageCalls {
    /// `eglCreateImageKHR(display, context, target, buffer, attrs)`. `attrs`
    /// is the attribute list, which ends with `EGL_NONE`. Returns
    /// [`EGL_NO_IMAGE_KHR`] on failure.
    fn create_image_khr(
        &self,
        context: usize,
        target: u32,
        buffer: usize,
        attrs: &[i32],
    ) -> EglImageKhr;

    /// `eglDestroyImageKHR(display, image)`. Returns false on failure.
    fn destroy_image_khr(&self, image: EglImageKhr) -> bool;
}

/// `DeleteEGLImageTraits`: the invalid value of an image, and how to free one.
pub struct DeleteEglImageTraits;

impl DeleteEglImageTraits {
    /// `InvalidValue()`: `EGL_NO_IMAGE_KHR`.
    pub fn invalid_value() -> EglImageKhr {
        EGL_NO_IMAGE_KHR
    }

    /// `Free(image)`: destroys `image`. The C++ checks that it is not the
    /// invalid value, and logs an error if EGL fails. The log is not ported.
    pub fn free(calls: &dyn EglImageCalls, image: EglImageKhr) {
        debug_assert_ne!(image, EGL_NO_IMAGE_KHR);
        let _destroyed = calls.destroy_image_khr(image);
    }
}

/// `ScopedEGLImage`: an image that is destroyed when it goes out of scope.
pub struct ScopedEglImage<'a> {
    calls: &'a dyn EglImageCalls,
    image: EglImageKhr,
}

impl<'a> ScopedEglImage<'a> {
    /// `ScopedEGLImage(image)`: takes over `image`, which may be the invalid
    /// value.
    pub fn new(calls: &'a dyn EglImageCalls, image: EglImageKhr) -> Self {
        Self { calls, image }
    }

    /// `get()`: the image, or [`EGL_NO_IMAGE_KHR`].
    pub fn get(&self) -> EglImageKhr {
        self.image
    }

    /// `release()`: gives up the image without destroying it.
    pub fn release(&mut self) -> EglImageKhr {
        std::mem::replace(&mut self.image, DeleteEglImageTraits::invalid_value())
    }
}

impl Drop for ScopedEglImage<'_> {
    /// Destroys the image, unless it is the invalid value.
    fn drop(&mut self) {
        if self.image != DeleteEglImageTraits::invalid_value() {
            DeleteEglImageTraits::free(self.calls, self.image);
        }
    }
}

/// `MakeScopedEGLImage(context, target, buffer, attrs)`: creates an image and
/// returns it in a [`ScopedEglImage`]. If the creation fails the scope holds
/// the invalid value, and the C++ logs the error, which is not ported here.
pub fn make_scoped_egl_image<'a>(
    calls: &'a dyn EglImageCalls,
    context: usize,
    target: u32,
    buffer: usize,
    attrs: &[i32],
) -> ScopedEglImage<'a> {
    let image = calls.create_image_khr(context, target, buffer, attrs);
    ScopedEglImage::new(calls, image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    // Records the calls, and creates images with increasing handles from 1.
    struct FakeEgl {
        next: std::cell::Cell<usize>,
        destroyed: RefCell<Vec<EglImageKhr>>,
        fail_create: bool,
    }

    impl FakeEgl {
        fn new(fail_create: bool) -> Self {
            Self {
                next: std::cell::Cell::new(1),
                destroyed: RefCell::new(Vec::new()),
                fail_create,
            }
        }
    }

    impl EglImageCalls for FakeEgl {
        fn create_image_khr(
            &self,
            _context: usize,
            _target: u32,
            _buffer: usize,
            _attrs: &[i32],
        ) -> EglImageKhr {
            if self.fail_create {
                return EGL_NO_IMAGE_KHR;
            }
            let image = self.next.get();
            self.next.set(image + 1);
            image
        }

        fn destroy_image_khr(&self, image: EglImageKhr) -> bool {
            self.destroyed.borrow_mut().push(image);
            true
        }
    }

    #[test]
    fn image_is_destroyed_when_scope_ends() {
        let egl = FakeEgl::new(false);
        {
            let image = make_scoped_egl_image(&egl, 0, 0, 0, &[]);
            assert_eq!(image.get(), 1);
            assert!(egl.destroyed.borrow().is_empty());
        }
        assert_eq!(*egl.destroyed.borrow(), vec![1]);
    }

    #[test]
    fn failed_creation_is_not_destroyed() {
        let egl = FakeEgl::new(true);
        {
            let image = make_scoped_egl_image(&egl, 0, 0, 0, &[]);
            assert_eq!(image.get(), EGL_NO_IMAGE_KHR);
        }
        assert!(egl.destroyed.borrow().is_empty());
    }

    #[test]
    fn release_keeps_the_image() {
        let egl = FakeEgl::new(false);
        {
            let mut image = make_scoped_egl_image(&egl, 0, 0, 0, &[]);
            assert_eq!(image.release(), 1);
            assert_eq!(image.get(), EGL_NO_IMAGE_KHR);
        }
        assert!(egl.destroyed.borrow().is_empty());
    }
}

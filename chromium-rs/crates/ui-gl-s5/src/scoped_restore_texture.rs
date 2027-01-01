// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/scoped_restore_texture.h` and `.cc`: restores the texture binding
//! that a target had when the object was made.
//!
//! The C++ calls `GLApi::glGetIntegervFn` and `glBindTextureFn`. The generated
//! GL API is not in a crate that this one can use, so those two calls are the
//! trait [`RestoreTextureGl`], which the caller supplies.

/// `GL_TEXTURE_2D`.
pub const GL_TEXTURE_2D: u32 = 0x0DE1;
/// `GL_TEXTURE_BINDING_2D`.
pub const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
/// `GL_TEXTURE_EXTERNAL_OES`.
pub const GL_TEXTURE_EXTERNAL_OES: u32 = 0x8D65;
/// `GL_TEXTURE_BINDING_EXTERNAL_OES`.
pub const GL_TEXTURE_BINDING_EXTERNAL_OES: u32 = 0x8D67;
/// `GL_TEXTURE_RECTANGLE_ANGLE`.
pub const GL_TEXTURE_RECTANGLE_ANGLE: u32 = 0x84F5;
/// `GL_TEXTURE_BINDING_RECTANGLE_ANGLE`.
pub const GL_TEXTURE_BINDING_RECTANGLE_ANGLE: u32 = 0x84F6;

/// The two GL calls that [`ScopedRestoreTexture`] makes.
pub trait RestoreTextureGl {
    /// `glGetIntegervFn(name, ...)`.
    fn get_integerv(&self, name: u32) -> i32;
    /// `glBindTextureFn(target, texture)`.
    fn bind_texture(&self, target: u32, texture: u32);
}

/// `gl::ScopedRestoreTexture`: restores the binding of `target` that it had
/// at creation when this object is dropped. A non-zero `new_binding` is bound
/// to `target` at creation.
pub struct ScopedRestoreTexture<'a> {
    api: &'a dyn RestoreTextureGl,
    target: u32,
    prev_binding: u32,
}

impl<'a> ScopedRestoreTexture<'a> {
    /// # Panics
    ///
    /// Panics if `target` is not `GL_TEXTURE_2D`, `GL_TEXTURE_EXTERNAL_OES`
    /// or `GL_TEXTURE_RECTANGLE_ANGLE`, as the `NOTREACHED` of C++ does.
    pub fn new(api: &'a dyn RestoreTextureGl, target: u32, new_binding: u32) -> Self {
        debug_assert!(
            target == GL_TEXTURE_2D
                || target == GL_TEXTURE_EXTERNAL_OES
                || target == GL_TEXTURE_RECTANGLE_ANGLE
        );
        let get_target = match target {
            GL_TEXTURE_2D => GL_TEXTURE_BINDING_2D,
            GL_TEXTURE_RECTANGLE_ANGLE => GL_TEXTURE_BINDING_RECTANGLE_ANGLE,
            GL_TEXTURE_EXTERNAL_OES => GL_TEXTURE_BINDING_EXTERNAL_OES,
            _ => panic!("ScopedRestoreTexture: unknown texture target {target:#x}"),
        };
        let binding = api.get_integerv(get_target);
        let prev_binding = binding as u32;
        if new_binding != 0 {
            api.bind_texture(target, new_binding);
        }
        ScopedRestoreTexture {
            api,
            target,
            prev_binding,
        }
    }

    /// The binding that was current when this object was made.
    pub fn prev_binding(&self) -> u32 {
        self.prev_binding
    }
}

impl Drop for ScopedRestoreTexture<'_> {
    fn drop(&mut self) {
        self.api.bind_texture(self.target, self.prev_binding);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeGl {
        bindings: RefCell<Vec<(u32, u32)>>,
        current: RefCell<Vec<(u32, i32)>>,
        calls: RefCell<Vec<String>>,
    }

    impl RestoreTextureGl for FakeGl {
        fn get_integerv(&self, name: u32) -> i32 {
            self.calls.borrow_mut().push(format!("get {name:#x}"));
            self.current
                .borrow()
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| *v)
                .unwrap_or(0)
        }
        fn bind_texture(&self, target: u32, texture: u32) {
            self.calls
                .borrow_mut()
                .push(format!("bind {target:#x} {texture}"));
            self.bindings.borrow_mut().push((target, texture));
        }
    }

    #[test]
    fn restores_previous_binding_on_drop() {
        let gl = FakeGl::default();
        gl.current.borrow_mut().push((GL_TEXTURE_BINDING_2D, 7));
        {
            let restore = ScopedRestoreTexture::new(&gl, GL_TEXTURE_2D, 0);
            assert_eq!(7, restore.prev_binding());
            assert!(gl.bindings.borrow().is_empty());
        }
        assert_eq!(vec![(GL_TEXTURE_2D, 7)], *gl.bindings.borrow());
    }

    #[test]
    fn binds_new_texture_then_restores() {
        let gl = FakeGl::default();
        gl.current
            .borrow_mut()
            .push((GL_TEXTURE_BINDING_EXTERNAL_OES, 3));
        {
            let _restore = ScopedRestoreTexture::new(&gl, GL_TEXTURE_EXTERNAL_OES, 9);
        }
        assert_eq!(
            vec![
                "get 0x8d67".to_string(),
                "bind 0x8d65 9".to_string(),
                "bind 0x8d65 3".to_string(),
            ],
            *gl.calls.borrow()
        );
    }

    #[test]
    fn rectangle_target_uses_its_binding() {
        let gl = FakeGl::default();
        gl.current
            .borrow_mut()
            .push((GL_TEXTURE_BINDING_RECTANGLE_ANGLE, 11));
        let restore = ScopedRestoreTexture::new(&gl, GL_TEXTURE_RECTANGLE_ANGLE, 0);
        assert_eq!(11, restore.prev_binding());
    }
}

// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/scoped_binders.h` and `ui/gl/scoped_binders.cc`.
//!
//! Each binder saves a piece of GL state, sets a new value, and restores the
//! saved value when it is dropped. When the current context has a
//! [`GlStateRestorer`], the restorer puts the state back, which is preferred
//! for driver compatibility. Otherwise the binder reads the old value with GL
//! calls and writes it back.
//!
//! The C++ GL functions are global. Here they are the trait [`GlBindingCalls`],
//! which the caller supplies to each binder. The current context and its state
//! restorer are read from `ui-gl-s1`.
//!
//! `ScopedVertexAttribPointer` is declared in `scoped_binders.h`, but its
//! constructor and destructor are not defined in any C++ file of the checkout,
//! so it is not ported.

use std::rc::Rc;

use ui_gl_s1::gl_context::GlContext;
use ui_gl_s1::gl_state_restorer::GlStateRestorer;

// GL enums that the binders use, from gl2.h, gl2ext.h and the ANGLE headers.
const GL_FALSE: u8 = 0;
const GL_TRUE: u8 = 1;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_ACTIVE_TEXTURE: u32 = 0x84E0;
const GL_CURRENT_PROGRAM: u32 = 0x8B8D;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE_3D: u32 = 0x806F;
const GL_TEXTURE_CUBE_MAP: u32 = 0x8513;
const GL_TEXTURE_2D_ARRAY: u32 = 0x8C1A;
const GL_TEXTURE_EXTERNAL_OES: u32 = 0x8D65;
const GL_TEXTURE_RECTANGLE_ANGLE: u32 = 0x84F5;
const GL_TEXTURE_BINDING_2D: u32 = 0x8069;
const GL_TEXTURE_BINDING_3D: u32 = 0x806A;
const GL_TEXTURE_BINDING_CUBE_MAP: u32 = 0x8514;
const GL_TEXTURE_BINDING_2D_ARRAY: u32 = 0x8C1D;
const GL_TEXTURE_BINDING_EXTERNAL_OES: u32 = 0x8D67;
const GL_TEXTURE_BINDING_RECTANGLE_ANGLE: u32 = 0x84F6;
const GL_ARRAY_BUFFER: u32 = 0x8892;
const GL_ARRAY_BUFFER_BINDING: u32 = 0x8894;
const GL_PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
const GL_PIXEL_UNPACK_BUFFER_BINDING: u32 = 0x88EF;
const GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING: u32 = 0x889F;
const GL_VERTEX_ATTRIB_ARRAY_ENABLED: u32 = 0x8622;
const GL_VERTEX_ATTRIB_ARRAY_SIZE: u32 = 0x8623;
const GL_VERTEX_ATTRIB_ARRAY_TYPE: u32 = 0x8625;
const GL_VERTEX_ATTRIB_ARRAY_NORMALIZED: u32 = 0x886A;
const GL_VERTEX_ATTRIB_ARRAY_STRIDE: u32 = 0x8624;
const GL_VERTEX_ATTRIB_ARRAY_POINTER: u32 = 0x8645;
const GL_VIEWPORT: u32 = 0x0BA2;
const GL_COLOR_WRITEMASK: u32 = 0x0C23;

/// The GL calls that the binders make. A call that fails leaves its output
/// unchanged, as the GL output parameters of C++ do.
pub trait GlBindingCalls {
    /// `glGetIntegerv`. Writes `out.len()` values, starting at the first.
    fn get_integerv(&self, name: u32, out: &mut [i32]);

    /// `glGetBooleanv`. Writes `out.len()` values, each `GL_TRUE` or `GL_FALSE`.
    fn get_booleanv(&self, name: u32, out: &mut [u8]);

    /// `glGetVertexAttribiv`.
    fn get_vertex_attribiv(&self, index: u32, pname: u32, out: &mut i32);

    /// `glGetVertexAttribPointerv`. The pointer is an address, held as a
    /// `usize`.
    fn get_vertex_attrib_pointerv(&self, index: u32, pname: u32, out: &mut usize);

    /// `glBindFramebufferEXT`.
    fn bind_framebuffer(&self, target: u32, framebuffer: u32);

    /// `glActiveTexture`.
    fn active_texture(&self, texture: u32);

    /// `glBindTexture`.
    fn bind_texture(&self, target: u32, texture: u32);

    /// `glUseProgram`.
    fn use_program(&self, program: u32);

    /// `glEnableVertexAttribArray`.
    fn enable_vertex_attrib_array(&self, index: u32);

    /// `glDisableVertexAttribArray`.
    fn disable_vertex_attrib_array(&self, index: u32);

    /// `glVertexAttribPointer`. `normalized` is a `GLboolean`, and `pointer`
    /// is the address of the data.
    fn vertex_attrib_pointer(
        &self,
        index: u32,
        size: i32,
        ty: u32,
        normalized: u8,
        stride: i32,
        pointer: usize,
    );

    /// `glBindBuffer`.
    fn bind_buffer(&self, target: u32, buffer: u32);

    /// `glViewport`.
    fn viewport(&self, x: i32, y: i32, width: i32, height: i32);

    /// `glColorMask`.
    fn color_mask(&self, red: u8, green: u8, blue: u8, alpha: u8);

    /// `glIsEnabled`. Returns `GL_TRUE` or `GL_FALSE`.
    fn is_enabled(&self, capability: u32) -> u8;

    /// `glEnable`.
    fn enable(&self, capability: u32);

    /// `glDisable`.
    fn disable(&self, capability: u32);
}

/// The state restorer of the current context, which is `nullptr` when there is
/// no current context or it has no restorer.
fn current_state_restorer() -> Option<Rc<dyn GlStateRestorer>> {
    GlContext::get_current().and_then(|context| context.get_gl_state_restorer())
}

/// `DCHECK_EQ(state_restorer_, GLContext::GetCurrent()->GetGLStateRestorer())`
/// on destruction. It is a debug check, so it is an assertion in debug builds.
fn debug_check_restorer(restorer: &Rc<dyn GlStateRestorer>) {
    debug_assert!(
        current_state_restorer().is_some_and(|current| Rc::ptr_eq(&current, restorer)),
        "the state restorer changed while a binder was active"
    );
}

/// `ScopedFramebufferBinder`: binds a framebuffer and restores the old one.
pub struct ScopedFramebufferBinder<'a> {
    gl: &'a dyn GlBindingCalls,
    state_restorer: Option<Rc<dyn GlStateRestorer>>,
    old_fbo: i32,
}

impl<'a> ScopedFramebufferBinder<'a> {
    /// Binds `fbo` as the framebuffer.
    pub fn new(gl: &'a dyn GlBindingCalls, fbo: u32) -> Self {
        let state_restorer = current_state_restorer();
        let mut old_fbo = -1;
        if state_restorer.is_none() {
            gl.get_integerv(GL_FRAMEBUFFER_BINDING, std::slice::from_mut(&mut old_fbo));
        }
        gl.bind_framebuffer(GL_FRAMEBUFFER, fbo);
        Self {
            gl,
            state_restorer,
            old_fbo,
        }
    }
}

impl Drop for ScopedFramebufferBinder<'_> {
    fn drop(&mut self) {
        if let Some(restorer) = &self.state_restorer {
            debug_check_restorer(restorer);
            restorer.restore_framebuffer_bindings();
        } else {
            self.gl
                .bind_framebuffer(GL_FRAMEBUFFER, self.old_fbo as u32);
        }
    }
}

/// `ScopedActiveTexture`: sets the active texture unit and restores the old one.
pub struct ScopedActiveTexture<'a> {
    gl: &'a dyn GlBindingCalls,
    state_restorer: Option<Rc<dyn GlStateRestorer>>,
    old_texture: i32,
}

impl<'a> ScopedActiveTexture<'a> {
    /// Makes `texture` the active texture unit.
    pub fn new(gl: &'a dyn GlBindingCalls, texture: u32) -> Self {
        let state_restorer = current_state_restorer();
        let mut old_texture = -1;
        if state_restorer.is_none() {
            gl.get_integerv(GL_ACTIVE_TEXTURE, std::slice::from_mut(&mut old_texture));
        }
        gl.active_texture(texture);
        Self {
            gl,
            state_restorer,
            old_texture,
        }
    }
}

impl Drop for ScopedActiveTexture<'_> {
    fn drop(&mut self) {
        if let Some(restorer) = &self.state_restorer {
            debug_check_restorer(restorer);
            restorer.restore_active_texture();
        } else {
            self.gl.active_texture(self.old_texture as u32);
        }
    }
}

/// `ScopedTextureBinder`: binds a texture to a target and restores the old one.
pub struct ScopedTextureBinder<'a> {
    gl: &'a dyn GlBindingCalls,
    state_restorer: Option<Rc<dyn GlStateRestorer>>,
    target: u32,
    old_id: i32,
}

impl<'a> ScopedTextureBinder<'a> {
    /// Binds `id` to `target`.
    pub fn new(gl: &'a dyn GlBindingCalls, target: u32, id: u32) -> Self {
        let state_restorer = current_state_restorer();
        let mut old_id = -1;
        if state_restorer.is_none() {
            // An unknown target has no getter, so the query is made with 0,
            // which the GL rejects and which leaves `old_id` at -1. The C++
            // NOTIMPLEMENTED is not logged.
            let target_getter = match target {
                GL_TEXTURE_2D => GL_TEXTURE_BINDING_2D,
                GL_TEXTURE_CUBE_MAP => GL_TEXTURE_BINDING_CUBE_MAP,
                GL_TEXTURE_EXTERNAL_OES => GL_TEXTURE_BINDING_EXTERNAL_OES,
                GL_TEXTURE_RECTANGLE_ANGLE => GL_TEXTURE_BINDING_RECTANGLE_ANGLE,
                GL_TEXTURE_3D => GL_TEXTURE_BINDING_3D,
                GL_TEXTURE_2D_ARRAY => GL_TEXTURE_BINDING_2D_ARRAY,
                _ => 0,
            };
            gl.get_integerv(target_getter, std::slice::from_mut(&mut old_id));
        }
        gl.bind_texture(target, id);
        Self {
            gl,
            state_restorer,
            target,
            old_id,
        }
    }
}

impl Drop for ScopedTextureBinder<'_> {
    fn drop(&mut self) {
        if let Some(restorer) = &self.state_restorer {
            debug_check_restorer(restorer);
            restorer.restore_active_texture_unit_binding(self.target);
        } else {
            self.gl.bind_texture(self.target, self.old_id as u32);
        }
    }
}

/// `ScopedUseProgram`: uses a program and restores the old one.
pub struct ScopedUseProgram<'a> {
    gl: &'a dyn GlBindingCalls,
    state_restorer: Option<Rc<dyn GlStateRestorer>>,
    old_program: i32,
}

impl<'a> ScopedUseProgram<'a> {
    /// Makes `program` the current program.
    pub fn new(gl: &'a dyn GlBindingCalls, program: u32) -> Self {
        let state_restorer = current_state_restorer();
        let mut old_program = -1;
        if state_restorer.is_none() {
            gl.get_integerv(GL_CURRENT_PROGRAM, std::slice::from_mut(&mut old_program));
        }
        gl.use_program(program);
        Self {
            gl,
            state_restorer,
            old_program,
        }
    }
}

impl Drop for ScopedUseProgram<'_> {
    fn drop(&mut self) {
        if let Some(restorer) = &self.state_restorer {
            debug_check_restorer(restorer);
            restorer.restore_program_bindings();
        } else {
            self.gl.use_program(self.old_program as u32);
        }
    }
}

/// `ScopedVertexAttribArray`: enables a vertex attribute array with the given
/// layout and restores the old layout.
pub struct ScopedVertexAttribArray<'a> {
    gl: &'a dyn GlBindingCalls,
    state_restorer: Option<Rc<dyn GlStateRestorer>>,
    buffer: i32,
    enabled: i32,
    index: u32,
    size: i32,
    ty: i32,
    normalized: i32,
    stride: i32,
    pointer: usize,
}

impl<'a> ScopedVertexAttribArray<'a> {
    /// Enables attribute `index` and sets its layout.
    pub fn new(
        gl: &'a dyn GlBindingCalls,
        index: u32,
        size: i32,
        ty: u32,
        normalized: u8,
        stride: i32,
        pointer: usize,
    ) -> Self {
        let state_restorer = current_state_restorer();
        // The initial values are the C++ member initializers.
        let mut buffer = 0;
        let mut enabled = GL_FALSE as i32;
        let mut size_old = -1;
        let mut ty_old = -1;
        let mut normalized_old = GL_FALSE as i32;
        let mut stride_old = 0;
        let mut pointer_old = 0usize;
        if state_restorer.is_none() {
            gl.get_vertex_attribiv(index, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING, &mut buffer);
            gl.get_vertex_attribiv(index, GL_VERTEX_ATTRIB_ARRAY_ENABLED, &mut enabled);
            gl.get_vertex_attribiv(index, GL_VERTEX_ATTRIB_ARRAY_SIZE, &mut size_old);
            gl.get_vertex_attribiv(index, GL_VERTEX_ATTRIB_ARRAY_TYPE, &mut ty_old);
            gl.get_vertex_attribiv(
                index,
                GL_VERTEX_ATTRIB_ARRAY_NORMALIZED,
                &mut normalized_old,
            );
            gl.get_vertex_attribiv(index, GL_VERTEX_ATTRIB_ARRAY_STRIDE, &mut stride_old);
            gl.get_vertex_attrib_pointerv(index, GL_VERTEX_ATTRIB_ARRAY_POINTER, &mut pointer_old);
        }

        gl.enable_vertex_attrib_array(index);
        gl.vertex_attrib_pointer(index, size, ty, normalized, stride, pointer);
        Self {
            gl,
            state_restorer,
            buffer,
            enabled,
            index,
            size: size_old,
            ty: ty_old,
            normalized: normalized_old,
            stride: stride_old,
            pointer: pointer_old,
        }
    }
}

impl Drop for ScopedVertexAttribArray<'_> {
    fn drop(&mut self) {
        if let Some(restorer) = &self.state_restorer {
            debug_check_restorer(restorer);
            restorer.restore_vertex_attrib_array(self.index);
        } else {
            let buffer_binder =
                ScopedBufferBinder::new(self.gl, GL_ARRAY_BUFFER, self.buffer as u32);
            self.gl.vertex_attrib_pointer(
                self.index,
                self.size,
                self.ty as u32,
                self.normalized as u8,
                self.stride,
                self.pointer,
            );
            if self.enabled == GL_FALSE as i32 {
                self.gl.disable_vertex_attrib_array(self.index);
            }
            drop(buffer_binder);
        }
    }
}

/// `ScopedBufferBinder`: binds a buffer to a target and restores the old one.
pub struct ScopedBufferBinder<'a> {
    gl: &'a dyn GlBindingCalls,
    state_restorer: Option<Rc<dyn GlStateRestorer>>,
    target: u32,
    old_id: i32,
}

impl<'a> ScopedBufferBinder<'a> {
    /// Binds `id` to `target`.
    pub fn new(gl: &'a dyn GlBindingCalls, target: u32, id: u32) -> Self {
        let state_restorer = current_state_restorer();
        let mut old_id = -1;
        if state_restorer.is_none() {
            // An unknown target has no getter, as in ScopedTextureBinder.
            let target_getter = match target {
                GL_ARRAY_BUFFER => GL_ARRAY_BUFFER_BINDING,
                GL_PIXEL_UNPACK_BUFFER => GL_PIXEL_UNPACK_BUFFER_BINDING,
                _ => 0,
            };
            gl.get_integerv(target_getter, std::slice::from_mut(&mut old_id));
        }
        gl.bind_buffer(target, id);
        Self {
            gl,
            state_restorer,
            target,
            old_id,
        }
    }
}

impl Drop for ScopedBufferBinder<'_> {
    fn drop(&mut self) {
        if let Some(restorer) = &self.state_restorer {
            debug_check_restorer(restorer);
            restorer.restore_buffer_binding(self.target);
        } else {
            self.gl.bind_buffer(self.target, self.old_id as u32);
        }
    }
}

/// `ScopedViewport`: sets the viewport and restores the old one.
pub struct ScopedViewport<'a> {
    gl: &'a dyn GlBindingCalls,
    data: [i32; 4],
}

impl<'a> ScopedViewport<'a> {
    /// Sets the viewport to the given rectangle.
    pub fn new(gl: &'a dyn GlBindingCalls, x: i32, y: i32, width: i32, height: i32) -> Self {
        let mut data = [0; 4];
        gl.get_integerv(GL_VIEWPORT, &mut data);
        gl.viewport(x, y, width, height);
        Self { gl, data }
    }
}

impl Drop for ScopedViewport<'_> {
    fn drop(&mut self) {
        self.gl
            .viewport(self.data[0], self.data[1], self.data[2], self.data[3]);
    }
}

// `ScopedVertexAttribPointer` is not ported. Its constructor and destructor
// are declared in `scoped_binders.h`, and no C++ file defines them.

/// `ScopedColorMask`: sets the color write mask and restores the old one.
pub struct ScopedColorMask<'a> {
    gl: &'a dyn GlBindingCalls,
    colors: [u8; 4],
}

impl<'a> ScopedColorMask<'a> {
    /// Sets the color write mask. Each argument is a `GLboolean`.
    pub fn new(gl: &'a dyn GlBindingCalls, red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        let mut colors = [0; 4];
        gl.get_booleanv(GL_COLOR_WRITEMASK, &mut colors);
        gl.color_mask(red, green, blue, alpha);
        Self { gl, colors }
    }
}

impl Drop for ScopedColorMask<'_> {
    fn drop(&mut self) {
        self.gl.color_mask(
            self.colors[0],
            self.colors[1],
            self.colors[2],
            self.colors[3],
        );
    }
}

/// `ScopedCapability`: enables or disables a capability and restores the old
/// state.
pub struct ScopedCapability<'a> {
    gl: &'a dyn GlBindingCalls,
    capability: u32,
    enabled: u8,
}

impl<'a> ScopedCapability<'a> {
    /// Sets the capability to `enabled`, which is `GL_TRUE` or `GL_FALSE`.
    pub fn new(gl: &'a dyn GlBindingCalls, capability: u32, enabled: u8) -> Self {
        let was_enabled = gl.is_enabled(capability);
        if enabled == GL_TRUE {
            gl.enable(capability);
        } else {
            gl.disable(capability);
        }
        Self {
            gl,
            capability,
            enabled: was_enabled,
        }
    }
}

impl Drop for ScopedCapability<'_> {
    fn drop(&mut self) {
        if self.enabled == GL_TRUE {
            self.gl.enable(self.capability);
        } else {
            self.gl.disable(self.capability);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A fake GL that records the calls. The queries answer with the values
    /// given in `integers` and `booleans`, and leave the output unchanged when
    /// the name is not given, as a failed GL query does.
    #[derive(Default)]
    struct FakeGl {
        calls: RefCell<Vec<String>>,
        integers: Vec<(u32, i32)>,
        booleans: Vec<(u32, u8)>,
    }

    impl FakeGl {
        fn log(&self, call: String) {
            self.calls.borrow_mut().push(call);
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl GlBindingCalls for FakeGl {
        fn get_integerv(&self, name: u32, out: &mut [i32]) {
            self.log(format!("get_integerv {name:#x}"));
            if let Some((_, value)) = self.integers.iter().find(|(n, _)| *n == name) {
                for slot in out.iter_mut() {
                    *slot = *value;
                }
            }
        }
        fn get_booleanv(&self, name: u32, out: &mut [u8]) {
            self.log(format!("get_booleanv {name:#x}"));
            if let Some((_, value)) = self.booleans.iter().find(|(n, _)| *n == name) {
                for slot in out.iter_mut() {
                    *slot = *value;
                }
            }
        }
        fn get_vertex_attribiv(&self, index: u32, pname: u32, out: &mut i32) {
            self.log(format!("get_vertex_attribiv {index} {pname:#x}"));
            match pname {
                GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING => *out = 7,
                GL_VERTEX_ATTRIB_ARRAY_ENABLED => *out = 1,
                GL_VERTEX_ATTRIB_ARRAY_SIZE => *out = 4,
                _ => {}
            }
        }
        fn get_vertex_attrib_pointerv(&self, index: u32, pname: u32, out: &mut usize) {
            self.log(format!("get_vertex_attrib_pointerv {index} {pname:#x}"));
            *out = 0x40;
        }
        fn bind_framebuffer(&self, target: u32, framebuffer: u32) {
            self.log(format!("bind_framebuffer {target:#x} {framebuffer}"));
        }
        fn active_texture(&self, texture: u32) {
            self.log(format!("active_texture {texture:#x}"));
        }
        fn bind_texture(&self, target: u32, texture: u32) {
            self.log(format!("bind_texture {target:#x} {texture}"));
        }
        fn use_program(&self, program: u32) {
            self.log(format!("use_program {program}"));
        }
        fn enable_vertex_attrib_array(&self, index: u32) {
            self.log(format!("enable_vertex_attrib_array {index}"));
        }
        fn disable_vertex_attrib_array(&self, index: u32) {
            self.log(format!("disable_vertex_attrib_array {index}"));
        }
        fn vertex_attrib_pointer(
            &self,
            index: u32,
            size: i32,
            ty: u32,
            normalized: u8,
            stride: i32,
            pointer: usize,
        ) {
            self.log(format!(
                "vertex_attrib_pointer {index} {size} {ty:#x} {normalized} {stride} {pointer:#x}"
            ));
        }
        fn bind_buffer(&self, target: u32, buffer: u32) {
            self.log(format!("bind_buffer {target:#x} {buffer}"));
        }
        fn viewport(&self, x: i32, y: i32, width: i32, height: i32) {
            self.log(format!("viewport {x} {y} {width} {height}"));
        }
        fn color_mask(&self, red: u8, green: u8, blue: u8, alpha: u8) {
            self.log(format!("color_mask {red} {green} {blue} {alpha}"));
        }
        fn is_enabled(&self, capability: u32) -> u8 {
            self.log(format!("is_enabled {capability:#x}"));
            GL_TRUE
        }
        fn enable(&self, capability: u32) {
            self.log(format!("enable {capability:#x}"));
        }
        fn disable(&self, capability: u32) {
            self.log(format!("disable {capability:#x}"));
        }
    }

    #[test]
    fn framebuffer_binder_saves_and_restores_without_a_context() {
        let gl = FakeGl {
            integers: vec![(GL_FRAMEBUFFER_BINDING, 5)],
            ..Default::default()
        };
        {
            let _binder = ScopedFramebufferBinder::new(&gl, 9);
        }
        assert_eq!(
            gl.calls(),
            vec![
                "get_integerv 0x8ca6",
                "bind_framebuffer 0x8d40 9",
                "bind_framebuffer 0x8d40 5",
            ]
        );
    }

    #[test]
    fn active_texture_binder_restores_the_old_unit() {
        let gl = FakeGl {
            integers: vec![(GL_ACTIVE_TEXTURE, 0x84C1)],
            ..Default::default()
        };
        {
            let _binder = ScopedActiveTexture::new(&gl, 0x84C2);
        }
        assert_eq!(
            gl.calls(),
            vec![
                "get_integerv 0x84e0",
                "active_texture 0x84c2",
                "active_texture 0x84c1",
            ]
        );
    }

    #[test]
    fn texture_binder_with_unknown_target_keeps_minus_one() {
        let gl = FakeGl::default();
        {
            let _binder = ScopedTextureBinder::new(&gl, 0x1234, 3);
        }
        // The getter is 0, which the fake does not answer, so the old id stays
        // -1, and it is restored as the unsigned value 0xFFFFFFFF.
        assert_eq!(
            gl.calls(),
            vec![
                "get_integerv 0x0",
                "bind_texture 0x1234 3",
                "bind_texture 0x1234 4294967295",
            ]
        );
    }

    #[test]
    fn buffer_binder_uses_the_array_buffer_getter() {
        let gl = FakeGl {
            integers: vec![(GL_ARRAY_BUFFER_BINDING, 11)],
            ..Default::default()
        };
        {
            let _binder = ScopedBufferBinder::new(&gl, GL_ARRAY_BUFFER, 12);
        }
        assert_eq!(
            gl.calls(),
            vec![
                "get_integerv 0x8894",
                "bind_buffer 0x8892 12",
                "bind_buffer 0x8892 11",
            ]
        );
    }

    #[test]
    fn viewport_is_restored_from_the_saved_rectangle() {
        let gl = FakeGl {
            integers: vec![(GL_VIEWPORT, 1)],
            ..Default::default()
        };
        {
            let _viewport = ScopedViewport::new(&gl, 0, 0, 10, 20);
        }
        // The fake answers every component with the same value.
        assert_eq!(
            gl.calls(),
            vec![
                "get_integerv 0xba2",
                "viewport 0 0 10 20",
                "viewport 1 1 1 1",
            ]
        );
    }

    #[test]
    fn color_mask_is_restored_from_the_saved_mask() {
        let gl = FakeGl {
            booleans: vec![(GL_COLOR_WRITEMASK, GL_TRUE)],
            ..Default::default()
        };
        {
            let _mask = ScopedColorMask::new(&gl, 0, 0, 0, 0);
        }
        assert_eq!(
            gl.calls(),
            vec![
                "get_booleanv 0xc23",
                "color_mask 0 0 0 0",
                "color_mask 1 1 1 1",
            ]
        );
    }

    #[test]
    fn capability_is_restored_to_its_saved_state() {
        let gl = FakeGl::default();
        {
            let _cap = ScopedCapability::new(&gl, 0xB44, GL_FALSE);
        }
        // The fake reports the capability as enabled, so it is enabled again.
        assert_eq!(
            gl.calls(),
            vec!["is_enabled 0xb44", "disable 0xb44", "enable 0xb44"]
        );
    }

    #[test]
    fn vertex_attrib_array_restores_its_layout() {
        let gl = FakeGl::default();
        {
            let _array = ScopedVertexAttribArray::new(&gl, 2, 3, 0x1406, GL_FALSE, 12, 0x80);
        }
        // The fake answers the buffer, enabled, size and pointer queries. The
        // type, normalized and stride queries are not answered, so their
        // initial values are kept: -1, 0 and 0.
        assert_eq!(
            gl.calls(),
            vec![
                "get_vertex_attribiv 2 0x889f",
                "get_vertex_attribiv 2 0x8622",
                "get_vertex_attribiv 2 0x8623",
                "get_vertex_attribiv 2 0x8625",
                "get_vertex_attribiv 2 0x886a",
                "get_vertex_attribiv 2 0x8624",
                "get_vertex_attrib_pointerv 2 0x8645",
                "enable_vertex_attrib_array 2",
                "vertex_attrib_pointer 2 3 0x1406 0 12 0x80",
                "get_integerv 0x8894",
                "bind_buffer 0x8892 7",
                "vertex_attrib_pointer 2 4 0xffffffff 0 0 0x40",
                "bind_buffer 0x8892 4294967295",
            ]
        );
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of gpu/command_buffer/client/vertex_array_object_manager.{h,cc}.
//!
//! The pointer of a vertex attribute is kept as the address that the caller
//! passed (`usize`, 0 for NULL). It is never dereferenced.

use std::collections::HashMap;

use gpu_command_buffer_s3::gl2_types::{GLboolean, GLenum, GLint, GLsizei, GLuint};

use crate::gl_enums::*;

/// Info about one vertex attribute. It tracks what the user has bound on each
/// vertex attribute, so that client side buffers can be simulated at draw time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexAttrib {
    enabled: bool,
    /// The id of the buffer. 0 = client side buffer.
    buffer_id: GLuint,
    /// Number of components (1, 2, 3, 4).
    size: GLint,
    /// GL_BYTE, GL_FLOAT, etc. See glVertexAttribPointer.
    type_: GLenum,
    /// GL_TRUE or GL_FALSE.
    normalized: GLboolean,
    /// The pointer or offset into the buffer. 0 = NULL.
    pointer: usize,
    /// The stride that will be used to access the buffer. This is the GL
    /// stride, where 0 = compute the stride from size and type.
    gl_stride: GLsizei,
    /// Divisor, for geometry instancing.
    divisor: GLuint,
    integer: GLboolean,
}

impl Default for VertexAttrib {
    fn default() -> Self {
        VertexAttrib {
            enabled: false,
            buffer_id: 0,
            size: 4,
            type_: GL_FLOAT,
            normalized: GL_FALSE,
            pointer: 0,
            gl_stride: 0,
            divisor: 0,
            integer: GL_FALSE,
        }
    }
}

impl VertexAttrib {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn buffer_id(&self) -> GLuint {
        self.buffer_id
    }

    pub fn set_buffer_id(&mut self, id: GLuint) {
        self.buffer_id = id;
    }

    pub fn type_(&self) -> GLenum {
        self.type_
    }

    pub fn size(&self) -> GLint {
        self.size
    }

    pub fn stride(&self) -> GLsizei {
        self.gl_stride
    }

    pub fn normalized(&self) -> GLboolean {
        self.normalized
    }

    /// The pointer or offset that was set, as an address.
    pub fn pointer(&self) -> usize {
        self.pointer
    }

    pub fn is_client_side(&self) -> bool {
        self.buffer_id == 0
    }

    pub fn divisor(&self) -> GLuint {
        self.divisor
    }

    pub fn integer(&self) -> GLboolean {
        self.integer
    }

    #[allow(clippy::too_many_arguments)]
    fn set_info(
        &mut self,
        buffer_id: GLuint,
        size: GLint,
        type_: GLenum,
        normalized: GLboolean,
        gl_stride: GLsizei,
        pointer: usize,
        integer: GLboolean,
    ) {
        self.buffer_id = buffer_id;
        self.size = size;
        self.type_ = type_;
        self.normalized = normalized;
        self.gl_stride = gl_stride;
        self.pointer = pointer;
        self.integer = integer;
    }

    fn set_divisor(&mut self, divisor: GLuint) {
        self.divisor = divisor;
    }
}

/// `VertexArrayObject`: the attribute state and the element array buffer of one
/// vertex array object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VertexArrayObject {
    /// The currently bound element array buffer.
    bound_element_array_buffer_id: GLuint,
    vertex_attribs: Vec<VertexAttrib>,
}

impl VertexArrayObject {
    pub fn new(max_vertex_attribs: GLuint) -> Self {
        let count = usize::try_from(max_vertex_attribs).unwrap_or(usize::MAX);
        VertexArrayObject {
            bound_element_array_buffer_id: 0,
            vertex_attribs: vec![VertexAttrib::default(); count],
        }
    }

    pub fn vertex_attribs(&self) -> &[VertexAttrib] {
        &self.vertex_attribs
    }

    pub fn bound_element_array_buffer(&self) -> GLuint {
        self.bound_element_array_buffer_id
    }

    /// Clears the buffer from every attribute and from the element array
    /// binding. Id 0 does nothing.
    pub fn unbind_buffer(&mut self, id: GLuint) {
        if id == 0 {
            return;
        }
        for attrib in &mut self.vertex_attribs {
            if attrib.buffer_id() == id {
                attrib.set_buffer_id(0);
            }
        }
        if self.bound_element_array_buffer_id == id {
            self.bound_element_array_buffer_id = 0;
        }
    }

    /// Returns true if the service must be called (the binding changed).
    pub fn bind_element_array(&mut self, id: GLuint) -> bool {
        if id == self.bound_element_array_buffer_id {
            return false;
        }
        self.bound_element_array_buffer_id = id;
        true
    }

    pub fn set_attrib_enable(&mut self, index: GLuint, enabled: bool) {
        if let Some(attrib) = self.vertex_attribs.get_mut(to_index(index)) {
            attrib.set_enabled(enabled);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_attrib_pointer(
        &mut self,
        buffer_id: GLuint,
        index: GLuint,
        size: GLint,
        type_: GLenum,
        normalized: GLboolean,
        stride: GLsizei,
        pointer: usize,
        integer: GLboolean,
    ) {
        if let Some(attrib) = self.vertex_attribs.get_mut(to_index(index)) {
            attrib.set_info(buffer_id, size, type_, normalized, stride, pointer, integer);
        }
    }

    /// Returns the value of an attribute parameter that the client keeps, or
    /// `None` if the parameter is passed through to the service side.
    pub fn get_vertex_attrib(&self, index: GLuint, pname: GLenum) -> Option<u32> {
        let attrib = self.get_attrib(index)?;
        match pname {
            GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING => Some(attrib.buffer_id()),
            GL_VERTEX_ATTRIB_ARRAY_ENABLED => Some(u32::from(attrib.enabled())),
            // The GL integer values are cast to uint32_t, as the C++ does.
            GL_VERTEX_ATTRIB_ARRAY_SIZE => Some(attrib.size() as u32),
            GL_VERTEX_ATTRIB_ARRAY_STRIDE => Some(attrib.stride() as u32),
            GL_VERTEX_ATTRIB_ARRAY_TYPE => Some(attrib.type_()),
            GL_VERTEX_ATTRIB_ARRAY_NORMALIZED => Some(u32::from(attrib.normalized())),
            GL_VERTEX_ATTRIB_ARRAY_INTEGER => Some(u32::from(attrib.integer())),
            _ => None,
        }
    }

    pub fn set_attrib_divisor(&mut self, index: GLuint, divisor: GLuint) {
        if let Some(attrib) = self.vertex_attribs.get_mut(to_index(index)) {
            attrib.set_divisor(divisor);
        }
    }

    /// Returns the pointer of an attribute, or `None` if the parameter is not
    /// the pointer or the index is out of range.
    pub fn get_attrib_pointer(&self, index: GLuint, pname: GLenum) -> Option<usize> {
        let attrib = self.get_attrib(index)?;
        if pname == GL_VERTEX_ATTRIB_ARRAY_POINTER {
            Some(attrib.pointer())
        } else {
            None
        }
    }

    fn get_attrib(&self, index: GLuint) -> Option<&VertexAttrib> {
        self.vertex_attribs.get(to_index(index))
    }
}

/// Converts a GL index to a Vec index. A value that does not fit is out of
/// range for any vertex array.
fn to_index(index: GLuint) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

/// `RoundUpToMultipleOf4`: rounds `size` up to a multiple of 4. The C++ template
/// is never called in vertex_array_object_manager.cc. Unsigned C++ arithmetic
/// wraps, so the sum wraps here too.
pub fn round_up_to_multiple_of_4(size: u32) -> u32 {
    size.wrapping_add(3) & !3
}

/// Which vertex array object is bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bound {
    Default,
    Named(GLuint),
}

/// `VertexArrayObjectManager`: the vertex array objects of one context.
#[derive(Debug)]
pub struct VertexArrayObjectManager {
    max_vertex_attribs: GLuint,
    vertex_array_objects: HashMap<GLuint, VertexArrayObject>,
    default_vertex_array_object: VertexArrayObject,
    bound: Bound,
}

impl VertexArrayObjectManager {
    pub fn new(max_vertex_attribs: GLuint) -> Self {
        VertexArrayObjectManager {
            max_vertex_attribs,
            vertex_array_objects: HashMap::new(),
            default_vertex_array_object: VertexArrayObject::new(max_vertex_attribs),
            bound: Bound::Default,
        }
    }

    fn bound_object(&self) -> &VertexArrayObject {
        match self.bound {
            Bound::Default => &self.default_vertex_array_object,
            // A named binding is always in the map: deleting it rebinds the
            // default object first.
            Bound::Named(id) => self
                .vertex_array_objects
                .get(&id)
                .unwrap_or(&self.default_vertex_array_object),
        }
    }

    fn bound_object_mut(&mut self) -> &mut VertexArrayObject {
        let default = &mut self.default_vertex_array_object;
        match self.bound {
            Bound::Default => default,
            Bound::Named(id) => match self.vertex_array_objects.get_mut(&id) {
                Some(object) => object,
                None => default,
            },
        }
    }

    pub fn bound_element_array_buffer(&self) -> GLuint {
        self.bound_object().bound_element_array_buffer()
    }

    pub fn unbind_buffer(&mut self, id: GLuint) {
        self.bound_object_mut().unbind_buffer(id);
    }

    /// Returns true if the service must be called.
    pub fn bind_element_array(&mut self, id: GLuint) -> bool {
        self.bound_object_mut().bind_element_array(id)
    }

    /// Generates array objects for the given ids. An id that already exists
    /// keeps its object (a DCHECK in C++). The slice length is `n`.
    pub fn gen_vertex_arrays(&mut self, arrays: &[GLuint]) {
        for &id in arrays {
            if self.vertex_array_objects.contains_key(&id) {
                debug_assert!(false, "vertex array {id} already exists");
                continue;
            }
            self.vertex_array_objects
                .insert(id, VertexArrayObject::new(self.max_vertex_attribs));
        }
    }

    /// Deletes array objects for the given ids. Id 0 is ignored, and unknown ids
    /// do nothing. Deleting the bound object binds the default object.
    pub fn delete_vertex_arrays(&mut self, arrays: &[GLuint]) {
        for &id in arrays {
            if id == 0 {
                continue;
            }
            if self.vertex_array_objects.remove(&id).is_some() && self.bound == Bound::Named(id) {
                self.bound = Bound::Default;
            }
        }
    }

    /// Binds a vertex array. Returns `None` if the array is an unknown id (C++
    /// returns false, and `changed` is false). Otherwise returns `Some(changed)`:
    /// whether the service must be called.
    pub fn bind_vertex_array(&mut self, array: GLuint) -> Option<bool> {
        let new_bound = if array == 0 {
            Bound::Default
        } else {
            if !self.vertex_array_objects.contains_key(&array) {
                return None;
            }
            Bound::Named(array)
        };
        let changed = new_bound != self.bound;
        self.bound = new_bound;
        Some(changed)
    }

    pub fn set_attrib_enable(&mut self, index: GLuint, enabled: bool) {
        self.bound_object_mut().set_attrib_enable(index, enabled);
    }

    /// Returns the value of a parameter, or `None` if the client does not keep it.
    pub fn get_vertex_attrib(&self, index: GLuint, pname: GLenum) -> Option<u32> {
        self.bound_object().get_vertex_attrib(index, pname)
    }

    /// Returns the pointer of an attribute, or `None` if not known.
    pub fn get_attrib_pointer(&self, index: GLuint, pname: GLenum) -> Option<usize> {
        self.bound_object().get_attrib_pointer(index, pname)
    }

    /// Returns false if error: a client side array (buffer 0 with a pointer) is
    /// not allowed in a vertex array object.
    #[allow(clippy::too_many_arguments)]
    pub fn set_attrib_pointer(
        &mut self,
        buffer_id: GLuint,
        index: GLuint,
        size: GLint,
        type_: GLenum,
        normalized: GLboolean,
        stride: GLsizei,
        pointer: usize,
        integer: GLboolean,
    ) -> bool {
        if buffer_id == 0 && pointer != 0 {
            return false;
        }
        self.bound_object_mut().set_attrib_pointer(
            buffer_id, index, size, type_, normalized, stride, pointer, integer,
        );
        true
    }

    pub fn set_attrib_divisor(&mut self, index: GLuint, divisor: GLuint) {
        self.bound_object_mut().set_attrib_divisor(index, divisor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_ATTRIBS: GLuint = 4;

    fn manager() -> VertexArrayObjectManager {
        VertexArrayObjectManager::new(MAX_ATTRIBS)
    }

    #[test]
    fn basic() {
        let manager = manager();
        // Check out of bounds access.
        assert_eq!(
            manager.get_vertex_attrib(MAX_ATTRIBS, GL_VERTEX_ATTRIB_ARRAY_ENABLED),
            None
        );
        assert_eq!(
            manager.get_attrib_pointer(MAX_ATTRIBS, GL_VERTEX_ATTRIB_ARRAY_POINTER),
            None
        );
        // Check defaults.
        for ii in 0..MAX_ATTRIBS {
            assert_eq!(
                manager.get_vertex_attrib(ii, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING),
                Some(0)
            );
            assert_eq!(
                manager.get_vertex_attrib(ii, GL_VERTEX_ATTRIB_ARRAY_ENABLED),
                Some(0)
            );
            assert_eq!(
                manager.get_vertex_attrib(ii, GL_VERTEX_ATTRIB_ARRAY_SIZE),
                Some(4)
            );
            assert_eq!(
                manager.get_vertex_attrib(ii, GL_VERTEX_ATTRIB_ARRAY_TYPE),
                Some(GL_FLOAT)
            );
            assert_eq!(
                manager.get_vertex_attrib(ii, GL_VERTEX_ATTRIB_ARRAY_NORMALIZED),
                Some(0)
            );
            assert_eq!(
                manager.get_attrib_pointer(ii, GL_VERTEX_ATTRIB_ARRAY_POINTER),
                Some(0)
            );
        }
    }

    #[test]
    fn unbind_buffer() {
        const BUFFER_TO_UNBIND: GLuint = 123;
        const BUFFER_TO_REMAIN: GLuint = 456;
        const ELEMENT_ARRAY: GLuint = 789;
        let mut manager = manager();
        let ids: [GLuint; 2] = [1, 3];
        manager.gen_vertex_arrays(&ids);

        // Bind buffers to attribs on 2 vaos.
        for id in ids {
            assert_eq!(manager.bind_vertex_array(id), Some(true));
            assert!(manager.set_attrib_pointer(
                BUFFER_TO_UNBIND,
                0,
                4,
                GL_FLOAT,
                GL_FALSE,
                0,
                0,
                GL_FALSE
            ));
            assert!(manager.set_attrib_pointer(
                BUFFER_TO_REMAIN,
                1,
                4,
                GL_FLOAT,
                GL_FALSE,
                0,
                0,
                GL_FALSE
            ));
            assert!(manager.set_attrib_pointer(
                BUFFER_TO_UNBIND,
                2,
                4,
                GL_FLOAT,
                GL_FALSE,
                0,
                0,
                GL_FALSE
            ));
            assert!(manager.set_attrib_pointer(
                BUFFER_TO_REMAIN,
                3,
                4,
                GL_FLOAT,
                GL_FALSE,
                0,
                0,
                GL_FALSE
            ));
            for jj in 0..4 {
                manager.set_attrib_enable(jj, true);
            }
            manager.bind_element_array(ELEMENT_ARRAY);
        }
        assert_eq!(manager.bind_vertex_array(ids[0]), Some(true));

        // Unbind the buffer.
        manager.unbind_buffer(BUFFER_TO_UNBIND);
        manager.unbind_buffer(ELEMENT_ARRAY);

        // Check the status of the bindings.
        let expected: [[GLuint; 4]; 2] = [
            [0, BUFFER_TO_REMAIN, 0, BUFFER_TO_REMAIN],
            [
                BUFFER_TO_UNBIND,
                BUFFER_TO_REMAIN,
                BUFFER_TO_UNBIND,
                BUFFER_TO_REMAIN,
            ],
        ];
        let expected_element_array: [GLuint; 2] = [0, ELEMENT_ARRAY];
        for (ii, id) in ids.iter().enumerate() {
            assert!(manager.bind_vertex_array(*id).is_some());
            for jj in 0..4 {
                assert_eq!(
                    manager.get_vertex_attrib(jj, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING),
                    Some(expected[ii][jj as usize]),
                    "id: {id}, attrib: {jj}"
                );
            }
            assert_eq!(
                manager.bound_element_array_buffer(),
                expected_element_array[ii]
            );
        }
    }

    #[test]
    fn get_set() {
        let mut manager = manager();
        let pointer: usize = 0x1234;
        manager.set_attrib_enable(1, true);
        manager.set_attrib_pointer(123, 1, 3, GL_BYTE, GL_TRUE, 3, pointer, GL_TRUE);

        assert_eq!(
            manager.get_vertex_attrib(1, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING),
            Some(123)
        );
        assert_ne!(
            manager.get_vertex_attrib(1, GL_VERTEX_ATTRIB_ARRAY_ENABLED),
            Some(0)
        );
        assert_eq!(
            manager.get_vertex_attrib(1, GL_VERTEX_ATTRIB_ARRAY_SIZE),
            Some(3)
        );
        assert_eq!(
            manager.get_vertex_attrib(1, GL_VERTEX_ATTRIB_ARRAY_TYPE),
            Some(GL_BYTE)
        );
        assert_ne!(
            manager.get_vertex_attrib(1, GL_VERTEX_ATTRIB_ARRAY_NORMALIZED),
            Some(0)
        );
        assert_eq!(
            manager.get_vertex_attrib(1, GL_VERTEX_ATTRIB_ARRAY_INTEGER),
            Some(1)
        );
        assert_eq!(
            manager.get_attrib_pointer(1, GL_VERTEX_ATTRIB_ARRAY_POINTER),
            Some(pointer)
        );
        // The divisor is passed to the service, which validates it.
        assert_eq!(
            manager.get_vertex_attrib(0, GL_VERTEX_ATTRIB_ARRAY_DIVISOR_ANGLE),
            None
        );
    }

    #[test]
    fn bind_element_array() {
        let mut manager = manager();
        let ids: [GLuint; 2] = [1, 3];
        manager.gen_vertex_arrays(&ids);

        // The default element array is 0.
        assert_eq!(manager.bound_element_array_buffer(), 0);
        // Binding the same array does not need a service call.
        assert!(!manager.bind_element_array(0));
        // Binding a new element array requires a service call.
        assert!(manager.bind_element_array(55));
        assert_eq!(manager.bound_element_array_buffer(), 55);
        assert!(!manager.bind_element_array(55));

        // Check with a new vao.
        assert_eq!(manager.bind_vertex_array(1), Some(true));
        assert_eq!(manager.bound_element_array_buffer(), 0);
        assert!(manager.bind_element_array(11));
        assert_eq!(manager.bound_element_array_buffer(), 11);
        assert!(!manager.bind_element_array(11));

        // Switching vao bindings returns the correct element array.
        assert_eq!(manager.bind_vertex_array(3), Some(true));
        assert_eq!(manager.bound_element_array_buffer(), 0);
        assert_eq!(manager.bind_vertex_array(0), Some(true));
        assert_eq!(manager.bound_element_array_buffer(), 55);
        assert_eq!(manager.bind_vertex_array(1), Some(true));
        assert_eq!(manager.bound_element_array_buffer(), 11);
    }

    #[test]
    fn gen_bind_delete() {
        let mut manager = manager();
        // An unknown array fails and does not change the binding.
        assert_eq!(manager.bind_vertex_array(123), None);

        let ids: [GLuint; 2] = [1, 3];
        manager.gen_vertex_arrays(&ids);
        // Genned arrays succeed.
        assert_eq!(manager.bind_vertex_array(1), Some(true));
        assert_eq!(manager.bind_vertex_array(3), Some(true));
        // Binding the same array returns changed as false.
        assert_eq!(manager.bind_vertex_array(3), Some(false));

        // Deleted arrays fail to bind.
        manager.delete_vertex_arrays(&ids);
        assert_eq!(manager.bind_vertex_array(1), None);
        assert_eq!(manager.bind_vertex_array(3), None);

        // Binding 0 returns changed as false since it is already bound.
        assert_eq!(manager.bind_vertex_array(0), Some(false));
    }

    #[test]
    fn set_attrib_pointer_rejects_client_side_pointer() {
        let mut manager = manager();
        // A client side array (buffer 0 with a pointer) is not allowed.
        assert!(!manager.set_attrib_pointer(0, 0, 4, GL_FLOAT, GL_FALSE, 0, 0x10, GL_FALSE));
        // Buffer 0 with a NULL pointer is allowed.
        assert!(manager.set_attrib_pointer(0, 0, 4, GL_FLOAT, GL_FALSE, 0, 0, GL_FALSE));
    }

    #[test]
    fn round_up_to_multiple_of_4_matches_the_cpp_template() {
        assert_eq!(round_up_to_multiple_of_4(0), 0);
        assert_eq!(round_up_to_multiple_of_4(1), 4);
        assert_eq!(round_up_to_multiple_of_4(4), 4);
        assert_eq!(round_up_to_multiple_of_4(5), 8);
        // Unsigned arithmetic wraps, as in the C++ template.
        assert_eq!(round_up_to_multiple_of_4(u32::MAX - 2), 0);
    }

    #[test]
    fn delete_zero_is_ignored() {
        let mut manager = manager();
        manager.gen_vertex_arrays(&[7]);
        assert_eq!(manager.bind_vertex_array(7), Some(true));
        manager.delete_vertex_arrays(&[0]);
        assert_eq!(manager.bind_vertex_array(7), Some(false));
    }
}

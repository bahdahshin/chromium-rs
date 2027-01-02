// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/gl_helper.{h,cc}`.
//!
//! The C++ calls the GL functions as globals. Here they are the trait
//! [`GlHelperCalls`], which the caller passes in. The scoped binders that the
//! C++ uses are the ones of `ui-gl-s3`, which take the trait
//! `GlBindingCalls`; `GlHelperCalls` extends it.
//!
//! The numeric values of the GL enums below were compared with the table of
//! names and values in `ui/gl/gl_enums_implementation_autogen.h`. That table
//! does not list `GL_FALSE` and `GL_TRUE`, which are 0 and 1 in the registry.

use ui_gl_s3::scoped_binders::{
    GlBindingCalls, ScopedBufferBinder, ScopedCapability, ScopedColorMask, ScopedVertexAttribArray,
};

/// `GL_FALSE`.
const GL_FALSE: u8 = 0;
/// `GL_TRUE`.
const GL_TRUE: u8 = 1;
/// `GL_FLOAT`.
const GL_FLOAT: u32 = 0x1406;
/// `GL_TRIANGLE_STRIP`.
const GL_TRIANGLE_STRIP: u32 = 0x0005;
/// `GL_ARRAY_BUFFER`.
const GL_ARRAY_BUFFER: u32 = 0x8892;
/// `GL_STATIC_DRAW`.
const GL_STATIC_DRAW: u32 = 0x88E4;
/// `GL_COMPILE_STATUS`.
const GL_COMPILE_STATUS: u32 = 0x8B81;
/// `GL_LINK_STATUS`.
const GL_LINK_STATUS: u32 = 0x8B82;
/// `GL_BLEND`.
const GL_BLEND: u32 = 0x0BE2;
/// `GL_CULL_FACE`.
const GL_CULL_FACE: u32 = 0x0B44;
/// `GL_DITHER`.
const GL_DITHER: u32 = 0x0BD0;
/// `GL_DEPTH_TEST`.
const GL_DEPTH_TEST: u32 = 0x0B71;
/// `GL_SCISSOR_TEST`.
const GL_SCISSOR_TEST: u32 = 0x0C11;

/// The size of the buffer for an info log, `char buffer[1024]` in C++.
const INFO_LOG_BUFFER_SIZE: usize = 1024;

/// The GL calls that `GlHelper` makes, besides the binders' calls.
pub trait GlHelperCalls: GlBindingCalls {
    /// `glCreateShader(type)`.
    fn create_shader(&self, shader_type: u32) -> u32;
    /// `glShaderSource(shader, 1, &src, nullptr)`.
    fn shader_source(&self, shader: u32, source: &str);
    /// `glCompileShader(shader)`.
    fn compile_shader(&self, shader: u32);
    /// `glGetShaderiv(shader, pname, &value)`.
    fn get_shaderiv(&self, shader: u32, pname: u32) -> i32;
    /// `glGetShaderInfoLog(shader, max_length, &length, buffer)`: the log, at
    /// most `max_length` bytes.
    fn get_shader_info_log(&self, shader: u32, max_length: usize) -> Vec<u8>;
    /// `glDeleteShader(shader)`.
    fn delete_shader(&self, shader: u32);
    /// `glCreateProgram()`.
    fn create_program(&self) -> u32;
    /// `glAttachShader(program, shader)`.
    fn attach_shader(&self, program: u32, shader: u32);
    /// `glLinkProgram(program)`.
    fn link_program(&self, program: u32);
    /// `glGetProgramiv(program, pname, &value)`.
    fn get_programiv(&self, program: u32, pname: u32) -> i32;
    /// `glGetProgramInfoLog(program, max_length, &length, buffer)`: the log, at
    /// most `max_length` bytes.
    fn get_program_info_log(&self, program: u32, max_length: usize) -> Vec<u8>;
    /// `glDeleteProgram(program)`.
    fn delete_program(&self, program: u32);
    /// `glGenBuffersARB(1, &buffer)`: a new buffer name.
    fn gen_buffer(&self) -> u32;
    /// `glBufferData(target, size, data, usage)`.
    fn buffer_data(&self, target: u32, data: &[u8], usage: u32);
    /// `glDrawArrays(mode, first, count)`.
    fn draw_arrays(&self, mode: u32, first: i32, count: i32);
}

/// `GLHelper`: shader, program and quad helpers. The class has only static
/// functions, so this is a unit struct with associated functions.
pub struct GlHelper;

impl GlHelper {
    /// `CompileShader(type, src)`: creates a shader and compiles it. The
    /// compile status is not checked.
    pub fn compile_shader(gl: &dyn GlHelperCalls, shader_type: u32, src: &str) -> u32 {
        let shader = gl.create_shader(shader_type);
        gl.shader_source(shader, src);
        gl.compile_shader(shader);
        shader
    }

    /// `LoadShader(type, src)`: compiles a shader. If it fails, the shader is
    /// deleted and 0 is returned. In debug builds the failed `DCHECK_EQ`
    /// stops the process first, as in C++.
    pub fn load_shader(gl: &dyn GlHelperCalls, shader_type: u32, src: &str) -> u32 {
        let mut shader = Self::compile_shader(gl, shader_type, src);
        let value = gl.get_shaderiv(shader, GL_COMPILE_STATUS);
        if value == 0 {
            let log = gl.get_shader_info_log(shader, INFO_LOG_BUFFER_SIZE);
            debug_assert_eq!(
                1,
                value,
                "Error compiling shader: {}",
                String::from_utf8_lossy(&log)
            );
            gl.delete_shader(shader);
            shader = 0;
        }
        shader
    }

    /// `LinkProgram(vertex_shader, fragment_shader)`: creates a program with
    /// the two shaders attached, and links it. The link status is not checked.
    pub fn link_program(gl: &dyn GlHelperCalls, vertex_shader: u32, fragment_shader: u32) -> u32 {
        let program = gl.create_program();
        gl.attach_shader(program, vertex_shader);
        gl.attach_shader(program, fragment_shader);
        gl.link_program(program);
        program
    }

    /// `SetupProgram(vertex_shader, fragment_shader)`: links a program. If the
    /// link fails, the program is deleted and 0 is returned. In debug builds
    /// the failed `DCHECK_EQ` stops the process first, as in C++.
    pub fn setup_program(gl: &dyn GlHelperCalls, vertex_shader: u32, fragment_shader: u32) -> u32 {
        let mut program = Self::link_program(gl, vertex_shader, fragment_shader);
        let linked = gl.get_programiv(program, GL_LINK_STATUS);
        if linked == 0 {
            let log = gl.get_program_info_log(program, INFO_LOG_BUFFER_SIZE);
            debug_assert_eq!(
                1,
                linked,
                "Error linking program: {}",
                String::from_utf8_lossy(&log)
            );
            gl.delete_program(program);
            program = 0;
        }
        program
    }

    /// `SetupQuadVertexBuffer()`: a buffer with the four corners of the screen
    /// as a triangle strip.
    pub fn setup_quad_vertex_buffer(gl: &dyn GlHelperCalls) -> u32 {
        let vertex_buffer = gl.gen_buffer();
        let _buffer_binder = ScopedBufferBinder::new(gl, GL_ARRAY_BUFFER, vertex_buffer);
        let data: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
        let bytes: Vec<u8> = data.iter().flat_map(|value| value.to_ne_bytes()).collect();
        gl.buffer_data(GL_ARRAY_BUFFER, &bytes, GL_STATIC_DRAW);
        vertex_buffer
    }

    /// `DrawQuad(vertex_buffer)`: draws the quad with the attribute 0 and the
    /// state that it needs, and restores the state after it.
    pub fn draw_quad(gl: &dyn GlHelperCalls, vertex_buffer: u32) {
        let _buffer_binder = ScopedBufferBinder::new(gl, GL_ARRAY_BUFFER, vertex_buffer);
        let _vertex_attrib_array = ScopedVertexAttribArray::new(
            gl,
            0,
            2,
            GL_FLOAT,
            GL_FALSE,
            (std::mem::size_of::<f32>() * 2) as i32,
            0,
        );
        let _disable_blending = ScopedCapability::new(gl, GL_BLEND, GL_FALSE);
        let _disable_culling = ScopedCapability::new(gl, GL_CULL_FACE, GL_FALSE);
        let _disable_dithering = ScopedCapability::new(gl, GL_DITHER, GL_FALSE);
        let _disable_depth_test = ScopedCapability::new(gl, GL_DEPTH_TEST, GL_FALSE);
        let _disable_scissor_test = ScopedCapability::new(gl, GL_SCISSOR_TEST, GL_FALSE);
        let _color_mask = ScopedColorMask::new(gl, GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
        gl.draw_arrays(GL_TRIANGLE_STRIP, 0, 4);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/gl2_types.h`: the GL types of the OpenGL ES 2
//! headers, with the sizes of the LP64 platforms (Linux and ChromeOS).

use std::ffi::c_void;

pub type GLenum = u32;
pub type GLbitfield = u32;
pub type GLuint = u32;
pub type GLint = i32;
pub type GLsizei = i32;
pub type GLboolean = u8;
pub type GLbyte = i8;
pub type GLshort = i16;
pub type GLubyte = u8;
pub type GLushort = u16;
/// `unsigned long`, which is 64 bits on LP64 platforms.
pub type GLulong = u64;
pub type GLfloat = f32;
pub type GLclampf = f32;
pub type GLdouble = f64;
pub type GLclampd = f64;
pub type GLvoid = c_void;
/// `khronos_intptr_t`.
pub type GLintptr = isize;
/// `khronos_ssize_t`.
pub type GLsizeiptr = isize;
/// `struct __GLsync*`: an opaque pointer that is never dereferenced here.
pub type GLsync = *mut c_void;
pub type GLint64 = i64;
pub type GLuint64 = u64;

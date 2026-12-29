// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `Do*` functions of the passthrough decoder, as a trait.
//!
//! `gpu/command_buffer/service/gles2_cmd_decoder_passthrough_doer_prototypes.h`
//! lists them as members of `GLES2DecoderPassthroughImpl`. Each one is a method
//! here, with the same name in snake case, and the same parameters in the same
//! order. The decoder implements the trait.
//!
//! Pointer parameters become Rust types, as follows:
//!
//! - `const T*` and `const volatile T*` input arrays become `&[T]`. The
//!   caller copies the data out of shared memory into the slice first.
//! - `T*` output arrays, and `volatile T*` arrays that the decoder fills,
//!   become `&mut [T]`. The `bufsize` parameters say how many values the
//!   decoder may write, as in C++.
//! - Output parameters that hold one value, such as `uint32_t* result`, become
//!   `&mut T`.
//! - `GLsizei* length` may be null in C++, so it is `Option<&mut GLsizei>`.
//! - `std::string*` and `std::vector<uint8_t>*` become `&mut Vec<u8>`, because
//!   C++ strings may hold any bytes.
//! - `const char*` and `void*` data become byte slices. Names are not checked
//!   for UTF-8.
//!
//! The `DisjointValueSync` type is in the GPU timer code, which is not ported
//! here, so it is an associated type.

use gpu_command_buffer_s1::command_buffer_id::CommandBufferId;
use gpu_command_buffer_s1::constants::error;
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s3::gl2_types::*;
use ui_gfx_s3::color_space::ColorSpace;

/// The `Do*` functions of `GLES2DecoderPassthroughImpl`.
pub trait PassthroughDoers {
    /// `gpu::DisjointValueSync`, the counter that the GPU bumps.
    type DisjointValueSync;

    /// `DoActiveTexture`.
    fn do_active_texture(&mut self, texture: GLenum) -> error::Error;

    /// `DoAttachShader`.
    fn do_attach_shader(&mut self, program: GLuint, shader: GLuint) -> error::Error;

    /// `DoBindAttribLocation`.
    fn do_bind_attrib_location(
        &mut self,
        program: GLuint,
        index: GLuint,
        name: &[u8],
    ) -> error::Error;

    /// `DoBindBuffer`.
    fn do_bind_buffer(&mut self, target: GLenum, buffer: GLuint) -> error::Error;

    /// `DoBindBufferBase`.
    fn do_bind_buffer_base(
        &mut self,
        target: GLenum,
        index: GLuint,
        buffer: GLuint,
    ) -> error::Error;

    /// `DoBindBufferRange`.
    fn do_bind_buffer_range(
        &mut self,
        target: GLenum,
        index: GLuint,
        buffer: GLuint,
        offset: GLintptr,
        size: GLsizeiptr,
    ) -> error::Error;

    /// `DoBindFramebuffer`.
    fn do_bind_framebuffer(&mut self, target: GLenum, framebuffer: GLuint) -> error::Error;

    /// `DoBindRenderbuffer`.
    fn do_bind_renderbuffer(&mut self, target: GLenum, renderbuffer: GLuint) -> error::Error;

    /// `DoBindSampler`.
    fn do_bind_sampler(&mut self, unit: GLuint, sampler: GLuint) -> error::Error;

    /// `DoBindTexture`.
    fn do_bind_texture(&mut self, target: GLenum, texture: GLuint) -> error::Error;

    /// `DoBindTransformFeedback`.
    fn do_bind_transform_feedback(
        &mut self,
        target: GLenum,
        transformfeedback: GLuint,
    ) -> error::Error;

    /// `DoBlendColor`.
    fn do_blend_color(
        &mut self,
        red: GLclampf,
        green: GLclampf,
        blue: GLclampf,
        alpha: GLclampf,
    ) -> error::Error;

    /// `DoBlendEquation`.
    fn do_blend_equation(&mut self, mode: GLenum) -> error::Error;

    /// `DoBlendEquationSeparate`.
    fn do_blend_equation_separate(&mut self, mode_rgb: GLenum, mode_alpha: GLenum) -> error::Error;

    /// `DoBlendFunc`.
    fn do_blend_func(&mut self, sfactor: GLenum, dfactor: GLenum) -> error::Error;

    /// `DoBlendFuncSeparate`.
    fn do_blend_func_separate(
        &mut self,
        src_rgb: GLenum,
        dst_rgb: GLenum,
        src_alpha: GLenum,
        dst_alpha: GLenum,
    ) -> error::Error;

    /// `DoBufferData`.
    fn do_buffer_data(
        &mut self,
        target: GLenum,
        size: GLsizeiptr,
        data: &[u8],
        usage: GLenum,
    ) -> error::Error;

    /// `DoBufferSubData`.
    fn do_buffer_sub_data(
        &mut self,
        target: GLenum,
        offset: GLintptr,
        size: GLsizeiptr,
        data: &[u8],
    ) -> error::Error;

    /// `DoCheckFramebufferStatus`.
    fn do_check_framebuffer_status(&mut self, target: GLenum, result: &mut u32) -> error::Error;

    /// `DoClear`.
    fn do_clear(&mut self, mask: GLbitfield) -> error::Error;

    /// `DoClearBufferfi`.
    fn do_clear_bufferfi(
        &mut self,
        buffer: GLenum,
        drawbuffers: GLint,
        depth: GLfloat,
        stencil: GLint,
    ) -> error::Error;

    /// `DoClearBufferfv`.
    fn do_clear_bufferfv(
        &mut self,
        buffer: GLenum,
        drawbuffers: GLint,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoClearBufferiv`.
    fn do_clear_bufferiv(
        &mut self,
        buffer: GLenum,
        drawbuffers: GLint,
        value: &[GLint],
    ) -> error::Error;

    /// `DoClearBufferuiv`.
    fn do_clear_bufferuiv(
        &mut self,
        buffer: GLenum,
        drawbuffers: GLint,
        value: &[GLuint],
    ) -> error::Error;

    /// `DoClearColor`.
    fn do_clear_color(
        &mut self,
        red: GLclampf,
        green: GLclampf,
        blue: GLclampf,
        alpha: GLclampf,
    ) -> error::Error;

    /// `DoClearDepthf`.
    fn do_clear_depthf(&mut self, depth: GLclampf) -> error::Error;

    /// `DoClearStencil`.
    fn do_clear_stencil(&mut self, s: GLint) -> error::Error;

    /// `DoClientWaitSync`.
    fn do_client_wait_sync(
        &mut self,
        sync: GLuint,
        flags: GLbitfield,
        timeout: GLuint64,
        result: &mut GLenum,
    ) -> error::Error;

    /// `DoColorMask`.
    fn do_color_mask(
        &mut self,
        red: GLboolean,
        green: GLboolean,
        blue: GLboolean,
        alpha: GLboolean,
    ) -> error::Error;

    /// `DoCompileShader`.
    fn do_compile_shader(&mut self, shader: GLuint) -> error::Error;

    /// `DoCompressedTexImage2D`.
    fn do_compressed_tex_image2d(
        &mut self,
        target: GLenum,
        level: GLint,
        internalformat: GLenum,
        width: GLsizei,
        height: GLsizei,
        border: GLint,
        image_size: GLsizei,
        data: &[u8],
    ) -> error::Error;

    /// `DoCompressedTexSubImage2D`.
    fn do_compressed_tex_sub_image2d(
        &mut self,
        target: GLenum,
        level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        image_size: GLsizei,
        data: &[u8],
    ) -> error::Error;

    /// `DoCompressedTexImage3D`.
    fn do_compressed_tex_image3d(
        &mut self,
        target: GLenum,
        level: GLint,
        internalformat: GLenum,
        width: GLsizei,
        height: GLsizei,
        depth: GLsizei,
        border: GLint,
        image_size: GLsizei,
        data: &[u8],
    ) -> error::Error;

    /// `DoCompressedTexSubImage3D`.
    fn do_compressed_tex_sub_image3d(
        &mut self,
        target: GLenum,
        level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        zoffset: GLint,
        width: GLsizei,
        height: GLsizei,
        depth: GLsizei,
        format: GLenum,
        image_size: GLsizei,
        data: &[u8],
    ) -> error::Error;

    /// `DoContextVisibilityHintCHROMIUM`.
    fn do_context_visibility_hint_chromium(&mut self, visibility: GLboolean) -> error::Error;

    /// `DoCopyBufferSubData`.
    fn do_copy_buffer_sub_data(
        &mut self,
        readtarget: GLenum,
        writetarget: GLenum,
        readoffset: GLintptr,
        writeoffset: GLintptr,
        size: GLsizeiptr,
    ) -> error::Error;

    /// `DoCopyTexImage2D`.
    fn do_copy_tex_image2d(
        &mut self,
        target: GLenum,
        level: GLint,
        internalformat: GLenum,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        border: GLint,
    ) -> error::Error;

    /// `DoCopyTexSubImage2D`.
    fn do_copy_tex_sub_image2d(
        &mut self,
        target: GLenum,
        level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoCopyTexSubImage3D`.
    fn do_copy_tex_sub_image3d(
        &mut self,
        target: GLenum,
        level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        zoffset: GLint,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoCreateProgram`.
    fn do_create_program(&mut self, client_id: GLuint) -> error::Error;

    /// `DoCreateShader`.
    fn do_create_shader(&mut self, r#type: GLenum, client_id: GLuint) -> error::Error;

    /// `DoCullFace`.
    fn do_cull_face(&mut self, mode: GLenum) -> error::Error;

    /// `DoDeleteBuffers`.
    fn do_delete_buffers(&mut self, n: GLsizei, buffers: &[GLuint]) -> error::Error;

    /// `DoDeleteFramebuffers`.
    fn do_delete_framebuffers(&mut self, n: GLsizei, framebuffers: &[GLuint]) -> error::Error;

    /// `DoDeleteProgram`.
    fn do_delete_program(&mut self, program: GLuint) -> error::Error;

    /// `DoDeleteRenderbuffers`.
    fn do_delete_renderbuffers(&mut self, n: GLsizei, renderbuffers: &[GLuint]) -> error::Error;

    /// `DoDeleteSamplers`.
    fn do_delete_samplers(&mut self, n: GLsizei, samplers: &[GLuint]) -> error::Error;

    /// `DoDeleteSync`.
    fn do_delete_sync(&mut self, sync: GLuint) -> error::Error;

    /// `DoDeleteShader`.
    fn do_delete_shader(&mut self, shader: GLuint) -> error::Error;

    /// `DoDeleteTextures`.
    fn do_delete_textures(&mut self, n: GLsizei, textures: &[GLuint]) -> error::Error;

    /// `DoDeleteTransformFeedbacks`.
    fn do_delete_transform_feedbacks(&mut self, n: GLsizei, ids: &[GLuint]) -> error::Error;

    /// `DoDepthFunc`.
    fn do_depth_func(&mut self, func: GLenum) -> error::Error;

    /// `DoDepthMask`.
    fn do_depth_mask(&mut self, flag: GLboolean) -> error::Error;

    /// `DoDepthRangef`.
    fn do_depth_rangef(&mut self, z_near: GLclampf, z_far: GLclampf) -> error::Error;

    /// `DoDetachShader`.
    fn do_detach_shader(&mut self, program: GLuint, shader: GLuint) -> error::Error;

    /// `DoDisable`.
    fn do_disable(&mut self, cap: GLenum) -> error::Error;

    /// `DoDisableVertexAttribArray`.
    fn do_disable_vertex_attrib_array(&mut self, index: GLuint) -> error::Error;

    /// `DoDrawArrays`.
    fn do_draw_arrays(&mut self, mode: GLenum, first: GLint, count: GLsizei) -> error::Error;

    /// `DoDrawElements`.
    fn do_draw_elements(
        &mut self,
        mode: GLenum,
        count: GLsizei,
        r#type: GLenum,
        indices: &[u8],
    ) -> error::Error;

    /// `DoEnable`.
    fn do_enable(&mut self, cap: GLenum) -> error::Error;

    /// `DoEnableVertexAttribArray`.
    fn do_enable_vertex_attrib_array(&mut self, index: GLuint) -> error::Error;

    /// `DoFenceSync`.
    fn do_fence_sync(
        &mut self,
        condition: GLenum,
        flags: GLbitfield,
        client_id: GLuint,
    ) -> error::Error;

    /// `DoFinish`.
    fn do_finish(&mut self) -> error::Error;

    /// `DoFlush`.
    fn do_flush(&mut self) -> error::Error;

    /// `DoFramebufferParameteri`.
    fn do_framebuffer_parameteri(
        &mut self,
        target: GLenum,
        pname: GLenum,
        param: GLint,
    ) -> error::Error;

    /// `DoFramebufferRenderbuffer`.
    fn do_framebuffer_renderbuffer(
        &mut self,
        target: GLenum,
        attachment: GLenum,
        renderbuffertarget: GLenum,
        renderbuffer: GLuint,
    ) -> error::Error;

    /// `DoFramebufferTexture2D`.
    fn do_framebuffer_texture2d(
        &mut self,
        target: GLenum,
        attachment: GLenum,
        textarget: GLenum,
        texture: GLuint,
        level: GLint,
    ) -> error::Error;

    /// `DoFramebufferTextureLayer`.
    fn do_framebuffer_texture_layer(
        &mut self,
        target: GLenum,
        attachment: GLenum,
        texture: GLuint,
        level: GLint,
        layer: GLint,
    ) -> error::Error;

    /// `DoFramebufferTextureMultiviewOVR`.
    fn do_framebuffer_texture_multiview_ovr(
        &mut self,
        target: GLenum,
        attachment: GLenum,
        texture: GLuint,
        level: GLint,
        base_view_index: GLint,
        num_views: GLsizei,
    ) -> error::Error;

    /// `DoFrontFace`.
    fn do_front_face(&mut self, mode: GLenum) -> error::Error;

    /// `DoGenBuffers`.
    fn do_gen_buffers(&mut self, n: GLsizei, buffers: &mut [GLuint]) -> error::Error;

    /// `DoGenerateMipmap`.
    fn do_generate_mipmap(&mut self, target: GLenum) -> error::Error;

    /// `DoGenFramebuffers`.
    fn do_gen_framebuffers(&mut self, n: GLsizei, framebuffers: &mut [GLuint]) -> error::Error;

    /// `DoGenRenderbuffers`.
    fn do_gen_renderbuffers(&mut self, n: GLsizei, renderbuffers: &mut [GLuint]) -> error::Error;

    /// `DoGenSamplers`.
    fn do_gen_samplers(&mut self, n: GLsizei, samplers: &mut [GLuint]) -> error::Error;

    /// `DoGenTextures`.
    fn do_gen_textures(&mut self, n: GLsizei, textures: &mut [GLuint]) -> error::Error;

    /// `DoGenTransformFeedbacks`.
    fn do_gen_transform_feedbacks(&mut self, n: GLsizei, ids: &mut [GLuint]) -> error::Error;

    /// `DoGetActiveAttrib`.
    fn do_get_active_attrib(
        &mut self,
        program: GLuint,
        index: GLuint,
        size: &mut GLint,
        r#type: &mut GLenum,
        name: &mut Vec<u8>,
        success: &mut i32,
    ) -> error::Error;

    /// `DoGetActiveUniform`.
    fn do_get_active_uniform(
        &mut self,
        program: GLuint,
        index: GLuint,
        size: &mut GLint,
        r#type: &mut GLenum,
        name: &mut Vec<u8>,
        success: &mut i32,
    ) -> error::Error;

    /// `DoGetActiveUniformBlockiv`.
    fn do_get_active_uniform_blockiv(
        &mut self,
        program: GLuint,
        index: GLuint,
        pname: GLenum,
        buf_size: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetActiveUniformBlockName`.
    fn do_get_active_uniform_block_name(
        &mut self,
        program: GLuint,
        index: GLuint,
        name: &mut Vec<u8>,
    ) -> error::Error;

    /// `DoGetActiveUniformsiv`.
    fn do_get_active_uniformsiv(
        &mut self,
        program: GLuint,
        count: GLsizei,
        indices: &[GLuint],
        pname: GLenum,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetAttachedShaders`.
    fn do_get_attached_shaders(
        &mut self,
        program: GLuint,
        maxcount: GLsizei,
        count: &mut GLsizei,
        shaders: &mut [GLuint],
    ) -> error::Error;

    /// `DoGetAttribLocation`.
    fn do_get_attrib_location(
        &mut self,
        program: GLuint,
        name: &[u8],
        result: &mut GLint,
    ) -> error::Error;

    /// `DoGetBooleanv`.
    fn do_get_booleanv(
        &mut self,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLboolean],
    ) -> error::Error;

    /// `DoGetBufferParameteri64v`.
    fn do_get_buffer_parameteri64v(
        &mut self,
        target: GLenum,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint64],
    ) -> error::Error;

    /// `DoGetBufferParameteriv`.
    fn do_get_buffer_parameteriv(
        &mut self,
        target: GLenum,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetBufferSubDataCHROMIUM`.
    fn do_get_buffer_sub_data_chromium(
        &mut self,
        target: GLenum,
        offset: GLintptr,
        size: GLsizeiptr,
        data: &mut [u8],
    ) -> error::Error;

    /// `DoGetError`.
    fn do_get_error(&mut self, result: &mut u32) -> error::Error;

    /// `DoGetFloatv`.
    fn do_get_floatv(
        &mut self,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLfloat],
    ) -> error::Error;

    /// `DoGetFragDataLocation`.
    fn do_get_frag_data_location(
        &mut self,
        program: GLuint,
        name: &[u8],
        result: &mut GLint,
    ) -> error::Error;

    /// `DoGetFramebufferAttachmentParameteriv`.
    fn do_get_framebuffer_attachment_parameteriv(
        &mut self,
        target: GLenum,
        attachment: GLenum,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetInteger64v`.
    fn do_get_integer64v(
        &mut self,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint64],
    ) -> error::Error;

    /// `DoGetIntegeri_v`.
    fn do_get_integeri_v(
        &mut self,
        pname: GLenum,
        index: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        data: &mut [GLint],
    ) -> error::Error;

    /// `DoGetInteger64i_v`.
    fn do_get_integer64i_v(
        &mut self,
        pname: GLenum,
        index: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        data: &mut [GLint64],
    ) -> error::Error;

    /// `DoGetIntegerv`.
    fn do_get_integerv(
        &mut self,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetInternalformativ`.
    fn do_get_internalformativ(
        &mut self,
        target: GLenum,
        format: GLenum,
        pname: GLenum,
        buf_size: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetProgramiv`.
    fn do_get_programiv(
        &mut self,
        program: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetProgramInfoLog`.
    fn do_get_program_info_log(&mut self, program: GLuint, infolog: &mut Vec<u8>) -> error::Error;

    /// `DoGetRenderbufferParameteriv`.
    fn do_get_renderbuffer_parameteriv(
        &mut self,
        target: GLenum,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetSamplerParameterfv`.
    fn do_get_sampler_parameterfv(
        &mut self,
        sampler: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLfloat],
    ) -> error::Error;

    /// `DoGetSamplerParameteriv`.
    fn do_get_sampler_parameteriv(
        &mut self,
        sampler: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetShaderiv`.
    fn do_get_shaderiv(
        &mut self,
        shader: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetShaderInfoLog`.
    fn do_get_shader_info_log(&mut self, shader: GLuint, infolog: &mut Vec<u8>) -> error::Error;

    /// `DoGetShaderPrecisionFormat`.
    fn do_get_shader_precision_format(
        &mut self,
        shadertype: GLenum,
        precisiontype: GLenum,
        range: &mut [GLint],
        precision: &mut GLint,
        success: &mut i32,
    ) -> error::Error;

    /// `DoGetShaderSource`.
    fn do_get_shader_source(&mut self, shader: GLuint, source: &mut Vec<u8>) -> error::Error;

    /// `DoGetString`.
    fn do_get_string(&mut self, name: GLenum, bucket_id: u32) -> error::Error;

    /// `DoGetSynciv`.
    fn do_get_synciv(
        &mut self,
        sync: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        values: &mut [GLint],
    ) -> error::Error;

    /// `DoGetTexParameterfv`.
    fn do_get_tex_parameterfv(
        &mut self,
        target: GLenum,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLfloat],
    ) -> error::Error;

    /// `DoGetTexParameteriv`.
    fn do_get_tex_parameteriv(
        &mut self,
        target: GLenum,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetTransformFeedbackVarying`.
    fn do_get_transform_feedback_varying(
        &mut self,
        program: GLuint,
        index: GLuint,
        size: &mut GLsizei,
        r#type: &mut GLenum,
        name: &mut Vec<u8>,
        success: &mut i32,
    ) -> error::Error;

    /// `DoGetUniformBlockIndex`.
    fn do_get_uniform_block_index(
        &mut self,
        program: GLuint,
        name: &[u8],
        index: &mut [GLint],
    ) -> error::Error;

    /// `DoGetUniformfv`.
    fn do_get_uniformfv(
        &mut self,
        program: GLuint,
        location: GLint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLfloat],
    ) -> error::Error;

    /// `DoGetUniformiv`.
    fn do_get_uniformiv(
        &mut self,
        program: GLuint,
        location: GLint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetUniformuiv`.
    fn do_get_uniformuiv(
        &mut self,
        program: GLuint,
        location: GLint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLuint],
    ) -> error::Error;

    /// `DoGetUniformIndices`.
    fn do_get_uniform_indices(
        &mut self,
        program: GLuint,
        count: GLsizei,
        names: &[&[u8]],
        buf_size: GLsizei,
        indices: &mut [GLuint],
    ) -> error::Error;

    /// `DoGetUniformLocation`.
    fn do_get_uniform_location(
        &mut self,
        program: GLuint,
        name: &[u8],
        location: &mut [GLint],
    ) -> error::Error;

    /// `DoGetVertexAttribfv`.
    fn do_get_vertex_attribfv(
        &mut self,
        index: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLfloat],
    ) -> error::Error;

    /// `DoGetVertexAttribiv`.
    fn do_get_vertex_attribiv(
        &mut self,
        index: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetVertexAttribIiv`.
    fn do_get_vertex_attrib_iiv(
        &mut self,
        index: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetVertexAttribIuiv`.
    fn do_get_vertex_attrib_iuiv(
        &mut self,
        index: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLuint],
    ) -> error::Error;

    /// `DoGetVertexAttribPointerv`.
    fn do_get_vertex_attrib_pointerv(
        &mut self,
        index: GLuint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        pointer: &mut GLuint,
    ) -> error::Error;

    /// `DoHint`.
    fn do_hint(&mut self, target: GLenum, mode: GLenum) -> error::Error;

    /// `DoInvalidateFramebuffer`.
    fn do_invalidate_framebuffer(
        &mut self,
        target: GLenum,
        count: GLsizei,
        attachments: &[GLenum],
    ) -> error::Error;

    /// `DoInvalidateSubFramebuffer`.
    fn do_invalidate_sub_framebuffer(
        &mut self,
        target: GLenum,
        count: GLsizei,
        attachments: &[GLenum],
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoIsBuffer`.
    fn do_is_buffer(&mut self, buffer: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsEnabled`.
    fn do_is_enabled(&mut self, cap: GLenum, result: &mut u32) -> error::Error;

    /// `DoIsFramebuffer`.
    fn do_is_framebuffer(&mut self, framebuffer: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsProgram`.
    fn do_is_program(&mut self, program: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsRenderbuffer`.
    fn do_is_renderbuffer(&mut self, renderbuffer: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsSampler`.
    fn do_is_sampler(&mut self, sampler: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsShader`.
    fn do_is_shader(&mut self, shader: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsSync`.
    fn do_is_sync(&mut self, sync: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsTexture`.
    fn do_is_texture(&mut self, texture: GLuint, result: &mut u32) -> error::Error;

    /// `DoIsTransformFeedback`.
    fn do_is_transform_feedback(
        &mut self,
        transformfeedback: GLuint,
        result: &mut u32,
    ) -> error::Error;

    /// `DoLineWidth`.
    fn do_line_width(&mut self, width: GLfloat) -> error::Error;

    /// `DoLinkProgram`.
    fn do_link_program(&mut self, program: GLuint) -> error::Error;

    /// `DoMultiDrawBeginCHROMIUM`.
    fn do_multi_draw_begin_chromium(&mut self, drawcount: GLsizei) -> error::Error;

    /// `DoMultiDrawEndCHROMIUM`.
    fn do_multi_draw_end_chromium(&mut self) -> error::Error;

    /// `DoPauseTransformFeedback`.
    fn do_pause_transform_feedback(&mut self) -> error::Error;

    /// `DoPixelStorei`.
    fn do_pixel_storei(&mut self, pname: GLenum, param: GLint) -> error::Error;

    /// `DoPolygonOffset`.
    fn do_polygon_offset(&mut self, factor: GLfloat, units: GLfloat) -> error::Error;

    /// `DoReadBuffer`.
    fn do_read_buffer(&mut self, src: GLenum) -> error::Error;

    /// `DoWritePixelsYUVINTERNAL`.
    fn do_write_pixels_yuvinternal(
        &mut self,
        src_width: GLuint,
        src_height: GLuint,
        src_row_bytes_plane1: GLuint,
        src_row_bytes_plane2: GLuint,
        src_row_bytes_plane3: GLuint,
        src_row_bytes_plane4: GLuint,
        src_yuv_plane_config: GLuint,
        src_yuv_subsampling: GLuint,
        src_yuv_datatype: GLuint,
        shm_id: GLint,
        shm_offset: GLuint,
        pixels_offset_plane1: GLuint,
        pixels_offset_plane2: GLuint,
        pixels_offset_plane3: GLuint,
        pixels_offset_plane4: GLuint,
    ) -> error::Error;

    /// `DoReadbackARGBImagePixelsINTERNAL`.
    fn do_readback_argb_image_pixels_internal(
        &mut self,
        src_x: GLint,
        src_y: GLint,
        plane_index: GLint,
        dst_width: GLuint,
        dst_height: GLuint,
        row_bytes: GLuint,
        dst_sk_color_type: GLuint,
        dst_sk_alpha_type: GLuint,
        shm_id: GLint,
        shm_offset: GLuint,
        color_space_offset: GLuint,
        pixels_offset: GLuint,
        mailbox_offset: GLuint,
    ) -> error::Error;

    /// `DoReadPixels`.
    fn do_read_pixels(
        &mut self,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        r#type: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        columns: &mut GLsizei,
        rows: &mut GLsizei,
        pixels: &mut [u8],
        success: &mut i32,
    ) -> error::Error;

    /// `DoReadPixelsAsync`.
    fn do_read_pixels_async(
        &mut self,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        r#type: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        columns: &mut GLsizei,
        rows: &mut GLsizei,
        pixels_shm_id: u32,
        pixels_shm_offset: u32,
        result_shm_id: u32,
        result_shm_offset: u32,
    ) -> error::Error;

    /// `DoReleaseShaderCompiler`.
    fn do_release_shader_compiler(&mut self) -> error::Error;

    /// `DoRenderbufferStorage`.
    fn do_renderbuffer_storage(
        &mut self,
        target: GLenum,
        internalformat: GLenum,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoResumeTransformFeedback`.
    fn do_resume_transform_feedback(&mut self) -> error::Error;

    /// `DoSampleCoverage`.
    fn do_sample_coverage(&mut self, value: GLclampf, invert: GLboolean) -> error::Error;

    /// `DoSamplerParameterf`.
    fn do_sampler_parameterf(
        &mut self,
        sampler: GLuint,
        pname: GLenum,
        param: GLfloat,
    ) -> error::Error;

    /// `DoSamplerParameterfv`.
    fn do_sampler_parameterfv(
        &mut self,
        sampler: GLuint,
        pname: GLenum,
        params: &[GLfloat],
    ) -> error::Error;

    /// `DoSamplerParameteri`.
    fn do_sampler_parameteri(
        &mut self,
        sampler: GLuint,
        pname: GLenum,
        param: GLint,
    ) -> error::Error;

    /// `DoSamplerParameteriv`.
    fn do_sampler_parameteriv(
        &mut self,
        sampler: GLuint,
        pname: GLenum,
        params: &[GLint],
    ) -> error::Error;

    /// `DoScissor`.
    fn do_scissor(&mut self, x: GLint, y: GLint, width: GLsizei, height: GLsizei) -> error::Error;

    /// `DoShaderBinary`.
    fn do_shader_binary(
        &mut self,
        n: GLsizei,
        shaders: &[GLuint],
        binaryformat: GLenum,
        binary: &[u8],
        length: Option<&mut GLsizei>,
    ) -> error::Error;

    /// `DoShaderSource`.
    fn do_shader_source(
        &mut self,
        shader: GLuint,
        count: GLsizei,
        str: &[&[u8]],
        length: Option<&mut GLsizei>,
    ) -> error::Error;

    /// `DoStencilFunc`.
    fn do_stencil_func(&mut self, func: GLenum, r#ref: GLint, mask: GLuint) -> error::Error;

    /// `DoStencilFuncSeparate`.
    fn do_stencil_func_separate(
        &mut self,
        face: GLenum,
        func: GLenum,
        r#ref: GLint,
        mask: GLuint,
    ) -> error::Error;

    /// `DoStencilMask`.
    fn do_stencil_mask(&mut self, mask: GLuint) -> error::Error;

    /// `DoStencilMaskSeparate`.
    fn do_stencil_mask_separate(&mut self, face: GLenum, mask: GLuint) -> error::Error;

    /// `DoStencilOp`.
    fn do_stencil_op(&mut self, fail: GLenum, zfail: GLenum, zpass: GLenum) -> error::Error;

    /// `DoStencilOpSeparate`.
    fn do_stencil_op_separate(
        &mut self,
        face: GLenum,
        fail: GLenum,
        zfail: GLenum,
        zpass: GLenum,
    ) -> error::Error;

    /// `DoTexImage2D`.
    fn do_tex_image2d(
        &mut self,
        target: GLenum,
        level: GLint,
        internalformat: GLint,
        width: GLsizei,
        height: GLsizei,
        border: GLint,
        format: GLenum,
        r#type: GLenum,
        image_size: GLsizei,
        pixels: &[u8],
    ) -> error::Error;

    /// `DoTexImage3D`.
    fn do_tex_image3d(
        &mut self,
        target: GLenum,
        level: GLint,
        internalformat: GLint,
        width: GLsizei,
        height: GLsizei,
        depth: GLsizei,
        border: GLint,
        format: GLenum,
        r#type: GLenum,
        image_size: GLsizei,
        pixels: &[u8],
    ) -> error::Error;

    /// `DoTexParameterf`.
    fn do_tex_parameterf(&mut self, target: GLenum, pname: GLenum, param: GLfloat) -> error::Error;

    /// `DoTexParameterfv`.
    fn do_tex_parameterfv(
        &mut self,
        target: GLenum,
        pname: GLenum,
        params: &[GLfloat],
    ) -> error::Error;

    /// `DoTexParameteri`.
    fn do_tex_parameteri(&mut self, target: GLenum, pname: GLenum, param: GLint) -> error::Error;

    /// `DoTexParameteriv`.
    fn do_tex_parameteriv(
        &mut self,
        target: GLenum,
        pname: GLenum,
        params: &[GLint],
    ) -> error::Error;

    /// `DoTexStorage3D`.
    fn do_tex_storage3d(
        &mut self,
        target: GLenum,
        levels: GLsizei,
        internal_format: GLenum,
        width: GLsizei,
        height: GLsizei,
        depth: GLsizei,
    ) -> error::Error;

    /// `DoTexSubImage2D`.
    fn do_tex_sub_image2d(
        &mut self,
        target: GLenum,
        level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        r#type: GLenum,
        image_size: GLsizei,
        pixels: &[u8],
    ) -> error::Error;

    /// `DoTexSubImage3D`.
    fn do_tex_sub_image3d(
        &mut self,
        target: GLenum,
        level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        zoffset: GLint,
        width: GLsizei,
        height: GLsizei,
        depth: GLsizei,
        format: GLenum,
        r#type: GLenum,
        image_size: GLsizei,
        pixels: &[u8],
    ) -> error::Error;

    /// `DoTransformFeedbackVaryings`.
    fn do_transform_feedback_varyings(
        &mut self,
        program: GLuint,
        count: GLsizei,
        varyings: &[&[u8]],
        buffermode: GLenum,
    ) -> error::Error;

    /// `DoUniform1f`.
    fn do_uniform1f(&mut self, location: GLint, x: GLfloat) -> error::Error;

    /// `DoUniform1fv`.
    fn do_uniform1fv(&mut self, location: GLint, count: GLsizei, v: &[GLfloat]) -> error::Error;

    /// `DoUniform1i`.
    fn do_uniform1i(&mut self, location: GLint, x: GLint) -> error::Error;

    /// `DoUniform1iv`.
    fn do_uniform1iv(&mut self, location: GLint, count: GLsizei, v: &[GLint]) -> error::Error;

    /// `DoUniform1ui`.
    fn do_uniform1ui(&mut self, location: GLint, x: GLuint) -> error::Error;

    /// `DoUniform1uiv`.
    fn do_uniform1uiv(&mut self, location: GLint, count: GLsizei, v: &[GLuint]) -> error::Error;

    /// `DoUniform2f`.
    fn do_uniform2f(&mut self, location: GLint, x: GLfloat, y: GLfloat) -> error::Error;

    /// `DoUniform2fv`.
    fn do_uniform2fv(&mut self, location: GLint, count: GLsizei, v: &[GLfloat]) -> error::Error;

    /// `DoUniform2i`.
    fn do_uniform2i(&mut self, location: GLint, x: GLint, y: GLint) -> error::Error;

    /// `DoUniform2iv`.
    fn do_uniform2iv(&mut self, location: GLint, count: GLsizei, v: &[GLint]) -> error::Error;

    /// `DoUniform2ui`.
    fn do_uniform2ui(&mut self, location: GLint, x: GLuint, y: GLuint) -> error::Error;

    /// `DoUniform2uiv`.
    fn do_uniform2uiv(&mut self, location: GLint, count: GLsizei, v: &[GLuint]) -> error::Error;

    /// `DoUniform3f`.
    fn do_uniform3f(&mut self, location: GLint, x: GLfloat, y: GLfloat, z: GLfloat)
        -> error::Error;

    /// `DoUniform3fv`.
    fn do_uniform3fv(&mut self, location: GLint, count: GLsizei, v: &[GLfloat]) -> error::Error;

    /// `DoUniform3i`.
    fn do_uniform3i(&mut self, location: GLint, x: GLint, y: GLint, z: GLint) -> error::Error;

    /// `DoUniform3iv`.
    fn do_uniform3iv(&mut self, location: GLint, count: GLsizei, v: &[GLint]) -> error::Error;

    /// `DoUniform3ui`.
    fn do_uniform3ui(&mut self, location: GLint, x: GLuint, y: GLuint, z: GLuint) -> error::Error;

    /// `DoUniform3uiv`.
    fn do_uniform3uiv(&mut self, location: GLint, count: GLsizei, v: &[GLuint]) -> error::Error;

    /// `DoUniform4f`.
    fn do_uniform4f(
        &mut self,
        location: GLint,
        x: GLfloat,
        y: GLfloat,
        z: GLfloat,
        w: GLfloat,
    ) -> error::Error;

    /// `DoUniform4fv`.
    fn do_uniform4fv(&mut self, location: GLint, count: GLsizei, v: &[GLfloat]) -> error::Error;

    /// `DoUniform4i`.
    fn do_uniform4i(
        &mut self,
        location: GLint,
        x: GLint,
        y: GLint,
        z: GLint,
        w: GLint,
    ) -> error::Error;

    /// `DoUniform4iv`.
    fn do_uniform4iv(&mut self, location: GLint, count: GLsizei, v: &[GLint]) -> error::Error;

    /// `DoUniform4ui`.
    fn do_uniform4ui(
        &mut self,
        location: GLint,
        x: GLuint,
        y: GLuint,
        z: GLuint,
        w: GLuint,
    ) -> error::Error;

    /// `DoUniform4uiv`.
    fn do_uniform4uiv(&mut self, location: GLint, count: GLsizei, v: &[GLuint]) -> error::Error;

    /// `DoUniformBlockBinding`.
    fn do_uniform_block_binding(
        &mut self,
        program: GLuint,
        index: GLuint,
        binding: GLuint,
    ) -> error::Error;

    /// `DoUniformMatrix2fv`.
    fn do_uniform_matrix2fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix2x3fv`.
    fn do_uniform_matrix2x3fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix2x4fv`.
    fn do_uniform_matrix2x4fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix3fv`.
    fn do_uniform_matrix3fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix3x2fv`.
    fn do_uniform_matrix3x2fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix3x4fv`.
    fn do_uniform_matrix3x4fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix4fv`.
    fn do_uniform_matrix4fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix4x2fv`.
    fn do_uniform_matrix4x2fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUniformMatrix4x3fv`.
    fn do_uniform_matrix4x3fv(
        &mut self,
        location: GLint,
        count: GLsizei,
        transpose: GLboolean,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoUseProgram`.
    fn do_use_program(&mut self, program: GLuint) -> error::Error;

    /// `DoValidateProgram`.
    fn do_validate_program(&mut self, program: GLuint) -> error::Error;

    /// `DoVertexAttrib1f`.
    fn do_vertex_attrib1f(&mut self, indx: GLuint, x: GLfloat) -> error::Error;

    /// `DoVertexAttrib1fv`.
    fn do_vertex_attrib1fv(&mut self, indx: GLuint, values: &[GLfloat]) -> error::Error;

    /// `DoVertexAttrib2f`.
    fn do_vertex_attrib2f(&mut self, indx: GLuint, x: GLfloat, y: GLfloat) -> error::Error;

    /// `DoVertexAttrib2fv`.
    fn do_vertex_attrib2fv(&mut self, indx: GLuint, values: &[GLfloat]) -> error::Error;

    /// `DoVertexAttrib3f`.
    fn do_vertex_attrib3f(
        &mut self,
        indx: GLuint,
        x: GLfloat,
        y: GLfloat,
        z: GLfloat,
    ) -> error::Error;

    /// `DoVertexAttrib3fv`.
    fn do_vertex_attrib3fv(&mut self, indx: GLuint, values: &[GLfloat]) -> error::Error;

    /// `DoVertexAttrib4f`.
    fn do_vertex_attrib4f(
        &mut self,
        indx: GLuint,
        x: GLfloat,
        y: GLfloat,
        z: GLfloat,
        w: GLfloat,
    ) -> error::Error;

    /// `DoVertexAttrib4fv`.
    fn do_vertex_attrib4fv(&mut self, indx: GLuint, values: &[GLfloat]) -> error::Error;

    /// `DoVertexAttribI4i`.
    fn do_vertex_attrib_i4i(
        &mut self,
        indx: GLuint,
        x: GLint,
        y: GLint,
        z: GLint,
        w: GLint,
    ) -> error::Error;

    /// `DoVertexAttribI4iv`.
    fn do_vertex_attrib_i4iv(&mut self, indx: GLuint, values: &[GLint]) -> error::Error;

    /// `DoVertexAttribI4ui`.
    fn do_vertex_attrib_i4ui(
        &mut self,
        indx: GLuint,
        x: GLuint,
        y: GLuint,
        z: GLuint,
        w: GLuint,
    ) -> error::Error;

    /// `DoVertexAttribI4uiv`.
    fn do_vertex_attrib_i4uiv(&mut self, indx: GLuint, values: &[GLuint]) -> error::Error;

    /// `DoVertexAttribIPointer`.
    fn do_vertex_attrib_i_pointer(
        &mut self,
        indx: GLuint,
        size: GLint,
        r#type: GLenum,
        stride: GLsizei,
        ptr: &[u8],
    ) -> error::Error;

    /// `DoVertexAttribPointer`.
    fn do_vertex_attrib_pointer(
        &mut self,
        indx: GLuint,
        size: GLint,
        r#type: GLenum,
        normalized: GLboolean,
        stride: GLsizei,
        ptr: &[u8],
    ) -> error::Error;

    /// `DoViewport`.
    fn do_viewport(&mut self, x: GLint, y: GLint, width: GLsizei, height: GLsizei) -> error::Error;

    /// `DoWaitSync`.
    fn do_wait_sync(&mut self, sync: GLuint, flags: GLbitfield, timeout: GLuint64) -> error::Error;

    /// `DoBlitFramebufferCHROMIUM`.
    fn do_blit_framebuffer_chromium(
        &mut self,
        src_x0: GLint,
        src_y0: GLint,
        src_x1: GLint,
        src_y1: GLint,
        dst_x0: GLint,
        dst_y0: GLint,
        dst_x1: GLint,
        dst_y1: GLint,
        mask: GLbitfield,
        filter: GLenum,
    ) -> error::Error;

    /// `DoRenderbufferStorageMultisampleCHROMIUM`.
    fn do_renderbuffer_storage_multisample_chromium(
        &mut self,
        target: GLenum,
        samples: GLsizei,
        internalformat: GLenum,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoRenderbufferStorageMultisampleAdvancedAMD`.
    fn do_renderbuffer_storage_multisample_advanced_amd(
        &mut self,
        target: GLenum,
        samples: GLsizei,
        storage_samples: GLsizei,
        internalformat: GLenum,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoRenderbufferStorageMultisampleEXT`.
    fn do_renderbuffer_storage_multisample_ext(
        &mut self,
        target: GLenum,
        samples: GLsizei,
        internalformat: GLenum,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoFramebufferTexture2DMultisampleEXT`.
    fn do_framebuffer_texture2d_multisample_ext(
        &mut self,
        target: GLenum,
        attachment: GLenum,
        textarget: GLenum,
        texture: GLuint,
        level: GLint,
        samples: GLsizei,
    ) -> error::Error;

    /// `DoTexStorage2DEXT`.
    fn do_tex_storage2dext(
        &mut self,
        target: GLenum,
        levels: GLsizei,
        internal_format: GLenum,
        width: GLsizei,
        height: GLsizei,
    ) -> error::Error;

    /// `DoGenQueriesEXT`.
    fn do_gen_queries_ext(&mut self, n: GLsizei, queries: &mut [GLuint]) -> error::Error;

    /// `DoDeleteQueriesEXT`.
    fn do_delete_queries_ext(&mut self, n: GLsizei, queries: &[GLuint]) -> error::Error;

    /// `DoQueryCounterEXT`.
    fn do_query_counter_ext(
        &mut self,
        id: GLuint,
        target: GLenum,
        sync_shm_id: i32,
        sync_shm_offset: u32,
        submit_count: u32,
    ) -> error::Error;

    /// `DoBeginQueryEXT`.
    fn do_begin_query_ext(
        &mut self,
        target: GLenum,
        id: GLuint,
        sync_shm_id: i32,
        sync_shm_offset: u32,
    ) -> error::Error;

    /// `DoBeginTransformFeedback`.
    fn do_begin_transform_feedback(&mut self, primitivemode: GLenum) -> error::Error;

    /// `DoEndQueryEXT`.
    fn do_end_query_ext(&mut self, target: GLenum, submit_count: u32) -> error::Error;

    /// `DoEndTransformFeedback`.
    fn do_end_transform_feedback(&mut self) -> error::Error;

    /// `DoSetDisjointValueSyncCHROMIUM`.
    fn do_set_disjoint_value_sync_chromium(
        &mut self,
        sync: &mut Self::DisjointValueSync,
    ) -> error::Error;

    /// `DoInsertEventMarkerEXT`.
    fn do_insert_event_marker_ext(
        &mut self,
        length: Option<&mut GLsizei>,
        marker: &[u8],
    ) -> error::Error;

    /// `DoPushGroupMarkerEXT`.
    fn do_push_group_marker_ext(
        &mut self,
        length: Option<&mut GLsizei>,
        marker: &[u8],
    ) -> error::Error;

    /// `DoPopGroupMarkerEXT`.
    fn do_pop_group_marker_ext(&mut self) -> error::Error;

    /// `DoGenVertexArraysOES`.
    fn do_gen_vertex_arrays_oes(&mut self, n: GLsizei, arrays: &mut [GLuint]) -> error::Error;

    /// `DoDeleteVertexArraysOES`.
    fn do_delete_vertex_arrays_oes(&mut self, n: GLsizei, arrays: &[GLuint]) -> error::Error;

    /// `DoIsVertexArrayOES`.
    fn do_is_vertex_array_oes(&mut self, array: GLuint, result: &mut u32) -> error::Error;

    /// `DoBindVertexArrayOES`.
    fn do_bind_vertex_array_oes(&mut self, array: GLuint) -> error::Error;

    /// `DoSwapBuffers`.
    fn do_swap_buffers(&mut self, swap_id: u64, flags: GLbitfield) -> error::Error;

    /// `DoGetMaxValueInBufferCHROMIUM`.
    fn do_get_max_value_in_buffer_chromium(
        &mut self,
        buffer_id: GLuint,
        count: GLsizei,
        r#type: GLenum,
        offset: GLuint,
        result: &mut u32,
    ) -> error::Error;

    /// `DoResizeCHROMIUM`.
    fn do_resize_chromium(
        &mut self,
        width: GLuint,
        height: GLuint,
        scale_factor: GLfloat,
        color_space: ColorSpace,
        alpha: GLboolean,
    ) -> error::Error;

    /// `DoGetRequestableExtensionsCHROMIUM`.
    fn do_get_requestable_extensions_chromium(&mut self, extensions: &[&[u8]]) -> error::Error;

    /// `DoRequestExtensionCHROMIUM`.
    fn do_request_extension_chromium(&mut self, extension: &[u8]) -> error::Error;

    /// `DoGetProgramInfoCHROMIUM`.
    fn do_get_program_info_chromium(&mut self, program: GLuint, data: &mut Vec<u8>)
        -> error::Error;

    /// `DoGetUniformBlocksCHROMIUM`.
    fn do_get_uniform_blocks_chromium(
        &mut self,
        program: GLuint,
        data: &mut Vec<u8>,
    ) -> error::Error;

    /// `DoGetTransformFeedbackVaryingsCHROMIUM`.
    fn do_get_transform_feedback_varyings_chromium(
        &mut self,
        program: GLuint,
        data: &mut Vec<u8>,
    ) -> error::Error;

    /// `DoGetUniformsES3CHROMIUM`.
    fn do_get_uniforms_es3chromium(&mut self, program: GLuint, data: &mut Vec<u8>) -> error::Error;

    /// `DoGetTranslatedShaderSourceANGLE`.
    fn do_get_translated_shader_source_angle(
        &mut self,
        shader: GLuint,
        source: &mut Vec<u8>,
    ) -> error::Error;

    /// `DoCopyTextureCHROMIUM`.
    fn do_copy_texture_chromium(
        &mut self,
        source_id: GLuint,
        source_level: GLint,
        dest_target: GLenum,
        dest_id: GLuint,
        dest_level: GLint,
        internalformat: GLint,
        dest_type: GLenum,
        unpack_flip_y: GLboolean,
        unpack_premultiply_alpha: GLboolean,
        unpack_unmultiply_alpha: GLboolean,
    ) -> error::Error;

    /// `DoCopySubTextureCHROMIUM`.
    fn do_copy_sub_texture_chromium(
        &mut self,
        source_id: GLuint,
        source_level: GLint,
        dest_target: GLenum,
        dest_id: GLuint,
        dest_level: GLint,
        xoffset: GLint,
        yoffset: GLint,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        unpack_flip_y: GLboolean,
        unpack_premultiply_alpha: GLboolean,
        unpack_unmultiply_alpha: GLboolean,
    ) -> error::Error;

    /// `DoDrawArraysInstancedANGLE`.
    fn do_draw_arrays_instanced_angle(
        &mut self,
        mode: GLenum,
        first: GLint,
        count: GLsizei,
        primcount: GLsizei,
    ) -> error::Error;

    /// `DoDrawArraysInstancedBaseInstanceANGLE`.
    fn do_draw_arrays_instanced_base_instance_angle(
        &mut self,
        mode: GLenum,
        first: GLint,
        count: GLsizei,
        primcount: GLsizei,
        baseinstance: GLuint,
    ) -> error::Error;

    /// `DoDrawElementsInstancedANGLE`.
    fn do_draw_elements_instanced_angle(
        &mut self,
        mode: GLenum,
        count: GLsizei,
        r#type: GLenum,
        indices: &[u8],
        primcount: GLsizei,
    ) -> error::Error;

    /// `DoDrawElementsInstancedBaseVertexBaseInstanceANGLE`.
    fn do_draw_elements_instanced_base_vertex_base_instance_angle(
        &mut self,
        mode: GLenum,
        count: GLsizei,
        r#type: GLenum,
        indices: &[u8],
        primcount: GLsizei,
        basevertices: GLint,
        baseinstances: GLuint,
    ) -> error::Error;

    /// `DoVertexAttribDivisorANGLE`.
    fn do_vertex_attrib_divisor_angle(&mut self, index: GLuint, divisor: GLuint) -> error::Error;

    /// `DoBindUniformLocationCHROMIUM`.
    fn do_bind_uniform_location_chromium(
        &mut self,
        program: GLuint,
        location: GLint,
        name: &[u8],
    ) -> error::Error;

    /// `DoTraceBeginCHROMIUM`.
    fn do_trace_begin_chromium(&mut self, category_name: &[u8], trace_name: &[u8]) -> error::Error;

    /// `DoTraceEndCHROMIUM`.
    fn do_trace_end_chromium(&mut self) -> error::Error;

    /// `DoDiscardFramebufferEXT`.
    fn do_discard_framebuffer_ext(
        &mut self,
        target: GLenum,
        count: GLsizei,
        attachments: &[GLenum],
    ) -> error::Error;

    /// `DoLoseContextCHROMIUM`.
    fn do_lose_context_chromium(&mut self, current: GLenum, other: GLenum) -> error::Error;

    /// `DoDescheduleUntilFinishedCHROMIUM`.
    fn do_deschedule_until_finished_chromium(&mut self) -> error::Error;

    /// `DoWaitSyncTokenCHROMIUM`.
    fn do_wait_sync_token_chromium(
        &mut self,
        namespace_id: CommandBufferNamespace,
        command_buffer_id: CommandBufferId,
        release_count: GLuint64,
    ) -> error::Error;

    /// `DoDrawBuffersEXT`.
    fn do_draw_buffers_ext(&mut self, count: GLsizei, bufs: &[GLenum]) -> error::Error;

    /// `DoFlushDriverCachesCHROMIUM`.
    fn do_flush_driver_caches_chromium(&mut self) -> error::Error;

    /// `DoMatrixLoadfCHROMIUM`.
    fn do_matrix_loadf_chromium(&mut self, matrix_mode: GLenum, m: &[GLfloat]) -> error::Error;

    /// `DoMatrixLoadIdentityCHROMIUM`.
    fn do_matrix_load_identity_chromium(&mut self, matrix_mode: GLenum) -> error::Error;

    /// `DoGenPathsCHROMIUM`.
    fn do_gen_paths_chromium(&mut self, path: GLuint, range: GLsizei) -> error::Error;

    /// `DoDeletePathsCHROMIUM`.
    fn do_delete_paths_chromium(&mut self, path: GLuint, range: GLsizei) -> error::Error;

    /// `DoIsPathCHROMIUM`.
    fn do_is_path_chromium(&mut self, path: GLuint, result: &mut u32) -> error::Error;

    /// `DoPathCommandsCHROMIUM`.
    fn do_path_commands_chromium(
        &mut self,
        path: GLuint,
        num_commands: GLsizei,
        commands: &[GLubyte],
        num_coords: GLsizei,
        coord_type: GLenum,
        coords: &[u8],
        coords_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoPathParameterfCHROMIUM`.
    fn do_path_parameterf_chromium(
        &mut self,
        path: GLuint,
        pname: GLenum,
        value: GLfloat,
    ) -> error::Error;

    /// `DoPathParameteriCHROMIUM`.
    fn do_path_parameteri_chromium(
        &mut self,
        path: GLuint,
        pname: GLenum,
        value: GLint,
    ) -> error::Error;

    /// `DoPathStencilFuncCHROMIUM`.
    fn do_path_stencil_func_chromium(
        &mut self,
        func: GLenum,
        r#ref: GLint,
        mask: GLuint,
    ) -> error::Error;

    /// `DoStencilFillPathCHROMIUM`.
    fn do_stencil_fill_path_chromium(
        &mut self,
        path: GLuint,
        fill_mode: GLenum,
        mask: GLuint,
    ) -> error::Error;

    /// `DoStencilStrokePathCHROMIUM`.
    fn do_stencil_stroke_path_chromium(
        &mut self,
        path: GLuint,
        reference: GLint,
        mask: GLuint,
    ) -> error::Error;

    /// `DoCoverFillPathCHROMIUM`.
    fn do_cover_fill_path_chromium(&mut self, path: GLuint, cover_mode: GLenum) -> error::Error;

    /// `DoCoverStrokePathCHROMIUM`.
    fn do_cover_stroke_path_chromium(&mut self, path: GLuint, cover_mode: GLenum) -> error::Error;

    /// `DoStencilThenCoverFillPathCHROMIUM`.
    fn do_stencil_then_cover_fill_path_chromium(
        &mut self,
        path: GLuint,
        fill_mode: GLenum,
        mask: GLuint,
        cover_mode: GLenum,
    ) -> error::Error;

    /// `DoStencilThenCoverStrokePathCHROMIUM`.
    fn do_stencil_then_cover_stroke_path_chromium(
        &mut self,
        path: GLuint,
        reference: GLint,
        mask: GLuint,
        cover_mode: GLenum,
    ) -> error::Error;

    /// `DoStencilFillPathInstancedCHROMIUM`.
    fn do_stencil_fill_path_instanced_chromium(
        &mut self,
        num_paths: GLsizei,
        path_name_type: GLenum,
        paths: &[u8],
        paths_bufsize: GLsizei,
        path_base: GLuint,
        fill_mode: GLenum,
        mask: GLuint,
        transform_type: GLenum,
        transform_values: &[GLfloat],
        transform_values_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoStencilStrokePathInstancedCHROMIUM`.
    fn do_stencil_stroke_path_instanced_chromium(
        &mut self,
        num_paths: GLsizei,
        path_name_type: GLenum,
        paths: &[u8],
        paths_bufsize: GLsizei,
        path_base: GLuint,
        reference: GLint,
        mask: GLuint,
        transform_type: GLenum,
        transform_values: &[GLfloat],
        transform_values_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoCoverFillPathInstancedCHROMIUM`.
    fn do_cover_fill_path_instanced_chromium(
        &mut self,
        num_paths: GLsizei,
        path_name_type: GLenum,
        paths: &[u8],
        paths_bufsize: GLsizei,
        path_base: GLuint,
        cover_mode: GLenum,
        transform_type: GLenum,
        transform_values: &[GLfloat],
        transform_values_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoCoverStrokePathInstancedCHROMIUM`.
    fn do_cover_stroke_path_instanced_chromium(
        &mut self,
        num_paths: GLsizei,
        path_name_type: GLenum,
        paths: &[u8],
        paths_bufsize: GLsizei,
        path_base: GLuint,
        cover_mode: GLenum,
        transform_type: GLenum,
        transform_values: &[GLfloat],
        transform_values_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoStencilThenCoverFillPathInstancedCHROMIUM`.
    fn do_stencil_then_cover_fill_path_instanced_chromium(
        &mut self,
        num_paths: GLsizei,
        path_name_type: GLenum,
        paths: &[u8],
        paths_bufsize: GLsizei,
        path_base: GLuint,
        fill_mode: GLenum,
        mask: GLuint,
        cover_mode: GLenum,
        transform_type: GLenum,
        transform_values: &[GLfloat],
        transform_values_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoStencilThenCoverStrokePathInstancedCHROMIUM`.
    fn do_stencil_then_cover_stroke_path_instanced_chromium(
        &mut self,
        num_paths: GLsizei,
        path_name_type: GLenum,
        paths: &[u8],
        paths_bufsize: GLsizei,
        path_base: GLuint,
        reference: GLint,
        mask: GLuint,
        cover_mode: GLenum,
        transform_type: GLenum,
        transform_values: &[GLfloat],
        transform_values_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoBindFragmentInputLocationCHROMIUM`.
    fn do_bind_fragment_input_location_chromium(
        &mut self,
        program: GLuint,
        location: GLint,
        name: &[u8],
    ) -> error::Error;

    /// `DoProgramPathFragmentInputGenCHROMIUM`.
    fn do_program_path_fragment_input_gen_chromium(
        &mut self,
        program: GLuint,
        location: GLint,
        gen_mode: GLenum,
        components: GLint,
        coeffs: &[GLfloat],
        coeffs_bufsize: GLsizei,
    ) -> error::Error;

    /// `DoCoverageModulationCHROMIUM`.
    fn do_coverage_modulation_chromium(&mut self, components: GLenum) -> error::Error;

    /// `DoBlendBarrierKHR`.
    fn do_blend_barrier_khr(&mut self) -> error::Error;

    /// `DoBindFragDataLocationIndexedEXT`.
    fn do_bind_frag_data_location_indexed_ext(
        &mut self,
        program: GLuint,
        color_number: GLuint,
        index: GLuint,
        name: &[u8],
    ) -> error::Error;

    /// `DoBindFragDataLocationEXT`.
    fn do_bind_frag_data_location_ext(
        &mut self,
        program: GLuint,
        color_number: GLuint,
        name: &[u8],
    ) -> error::Error;

    /// `DoGetFragDataIndexEXT`.
    fn do_get_frag_data_index_ext(
        &mut self,
        program: GLuint,
        name: &[u8],
        index: &mut [GLint],
    ) -> error::Error;

    /// `DoWindowRectanglesEXT`.
    fn do_window_rectangles_ext(
        &mut self,
        mode: GLenum,
        n: GLsizei,
        r#box: &[GLint],
    ) -> error::Error;

    /// `DoCreateGpuFenceINTERNAL`.
    fn do_create_gpu_fence_internal(&mut self, gpu_fence_id: GLuint) -> error::Error;

    /// `DoWaitGpuFenceCHROMIUM`.
    fn do_wait_gpu_fence_chromium(&mut self, gpu_fence_id: GLuint) -> error::Error;

    /// `DoDestroyGpuFenceCHROMIUM`.
    fn do_destroy_gpu_fence_chromium(&mut self, gpu_fence_id: GLuint) -> error::Error;

    /// `DoSetReadbackBufferShadowAllocationINTERNAL`.
    fn do_set_readback_buffer_shadow_allocation_internal(
        &mut self,
        buffer_id: GLuint,
        shm_id: GLuint,
        shm_offset: GLuint,
        size: GLuint,
    ) -> error::Error;

    /// `DoMaxShaderCompilerThreadsKHR`.
    fn do_max_shader_compiler_threads_khr(&mut self, count: GLuint) -> error::Error;

    /// `DoCreateAndTexStorage2DSharedImageINTERNAL`.
    fn do_create_and_tex_storage2d_shared_image_internal(
        &mut self,
        client_id: GLuint,
        mailbox: &[GLbyte],
    ) -> error::Error;

    /// `DoBeginSharedImageAccessDirectCHROMIUM`.
    fn do_begin_shared_image_access_direct_chromium(
        &mut self,
        client_id: GLuint,
        mode: GLenum,
    ) -> error::Error;

    /// `DoEndSharedImageAccessDirectCHROMIUM`.
    fn do_end_shared_image_access_direct_chromium(&mut self, client_id: GLuint) -> error::Error;

    /// `DoConvertYUVAMailboxesToTextureINTERNAL`.
    fn do_convert_yuva_mailboxes_to_texture_internal(
        &mut self,
        texture: GLuint,
        target: GLenum,
        internal_format: GLuint,
        r#type: GLenum,
        src_x: GLint,
        src_y: GLint,
        width: GLsizei,
        height: GLsizei,
        flip_y: GLboolean,
        yuv_color_space: GLenum,
        plane_config: GLenum,
        subsampling: GLenum,
        mailboxes_in: &[GLbyte],
    ) -> error::Error;

    /// `DoCopySharedImageINTERNAL`.
    fn do_copy_shared_image_internal(
        &mut self,
        xoffset: GLint,
        yoffset: GLint,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        mailboxes: &[GLbyte],
    ) -> error::Error;

    /// `DoCopySharedImageToTextureINTERNAL`.
    fn do_copy_shared_image_to_texture_internal(
        &mut self,
        texture: GLuint,
        target: GLenum,
        internal_format: GLuint,
        r#type: GLenum,
        src_x: GLint,
        src_y: GLint,
        width: GLsizei,
        height: GLsizei,
        is_dst_origin_top_left: GLboolean,
        src_mailbox: &[GLbyte],
    ) -> error::Error;

    /// `DoEnableiOES`.
    fn do_enablei_oes(&mut self, target: GLenum, index: GLuint) -> error::Error;

    /// `DoDisableiOES`.
    fn do_disablei_oes(&mut self, target: GLenum, index: GLuint) -> error::Error;

    /// `DoBlendEquationiOES`.
    fn do_blend_equationi_oes(&mut self, buf: GLuint, mode: GLenum) -> error::Error;

    /// `DoBlendEquationSeparateiOES`.
    fn do_blend_equation_separatei_oes(
        &mut self,
        buf: GLuint,
        mode_rgb: GLenum,
        mode_alpha: GLenum,
    ) -> error::Error;

    /// `DoBlendFunciOES`.
    fn do_blend_funci_oes(&mut self, buf: GLuint, sfactor: GLenum, dfactor: GLenum)
        -> error::Error;

    /// `DoBlendFuncSeparateiOES`.
    fn do_blend_func_separatei_oes(
        &mut self,
        buf: GLuint,
        src_rgb: GLenum,
        dst_rgb: GLenum,
        src_alpha: GLenum,
        dst_alpha: GLenum,
    ) -> error::Error;

    /// `DoColorMaskiOES`.
    fn do_color_maski_oes(
        &mut self,
        buf: GLuint,
        red: GLboolean,
        green: GLboolean,
        blue: GLboolean,
        alpha: GLboolean,
    ) -> error::Error;

    /// `DoIsEnablediOES`.
    fn do_is_enabledi_oes(
        &mut self,
        target: GLenum,
        index: GLuint,
        result: &mut u32,
    ) -> error::Error;

    /// `DoFramebufferMemorylessPixelLocalStorageANGLE`.
    fn do_framebuffer_memoryless_pixel_local_storage_angle(
        &mut self,
        plane: GLint,
        internalformat: GLenum,
        usage: GLbitfield,
    ) -> error::Error;

    /// `DoFramebufferTexturePixelLocalStorageANGLE`.
    fn do_framebuffer_texture_pixel_local_storage_angle(
        &mut self,
        plane: GLint,
        backingtexture: GLuint,
        level: GLint,
        layer: GLint,
        usage: GLbitfield,
    ) -> error::Error;

    /// `DoFramebufferPixelLocalClearValuefvANGLE`.
    fn do_framebuffer_pixel_local_clear_valuefv_angle(
        &mut self,
        plane: GLint,
        value: &[GLfloat],
    ) -> error::Error;

    /// `DoFramebufferPixelLocalClearValueivANGLE`.
    fn do_framebuffer_pixel_local_clear_valueiv_angle(
        &mut self,
        plane: GLint,
        value: &[GLint],
    ) -> error::Error;

    /// `DoFramebufferPixelLocalClearValueuivANGLE`.
    fn do_framebuffer_pixel_local_clear_valueuiv_angle(
        &mut self,
        plane: GLint,
        value: &[GLuint],
    ) -> error::Error;

    /// `DoBeginPixelLocalStorageANGLE`.
    fn do_begin_pixel_local_storage_angle(
        &mut self,
        n: GLsizei,
        loadops: &[GLenum],
    ) -> error::Error;

    /// `DoEndPixelLocalStorageANGLE`.
    fn do_end_pixel_local_storage_angle(&mut self, n: GLsizei, storeops: &[GLenum])
        -> error::Error;

    /// `DoEndPixelLocalStorageImplicitANGLE`.
    fn do_end_pixel_local_storage_implicit_angle(&mut self) -> error::Error;

    /// `DoPixelLocalStorageBarrierANGLE`.
    fn do_pixel_local_storage_barrier_angle(&mut self) -> error::Error;

    /// `DoFramebufferPixelLocalStorageInterruptANGLE`.
    fn do_framebuffer_pixel_local_storage_interrupt_angle(&mut self) -> error::Error;

    /// `DoFramebufferPixelLocalStorageRestoreANGLE`.
    fn do_framebuffer_pixel_local_storage_restore_angle(&mut self) -> error::Error;

    /// `DoGetFramebufferPixelLocalStorageParameterfvANGLE`.
    fn do_get_framebuffer_pixel_local_storage_parameterfv_angle(
        &mut self,
        plane: GLint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLfloat],
    ) -> error::Error;

    /// `DoGetFramebufferPixelLocalStorageParameterivANGLE`.
    fn do_get_framebuffer_pixel_local_storage_parameteriv_angle(
        &mut self,
        plane: GLint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLint],
    ) -> error::Error;

    /// `DoGetFramebufferPixelLocalStorageParameteruivANGLE`.
    fn do_get_framebuffer_pixel_local_storage_parameteruiv_angle(
        &mut self,
        plane: GLint,
        pname: GLenum,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        params: &mut [GLuint],
    ) -> error::Error;

    /// `DoProvokingVertexANGLE`.
    fn do_provoking_vertex_angle(&mut self, provoke_mode: GLenum) -> error::Error;

    /// `DoClipControlEXT`.
    fn do_clip_control_ext(&mut self, origin: GLenum, depth: GLenum) -> error::Error;

    /// `DoPolygonModeANGLE`.
    fn do_polygon_mode_angle(&mut self, face: GLenum, mode: GLenum) -> error::Error;

    /// `DoPolygonOffsetClampEXT`.
    fn do_polygon_offset_clamp_ext(
        &mut self,
        factor: GLfloat,
        units: GLfloat,
        clamp: GLfloat,
    ) -> error::Error;
}

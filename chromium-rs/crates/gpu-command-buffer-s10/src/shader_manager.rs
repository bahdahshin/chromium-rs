// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/shader_manager.h` and `.cc`.
//!
//! The GL calls of the C++ go through [`GlShaderApi`]. The ANGLE translator
//! goes through [`ShaderTranslatorFor`], whose `translate` returns the results
//! that `ShaderTranslatorInterface::Translate` writes through pointers. The
//! ANGLE variable types are the associated types of [`ShaderVariableTypes`].
//! Shader sources and logs are bytes, as the C++ strings may hold any bytes.
//!
//! The `DLOG` and `LOG` messages of the C++ are not written.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpu_command_buffer_s3::gl2_types::{GLenum, GLint, GLsizei, GLuint};
use gpu_command_buffer_s4::shader_translator::{
    AttributeMap, InterfaceBlockMap, MappedVariable, OptionsAffectingCompilationString,
    OutputVariableList, UniformMap, VaryingMap,
};
use ui_gl_s1::progress_reporter::ProgressReporter;

/// `GL_FALSE`.
pub const GL_FALSE: GLint = 0;
/// `GL_TRUE`.
pub const GL_TRUE: GLint = 1;
/// `GL_COMPILE_STATUS`.
pub const GL_COMPILE_STATUS: GLenum = 0x8B81;
/// `GL_INFO_LOG_LENGTH`.
pub const GL_INFO_LOG_LENGTH: GLenum = 0x8B84;
/// `GL_TRANSLATED_SHADER_SOURCE_LENGTH_ANGLE`.
pub const GL_TRANSLATED_SHADER_SOURCE_LENGTH_ANGLE: GLenum = 0x93A0;

/// `ShaderVariableBaseType`, the base type of a shader variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ShaderVariableBaseType {
    /// `SHADER_VARIABLE_UNDEFINED_TYPE`.
    Undefined = 0x00,
    /// `SHADER_VARIABLE_INT`.
    Int = 0x01,
    /// `SHADER_VARIABLE_UINT`.
    Uint = 0x02,
    /// `SHADER_VARIABLE_FLOAT`.
    Float = 0x03,
}

/// A variable of a shader, as the C++ `sh::Attribute`, `sh::Uniform` and the
/// other `sh::` types have a `name` and a `mappedName`.
pub trait ShaderVariable: MappedVariable {
    /// The name in the shader source, `name`.
    fn original_name(&self) -> &str;
}

/// The ANGLE variable types of a shader.
pub trait ShaderVariableTypes: 'static {
    /// `sh::Attribute`.
    type Attribute: ShaderVariable;
    /// `sh::Uniform`.
    type Uniform: ShaderVariable;
    /// `sh::Varying`.
    type Varying: ShaderVariable;
    /// `sh::InterfaceBlock`.
    type InterfaceBlock: ShaderVariable;
    /// `sh::OutputVariable`.
    type OutputVariable: ShaderVariable;
}

/// The results of a successful translation: what `Translate` writes through
/// its pointers.
pub struct Translation<T: ShaderVariableTypes> {
    /// `translated_source`.
    pub translated_source: Vec<u8>,
    /// `shader_version`.
    pub shader_version: i32,
    /// `attrib_map`.
    pub attrib_map: AttributeMap<T::Attribute>,
    /// `uniform_map`.
    pub uniform_map: UniformMap<T::Uniform>,
    /// `varying_map`.
    pub varying_map: VaryingMap<T::Varying>,
    /// `interface_block_map`.
    pub interface_block_map: InterfaceBlockMap<T::InterfaceBlock>,
    /// `output_variable_list`.
    pub output_variable_list: OutputVariableList<T::OutputVariable>,
}

/// The result of `Translate`: the info log is filled whether or not the shader
/// translated, and `translation` only on success.
pub struct TranslateOutcome<T: ShaderVariableTypes> {
    /// `log_info`.
    pub log_info: Vec<u8>,
    /// The results, which are `None` when the translation failed.
    pub translation: Option<Translation<T>>,
}

/// `gpu::gles2::ShaderTranslatorInterface`, with the `Translate` method that the
/// ANGLE translator class implements.
pub trait ShaderTranslatorFor<T: ShaderVariableTypes> {
    /// `GetStringForOptionsThatWouldAffectCompilation()`.
    fn get_string_for_options_that_would_affect_compilation(
        &self,
    ) -> Option<Rc<OptionsAffectingCompilationString>>;

    /// `Translate(source, ...)`.
    fn translate(&self, source: &[u8]) -> TranslateOutcome<T>;
}

/// The GL functions that the shaders use: `glShaderSource`, `glCompileShader`,
/// `glGetShaderiv`, `glGetShaderInfoLog`, `glGetTranslatedShaderSourceANGLE`
/// and `glDeleteShader`.
pub trait GlShaderApi {
    /// `glShaderSource(shader, 1, &source, nullptr)`. The driver reads the
    /// source up to its first NUL byte.
    fn shader_source(&self, shader: GLuint, source: &[u8]);

    /// `glCompileShader(shader)`.
    fn compile_shader(&self, shader: GLuint);

    /// `glGetShaderiv(shader, pname, &value)`.
    fn get_shader_iv(&self, shader: GLuint, pname: GLenum) -> GLint;

    /// `glGetShaderInfoLog(shader, buf_size, &length, log)`: the bytes that the
    /// driver writes, without the NUL byte.
    fn get_shader_info_log(&self, shader: GLuint, buf_size: GLsizei) -> Vec<u8>;

    /// `glGetTranslatedShaderSourceANGLE(shader, buf_size, &length, source)`:
    /// the bytes that the driver writes, without the NUL byte.
    fn get_translated_shader_source(&self, shader: GLuint, buf_size: GLsizei) -> Vec<u8>;

    /// `glDeleteShader(shader)`.
    fn delete_shader(&self, shader: GLuint);
}

/// The part of a shader source that the driver reads: up to the first NUL
/// byte, as the C string of `source.c_str()`.
fn c_string_bytes(source: &[u8]) -> &[u8] {
    let len = source
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(source.len());
    source.get(..len).unwrap_or_default()
}

/// `CompileShaderWithLog(shader, shader_source)`. The `DLOG` of the C++ is not
/// written.
pub fn compile_shader_with_log(gl: &dyn GlShaderApi, shader: GLuint, shader_source: &[u8]) {
    gl.shader_source(shader, c_string_bytes(shader_source));
    gl.compile_shader(shader);
}

/// The part of a name before the first `[` or `.`: `GetTopVariableName`.
fn top_variable_name(fullname: &str) -> &str {
    match fullname.find(['[', '.']) {
        Some(pos) => fullname.get(..pos).unwrap_or(fullname),
        None => fullname,
    }
}

/// `Shader::TranslatedShaderSourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslatedShaderSourceType {
    /// `kANGLE`.
    Angle,
    /// `kGL`: GL or GLES.
    Gl,
}

/// `Shader::ShaderState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderState {
    /// `kShaderStateWaiting`.
    Waiting,
    /// `kShaderStateCompileRequested`.
    CompileRequested,
    /// `kShaderStateCompiled`: the compile happened, not that it is valid.
    Compiled,
}

/// `gpu::gles2::Shader`: a shader object, with its source, its translation and
/// its compile state.
pub struct Shader<T: ShaderVariableTypes> {
    use_count: i32,
    shader_state: ShaderState,
    marked_for_deletion: bool,
    service_id: GLuint,
    shader_type: GLenum,
    shader_version: i32,
    source_type: TranslatedShaderSourceType,
    translator: Option<Rc<dyn ShaderTranslatorFor<T>>>,
    options_affecting_compilation: Option<Rc<OptionsAffectingCompilationString>>,
    valid: bool,
    source: Vec<u8>,
    last_compiled_source: Vec<u8>,
    translated_source: Vec<u8>,
    log_info: Vec<u8>,
    attrib_map: AttributeMap<T::Attribute>,
    uniform_map: UniformMap<T::Uniform>,
    varying_map: VaryingMap<T::Varying>,
    interface_block_map: InterfaceBlockMap<T::InterfaceBlock>,
    output_variable_list: OutputVariableList<T::OutputVariable>,
    gl: Rc<dyn GlShaderApi>,
}

impl<T: ShaderVariableTypes> Shader<T> {
    /// `kUndefinedShaderVersion`.
    pub const UNDEFINED_SHADER_VERSION: i32 = -1;

    /// `Shader(service_id, shader_type)`.
    fn new(service_id: GLuint, shader_type: GLenum, gl: Rc<dyn GlShaderApi>) -> Self {
        Self {
            use_count: 0,
            shader_state: ShaderState::Waiting,
            marked_for_deletion: false,
            service_id,
            shader_type,
            shader_version: Self::UNDEFINED_SHADER_VERSION,
            source_type: TranslatedShaderSourceType::Angle,
            translator: None,
            options_affecting_compilation: None,
            valid: false,
            source: Vec::new(),
            last_compiled_source: Vec::new(),
            translated_source: Vec::new(),
            log_info: Vec::new(),
            attrib_map: AttributeMap::new(),
            uniform_map: UniformMap::new(),
            varying_map: VaryingMap::new(),
            interface_block_map: InterfaceBlockMap::new(),
            output_variable_list: Vec::new(),
            gl,
        }
    }

    /// `RequestCompile(translator, type)`.
    pub fn request_compile(
        &mut self,
        translator: Option<Rc<dyn ShaderTranslatorFor<T>>>,
        source_type: TranslatedShaderSourceType,
    ) {
        self.shader_state = ShaderState::CompileRequested;
        self.translator = translator;
        if let Some(translator) = &self.translator {
            self.options_affecting_compilation =
                translator.get_string_for_options_that_would_affect_compilation();
        }
        self.source_type = source_type;
        self.last_compiled_source = self.source.clone();
    }

    /// `CanCompile()`.
    pub fn can_compile(&self) -> bool {
        self.shader_state == ShaderState::CompileRequested
    }

    /// `HasCompiled()`.
    pub fn has_compiled(&self) -> bool {
        self.shader_state == ShaderState::Compiled
    }

    /// `DoCompile()`: translates the last compiled source, and compiles the
    /// result. Does nothing unless a compile was requested.
    pub fn do_compile(&mut self) {
        if !self.can_compile() {
            return;
        }
        self.shader_state = ShaderState::Compiled;
        self.valid = false;

        if let Some(translator) = self.translator.clone() {
            let outcome = translator.translate(&self.last_compiled_source);
            self.log_info = outcome.log_info;
            let Some(translation) = outcome.translation else {
                // The translation failed: the driver does not see the shader,
                // and the translator is kept, as in the C++.
                return;
            };
            self.translated_source = translation.translated_source;
            self.shader_version = translation.shader_version;
            self.attrib_map = translation.attrib_map;
            self.uniform_map = translation.uniform_map;
            self.varying_map = translation.varying_map;
            self.interface_block_map = translation.interface_block_map;
            self.output_variable_list = translation.output_variable_list;
        }

        let source_for_driver = if self.translator.is_some() {
            self.translated_source.clone()
        } else {
            self.last_compiled_source.clone()
        };
        self.gl
            .shader_source(self.service_id, c_string_bytes(&source_for_driver));
        self.gl.compile_shader(self.service_id);

        if self.source_type == TranslatedShaderSourceType::Angle {
            self.refresh_translated_shader_source();
        }

        let status = self.gl.get_shader_iv(self.service_id, GL_COMPILE_STATUS);
        if status == GL_TRUE {
            self.valid = true;
        } else {
            self.valid = false;
            let max_len = self.gl.get_shader_iv(self.service_id, GL_INFO_LOG_LENGTH);
            self.log_info = if max_len > 0 {
                self.gl.get_shader_info_log(self.service_id, max_len)
            } else {
                Vec::new()
            };
        }
        self.translator = None;
    }

    /// `RefreshTranslatedShaderSource()`: reads the translated source of an
    /// ANGLE shader.
    pub fn refresh_translated_shader_source(&mut self) {
        if self.source_type == TranslatedShaderSourceType::Angle {
            let max_len = self
                .gl
                .get_shader_iv(self.service_id, GL_TRANSLATED_SHADER_SOURCE_LENGTH_ANGLE);
            self.translated_source = if max_len > 0 {
                self.gl
                    .get_translated_shader_source(self.service_id, max_len)
            } else {
                Vec::new()
            };
        }
    }

    /// `shader_state()`.
    pub fn shader_state(&self) -> ShaderState {
        self.shader_state
    }

    /// `service_id()`.
    pub fn service_id(&self) -> GLuint {
        self.service_id
    }

    /// `shader_type()`.
    pub fn shader_type(&self) -> GLenum {
        self.shader_type
    }

    /// `shader_version()`.
    pub fn shader_version(&self) -> i32 {
        self.shader_version
    }

    /// `source()`.
    pub fn source(&self) -> &[u8] {
        &self.source
    }

    /// `set_source(source)`.
    pub fn set_source(&mut self, source: &[u8]) {
        self.source = source.to_vec();
    }

    /// `translated_source()`.
    pub fn translated_source(&self) -> &[u8] {
        &self.translated_source
    }

    /// `last_compiled_source()`.
    pub fn last_compiled_source(&self) -> &[u8] {
        &self.last_compiled_source
    }

    /// `last_compiled_signature()`: the last compiled source, followed by the
    /// options that affect the compilation.
    pub fn last_compiled_signature(&self) -> Vec<u8> {
        match &self.options_affecting_compilation {
            Some(options) => {
                let mut signature = self.last_compiled_source.clone();
                signature.extend_from_slice(options.data.as_bytes());
                signature
            }
            None => self.last_compiled_source.clone(),
        }
    }

    /// `GetAttribInfo(name)`.
    pub fn get_attrib_info(&self, name: &str) -> Option<&T::Attribute> {
        self.attrib_map.get(name)
    }

    /// `GetUniformInfo(name)`: the name is looked up without its array index
    /// or field.
    pub fn get_uniform_info(&self, name: &str) -> Option<&T::Uniform> {
        self.uniform_map.get(top_variable_name(name))
    }

    /// `GetVaryingInfo(name)`.
    pub fn get_varying_info(&self, name: &str) -> Option<&T::Varying> {
        self.varying_map.get(top_variable_name(name))
    }

    /// `GetInterfaceBlockInfo(name)`.
    pub fn get_interface_block_info(&self, name: &str) -> Option<&T::InterfaceBlock> {
        self.interface_block_map.get(top_variable_name(name))
    }

    /// `GetOutputVariableInfo(name)`: the output variable whose mapped name is
    /// the top name.
    pub fn get_output_variable_info(&self, name: &str) -> Option<&T::OutputVariable> {
        let mapped_name = top_variable_name(name);
        self.output_variable_list
            .iter()
            .find(|value| value.mapped_name() == mapped_name)
    }

    /// `GetAttribMappedName(original_name)`: the key of the attribute.
    pub fn get_attrib_mapped_name(&self, original_name: &str) -> Option<&str> {
        self.attrib_map
            .iter()
            .find(|(_, value)| value.original_name() == original_name)
            .map(|(key, _)| key.as_str())
    }

    /// `GetUniformMappedName(original_name)`: the key of the uniform.
    pub fn get_uniform_mapped_name(&self, original_name: &str) -> Option<&str> {
        self.uniform_map
            .iter()
            .find(|(_, value)| value.original_name() == original_name)
            .map(|(key, _)| key.as_str())
    }

    /// `GetVaryingMappedName(original_name)`: the key of the varying.
    pub fn get_varying_mapped_name(&self, original_name: &str) -> Option<&str> {
        self.varying_map
            .iter()
            .find(|(_, value)| value.original_name() == original_name)
            .map(|(key, _)| key.as_str())
    }

    /// `GetInterfaceBlockMappedName(original_name)`: the key of the block.
    pub fn get_interface_block_mapped_name(&self, original_name: &str) -> Option<&str> {
        self.interface_block_map
            .iter()
            .find(|(_, value)| value.original_name() == original_name)
            .map(|(key, _)| key.as_str())
    }

    /// `GetOutputVariableMappedName(original_name)`: the mapped name of the
    /// output variable.
    pub fn get_output_variable_mapped_name(&self, original_name: &str) -> Option<&str> {
        self.output_variable_list
            .iter()
            .find(|value| value.original_name() == original_name)
            .map(|value| value.mapped_name())
    }

    /// `GetOriginalNameFromHashedName(hashed_name)`: the name of the first
    /// variable of any kind with that name, in the order of the C++.
    pub fn get_original_name_from_hashed_name(&self, hashed_name: &str) -> Option<&str> {
        if let Some(info) = self.get_attrib_info(hashed_name) {
            return Some(info.original_name());
        }
        if let Some(info) = self.get_uniform_info(hashed_name) {
            return Some(info.original_name());
        }
        if let Some(info) = self.get_varying_info(hashed_name) {
            return Some(info.original_name());
        }
        if let Some(info) = self.get_interface_block_info(hashed_name) {
            return Some(info.original_name());
        }
        self.get_output_variable_info(hashed_name)
            .map(|info| info.original_name())
    }

    /// `log_info()`.
    pub fn log_info(&self) -> &[u8] {
        &self.log_info
    }

    /// `valid()`: compiled, and the compile succeeded.
    pub fn valid(&self) -> bool {
        self.shader_state == ShaderState::Compiled && self.valid
    }

    /// `IsDeleted()`.
    pub fn is_deleted(&self) -> bool {
        self.marked_for_deletion
    }

    /// `InUse()`.
    pub fn in_use(&self) -> bool {
        debug_assert!(self.use_count >= 0);
        self.use_count != 0
    }

    /// `attrib_map()`.
    pub fn attrib_map(&self) -> &AttributeMap<T::Attribute> {
        &self.attrib_map
    }

    /// `uniform_map()`.
    pub fn uniform_map(&self) -> &UniformMap<T::Uniform> {
        &self.uniform_map
    }

    /// `varying_map()`.
    pub fn varying_map(&self) -> &VaryingMap<T::Varying> {
        &self.varying_map
    }

    /// `output_variable_list()`.
    pub fn output_variable_list(&self) -> &OutputVariableList<T::OutputVariable> {
        &self.output_variable_list
    }

    /// `interface_block_map()`.
    pub fn interface_block_map(&self) -> &InterfaceBlockMap<T::InterfaceBlock> {
        &self.interface_block_map
    }

    /// `set_attrib_map(attrib_map)`.
    pub fn set_attrib_map(&mut self, attrib_map: AttributeMap<T::Attribute>) {
        self.attrib_map = attrib_map;
    }

    /// `set_uniform_map(uniform_map)`.
    pub fn set_uniform_map(&mut self, uniform_map: UniformMap<T::Uniform>) {
        self.uniform_map = uniform_map;
    }

    /// `set_varying_map(varying_map)`.
    pub fn set_varying_map(&mut self, varying_map: VaryingMap<T::Varying>) {
        self.varying_map = varying_map;
    }

    /// `set_interface_block_map(interface_block_map)`.
    pub fn set_interface_block_map(
        &mut self,
        interface_block_map: InterfaceBlockMap<T::InterfaceBlock>,
    ) {
        self.interface_block_map = interface_block_map;
    }

    /// `set_output_variable_list(output_variable_list)`.
    pub fn set_output_variable_list(
        &mut self,
        output_variable_list: OutputVariableList<T::OutputVariable>,
    ) {
        self.output_variable_list = output_variable_list;
    }

    /// `Destroy()`.
    fn destroy(&mut self) {
        self.delete_service_id();
    }

    /// `IncUseCount()`.
    fn inc_use_count(&mut self) {
        self.use_count += 1;
    }

    /// `DecUseCount()`.
    fn dec_use_count(&mut self) {
        self.use_count -= 1;
        debug_assert!(self.use_count >= 0);
    }

    /// `MarkForDeletion()`.
    fn mark_for_deletion(&mut self) {
        debug_assert!(!self.marked_for_deletion);
        debug_assert_ne!(self.service_id, 0);
        self.marked_for_deletion = true;
    }

    /// `DeleteServiceID()`: deletes the GL shader, once.
    fn delete_service_id(&mut self) {
        if self.service_id != 0 {
            self.gl.delete_shader(self.service_id);
            self.service_id = 0;
        }
    }
}

/// `gpu::gles2::ShaderManager`: the shaders of a context, by client id.
pub struct ShaderManager<'a, T: ShaderVariableTypes> {
    shaders: HashMap<GLuint, Rc<RefCell<Shader<T>>>>,
    progress_reporter: Option<&'a dyn ProgressReporter>,
    gl: Rc<dyn GlShaderApi>,
}

impl<'a, T: ShaderVariableTypes> ShaderManager<'a, T> {
    /// `ShaderManager(progress_reporter)`. `gl` is the GL that the shaders use.
    pub fn new(
        progress_reporter: Option<&'a dyn ProgressReporter>,
        gl: Rc<dyn GlShaderApi>,
    ) -> Self {
        Self {
            shaders: HashMap::new(),
            progress_reporter,
            gl,
        }
    }

    /// `Destroy(have_context)`: deletes all the shaders. The GL shaders are
    /// deleted only if there is a context.
    pub fn destroy(&mut self, have_context: bool) {
        while let Some(&client_id) = self.shaders.keys().next() {
            if have_context {
                if let Some(shader) = self.shaders.get(&client_id) {
                    shader.borrow_mut().destroy();
                }
            }
            self.shaders.remove(&client_id);
            if let Some(reporter) = self.progress_reporter {
                reporter.report_progress();
            }
        }
    }

    /// `CreateShader(client_id, service_id, shader_type)`. If the client id is
    /// already used, the existing shader is returned, as the C++ insert does.
    pub fn create_shader(
        &mut self,
        client_id: GLuint,
        service_id: GLuint,
        shader_type: GLenum,
    ) -> Rc<RefCell<Shader<T>>> {
        debug_assert!(!self.shaders.contains_key(&client_id));
        let gl = Rc::clone(&self.gl);
        let shader = self
            .shaders
            .entry(client_id)
            .or_insert_with(|| Rc::new(RefCell::new(Shader::new(service_id, shader_type, gl))));
        Rc::clone(shader)
    }

    /// `GetShader(client_id)`.
    pub fn get_shader(&self, client_id: GLuint) -> Option<Rc<RefCell<Shader<T>>>> {
        self.shaders.get(&client_id).map(Rc::clone)
    }

    /// `GetClientId(service_id, &client_id)`: the client id of the first shader
    /// with that service id.
    pub fn get_client_id(&self, service_id: GLuint) -> Option<GLuint> {
        self.shaders
            .iter()
            .find(|(_, shader)| shader.borrow().service_id() == service_id)
            .map(|(client_id, _)| *client_id)
    }

    /// `IsOwned(shader)`.
    pub fn is_owned(&self, shader: &Rc<RefCell<Shader<T>>>) -> bool {
        self.shaders.values().any(|owned| Rc::ptr_eq(owned, shader))
    }

    /// `RemoveShaderIfUnused(shader)`.
    ///
    /// # Panics
    ///
    /// Panics if `shader` is not owned, as the C++ `NOTREACHED()` does.
    fn remove_shader_if_unused(&mut self, shader: &Rc<RefCell<Shader<T>>>) {
        debug_assert!(self.is_owned(shader));
        let unused = {
            let mut shader_ref = shader.borrow_mut();
            if shader_ref.is_deleted() && !shader_ref.in_use() {
                shader_ref.delete_service_id();
                true
            } else {
                false
            }
        };
        if !unused {
            return;
        }
        let client_id = self
            .shaders
            .iter()
            .find(|(_, owned)| Rc::ptr_eq(owned, shader))
            .map(|(client_id, _)| *client_id);
        match client_id {
            Some(client_id) => {
                self.shaders.remove(&client_id);
            }
            None => panic!("the shader is not owned by the manager"),
        }
    }

    /// `Delete(shader)`: deletes the shader once it is no longer in use.
    pub fn delete(&mut self, shader: &Rc<RefCell<Shader<T>>>) {
        debug_assert!(self.is_owned(shader));
        shader.borrow_mut().mark_for_deletion();
        self.remove_shader_if_unused(shader);
    }

    /// `UseShader(shader)`.
    pub fn use_shader(&mut self, shader: &Rc<RefCell<Shader<T>>>) {
        debug_assert!(self.is_owned(shader));
        shader.borrow_mut().inc_use_count();
    }

    /// `UnuseShader(shader)`.
    pub fn unuse_shader(&mut self, shader: &Rc<RefCell<Shader<T>>>) {
        debug_assert!(self.is_owned(shader));
        shader.borrow_mut().dec_use_count();
        self.remove_shader_if_unused(shader);
    }
}

impl<T: ShaderVariableTypes> Drop for ShaderManager<'_, T> {
    /// `~ShaderManager()`: `Destroy()` must have been called first.
    fn drop(&mut self) {
        debug_assert!(self.shaders.is_empty());
    }
}

#[cfg(test)]
mod tests;

// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/shader_manager_unittest.cc`.
//!
//! The C++ uses gmock mocks of the GL and of the translator. Here `FakeGl`
//! records the calls and answers the queries, and `FakeTranslator` returns a
//! scripted result. The variables are built by the helpers of this module, in
//! place of `TestHelper::Construct*`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpu_command_buffer_s3::gl2_types::{GLenum, GLint, GLsizei, GLuint};
use gpu_command_buffer_s4::shader_translator::{
    AttributeMap, InterfaceBlockMap, MappedVariable, OptionsAffectingCompilationString,
    OutputVariableList, UniformMap, VaryingMap,
};

use super::{
    GlShaderApi, ShaderManager, ShaderState, ShaderTranslatorFor, ShaderVariable,
    ShaderVariableTypes, TranslateOutcome, TranslatedShaderSourceType, Translation,
    GL_COMPILE_STATUS, GL_FALSE, GL_INFO_LOG_LENGTH, GL_TRANSLATED_SHADER_SOURCE_LENGTH_ANGLE,
    GL_TRUE,
};

const GL_VERTEX_SHADER: GLenum = 0x8B31;
const GL_FLOAT_VEC2: u32 = 0x8B50;
const GL_FLOAT_VEC3: u32 = 0x8B51;
const GL_FLOAT_VEC4: u32 = 0x8B52;
const GL_FLOAT_MAT2: u32 = 0x8B5A;
const GL_FLOAT_MAT3: u32 = 0x8B5B;
const GL_MEDIUM_FLOAT: u32 = 0x8DF1;

/// A variable of any kind. The C++ `sh::` types have these fields.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Variable {
    name: String,
    mapped_name: String,
    var_type: u32,
    size: i32,
    precision: u32,
    static_use: bool,
}

impl MappedVariable for Variable {
    fn mapped_name(&self) -> &str {
        &self.mapped_name
    }
}

impl ShaderVariable for Variable {
    fn original_name(&self) -> &str {
        &self.name
    }
}

/// An interface block, with its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InterfaceBlock {
    name: String,
    mapped_name: String,
    instance_name: String,
    array_size: i32,
    static_use: bool,
    fields: Vec<Variable>,
}

impl MappedVariable for InterfaceBlock {
    fn mapped_name(&self) -> &str {
        &self.mapped_name
    }
}

impl ShaderVariable for InterfaceBlock {
    fn original_name(&self) -> &str {
        &self.name
    }
}

struct TestTypes;

impl ShaderVariableTypes for TestTypes {
    type Attribute = Variable;
    type Uniform = Variable;
    type Varying = Variable;
    type InterfaceBlock = InterfaceBlock;
    type OutputVariable = Variable;
}

/// `TestHelper::ConstructAttribute` and the other constructors. The mapped name
/// is the name, as in the C++ tests.
fn variable(name: &str, var_type: u32, size: i32, precision: u32, static_use: bool) -> Variable {
    Variable {
        name: name.to_string(),
        mapped_name: name.to_string(),
        var_type,
        size,
        precision,
        static_use,
    }
}

/// The GL of the tests: it records the calls and answers the queries.
#[derive(Default)]
struct FakeGl {
    sources: RefCell<Vec<Vec<u8>>>,
    compiles: Cell<u32>,
    compile_status: Cell<GLint>,
    info_log: RefCell<Vec<u8>>,
    translated_source: RefCell<Vec<u8>>,
    deleted: RefCell<Vec<GLuint>>,
}

impl GlShaderApi for FakeGl {
    fn shader_source(&self, _shader: GLuint, source: &[u8]) {
        self.sources.borrow_mut().push(source.to_vec());
    }

    fn compile_shader(&self, _shader: GLuint) {
        self.compiles.set(self.compiles.get() + 1);
    }

    fn get_shader_iv(&self, _shader: GLuint, pname: GLenum) -> GLint {
        match pname {
            GL_COMPILE_STATUS => self.compile_status.get(),
            // The length includes the NUL byte, as GL reports it.
            GL_INFO_LOG_LENGTH => self.info_log.borrow().len() as GLint + 1,
            GL_TRANSLATED_SHADER_SOURCE_LENGTH_ANGLE => {
                self.translated_source.borrow().len() as GLint + 1
            }
            _ => 0,
        }
    }

    fn get_shader_info_log(&self, _shader: GLuint, buf_size: GLsizei) -> Vec<u8> {
        let log = self.info_log.borrow();
        let len = log.len().min(buf_size.max(1) as usize - 1);
        log.get(..len).unwrap_or_default().to_vec()
    }

    fn get_translated_shader_source(&self, _shader: GLuint, buf_size: GLsizei) -> Vec<u8> {
        let source = self.translated_source.borrow();
        let len = source.len().min(buf_size.max(1) as usize - 1);
        source.get(..len).unwrap_or_default().to_vec()
    }

    fn delete_shader(&self, shader: GLuint) {
        self.deleted.borrow_mut().push(shader);
    }
}

/// A translator whose next result is scripted.
struct FakeTranslator {
    next: RefCell<Option<TranslateOutcome<TestTypes>>>,
    options: Option<Rc<OptionsAffectingCompilationString>>,
}

impl FakeTranslator {
    fn new(next: TranslateOutcome<TestTypes>) -> Self {
        Self {
            next: RefCell::new(Some(next)),
            options: Some(Rc::new(OptionsAffectingCompilationString {
                data: "options".to_string(),
            })),
        }
    }
}

impl ShaderTranslatorFor<TestTypes> for FakeTranslator {
    fn get_string_for_options_that_would_affect_compilation(
        &self,
    ) -> Option<Rc<OptionsAffectingCompilationString>> {
        self.options.clone()
    }

    fn translate(&self, _source: &[u8]) -> TranslateOutcome<TestTypes> {
        self.next.borrow_mut().take().unwrap_or(TranslateOutcome {
            log_info: Vec::new(),
            translation: None,
        })
    }
}

struct Fixture {
    gl: Rc<FakeGl>,
    manager: ShaderManager<'static, TestTypes>,
}

impl Fixture {
    fn new() -> Self {
        let gl = Rc::new(FakeGl::default());
        let manager = ShaderManager::new(None, Rc::clone(&gl) as Rc<dyn GlShaderApi>);
        Self { gl, manager }
    }

    fn deleted(&self) -> Vec<GLuint> {
        self.gl.deleted.borrow().clone()
    }
}

impl Drop for Fixture {
    /// `~ShaderManagerTest()`: `manager_.Destroy(false)`.
    fn drop(&mut self) {
        self.manager.destroy(false);
    }
}

#[test]
fn basic() {
    let mut fixture = Fixture::new();
    let client1_id = 1;
    let service1_id = 11;
    let client2_id = 2;
    // Check we can create a shader.
    let info0 = fixture
        .manager
        .create_shader(client1_id, service1_id, GL_VERTEX_SHADER);
    let shader1 = fixture.manager.get_shader(client1_id).expect("created");
    assert!(Rc::ptr_eq(&info0, &shader1));
    // Check we get nothing for a non-existent shader.
    assert!(fixture.manager.get_shader(client2_id).is_none());
    // Check we can't get the shader after we remove it.
    fixture.manager.delete(&shader1);
    assert_eq!(fixture.deleted(), [service1_id]);
    assert!(fixture.manager.get_shader(client1_id).is_none());
}

#[test]
fn destroy() {
    let mut fixture = Fixture::new();
    let client1_id = 1;
    let service1_id = 11;
    let shader1 = fixture
        .manager
        .create_shader(client1_id, service1_id, GL_VERTEX_SHADER);
    assert_eq!(shader1.borrow().service_id(), service1_id);
    fixture.manager.destroy(true);
    assert_eq!(fixture.deleted(), [service1_id]);
    // Check that the resources got freed.
    assert!(fixture.manager.get_shader(client1_id).is_none());
}

#[test]
fn destroy_without_a_context_does_not_delete_the_gl_shaders() {
    let mut fixture = Fixture::new();
    fixture.manager.create_shader(1, 11, GL_VERTEX_SHADER);
    fixture.manager.destroy(false);
    assert!(fixture.deleted().is_empty());
    assert!(fixture.manager.get_shader(1).is_none());
}

#[test]
fn delete_bug() {
    let mut fixture = Fixture::new();
    let client1_id = 1;
    let client2_id = 2;
    let service1_id = 11;
    let service2_id = 12;
    let shader1 = fixture
        .manager
        .create_shader(client1_id, service1_id, GL_VERTEX_SHADER);
    let shader2 = fixture
        .manager
        .create_shader(client2_id, service2_id, GL_VERTEX_SHADER);
    fixture.manager.use_shader(&shader1);
    // The shader is in use, so it is not deleted yet.
    fixture.manager.delete(&shader1);
    assert!(fixture.deleted().is_empty());
    fixture.manager.delete(&shader2);
    assert_eq!(fixture.deleted(), [service2_id]);
    assert!(fixture.manager.is_owned(&shader1));
    assert!(!fixture.manager.is_owned(&shader2));
    fixture.manager.unuse_shader(&shader1);
    assert_eq!(fixture.deleted(), [service2_id, service1_id]);
}

#[test]
fn do_compile_success_copies_the_translation() {
    let mut fixture = Fixture::new();
    let client1_id = 1;
    let service1_id = 11;
    let client1_source: &[u8] = b"hello world";
    let translated_source: &[u8] = b"poo";

    let shader1 = fixture
        .manager
        .create_shader(client1_id, service1_id, GL_VERTEX_SHADER);
    {
        let shader = shader1.borrow();
        assert_eq!(shader.service_id(), service1_id);
        assert_eq!(shader.shader_type(), GL_VERTEX_SHADER);
        assert!(!shader.valid());
        assert!(!shader.in_use());
        assert!(shader.source().is_empty());
        assert!(shader.log_info().is_empty());
        assert!(shader.last_compiled_source().is_empty());
        assert!(shader.translated_source().is_empty());
        assert!(shader.attrib_map().is_empty());
        assert!(shader.uniform_map().is_empty());
        assert!(shader.varying_map().is_empty());
        assert_eq!(shader.shader_state(), ShaderState::Waiting);
    }
    shader1.borrow_mut().set_source(client1_source);
    assert_eq!(shader1.borrow().source(), client1_source);
    assert!(shader1.borrow().last_compiled_source().is_empty());

    // DoCompile does nothing unless RequestCompile was called.
    shader1.borrow_mut().do_compile();
    assert_eq!(shader1.borrow().shader_state(), ShaderState::Waiting);
    assert!(!shader1.borrow().valid());

    // RequestCompile updates the state and the last compiled source, but the
    // compile is not valid yet.
    let attrib_map: AttributeMap<Variable> = [
        (
            "attr1".to_string(),
            variable("attr1", GL_FLOAT_VEC2, 2, GL_MEDIUM_FLOAT, false),
        ),
        (
            "attr2".to_string(),
            variable("attr2", GL_FLOAT_VEC3, 4, 0x8DF2, false),
        ),
    ]
    .into_iter()
    .collect();
    let uniform_map: UniformMap<Variable> = [
        (
            "uni1".to_string(),
            variable("uni1", GL_FLOAT_MAT2, 3, 0x8DF0, true),
        ),
        (
            "uni2".to_string(),
            variable("uni2", GL_FLOAT_MAT3, 5, GL_MEDIUM_FLOAT, false),
        ),
    ]
    .into_iter()
    .collect();
    let varying_map: VaryingMap<Variable> = [(
        "varying1".to_string(),
        variable("varying1", GL_FLOAT_VEC4, 1, 0x8DF2, false),
    )]
    .into_iter()
    .collect();
    let output_variable_list: OutputVariableList<Variable> = vec![variable(
        "gl_FragColor",
        GL_FLOAT_VEC4,
        4,
        GL_MEDIUM_FLOAT,
        true,
    )];
    let interface_block_fields = vec![variable("field1", GL_FLOAT_VEC4, 1, GL_MEDIUM_FLOAT, false)];
    let interface_block_map: InterfaceBlockMap<InterfaceBlock> = [(
        "block1".to_string(),
        InterfaceBlock {
            name: "block1".to_string(),
            mapped_name: "block1".to_string(),
            instance_name: "block1instance".to_string(),
            array_size: 1,
            static_use: false,
            fields: interface_block_fields.clone(),
        },
    )]
    .into_iter()
    .collect();

    let translation = Translation {
        translated_source: translated_source.to_vec(),
        shader_version: 300,
        attrib_map: attrib_map.clone(),
        uniform_map: uniform_map.clone(),
        varying_map: varying_map.clone(),
        interface_block_map: interface_block_map.clone(),
        output_variable_list: output_variable_list.clone(),
    };
    fixture
        .gl
        .translated_source
        .replace(translated_source.to_vec());
    fixture.gl.compile_status.set(GL_TRUE);
    let translator = Rc::new(FakeTranslator::new(TranslateOutcome {
        log_info: Vec::new(),
        translation: Some(translation),
    }));
    shader1
        .borrow_mut()
        .request_compile(Some(translator), TranslatedShaderSourceType::Angle);
    assert_eq!(
        shader1.borrow().shader_state(),
        ShaderState::CompileRequested
    );
    assert_eq!(shader1.borrow().last_compiled_source(), client1_source);
    assert!(!shader1.borrow().valid());

    shader1.borrow_mut().do_compile();
    let shader = shader1.borrow();
    assert!(shader.valid());
    assert_eq!(shader.shader_version(), 300);
    // When the compile succeeds, no log is recorded.
    assert!(shader.log_info().is_empty());
    assert_eq!(shader.last_compiled_source(), client1_source);
    assert_eq!(shader.translated_source(), translated_source);
    assert_eq!(
        shader.last_compiled_signature(),
        [client1_source, b"options".as_slice()].concat()
    );
    assert_eq!(fixture.gl.compiles.get(), 1);
    assert_eq!(
        fixture.gl.sources.borrow().as_slice(),
        [translated_source.to_vec()]
    );

    // The variables are copied, and they are found by name.
    assert_eq!(shader.attrib_map(), &attrib_map);
    for (key, expected) in &attrib_map {
        assert_eq!(shader.get_attrib_info(key), Some(expected));
        assert_eq!(
            shader.get_original_name_from_hashed_name(key),
            Some(expected.name.as_str())
        );
    }
    assert_eq!(shader.uniform_map(), &uniform_map);
    for (key, expected) in &uniform_map {
        assert_eq!(shader.get_uniform_info(key), Some(expected));
        assert_eq!(
            shader.get_original_name_from_hashed_name(key),
            Some(expected.name.as_str())
        );
    }
    assert_eq!(shader.varying_map(), &varying_map);
    for (key, expected) in &varying_map {
        assert_eq!(shader.get_varying_info(key), Some(expected));
        assert_eq!(
            shader.get_original_name_from_hashed_name(key),
            Some(expected.name.as_str())
        );
    }
    assert_eq!(shader.interface_block_map(), &interface_block_map);
    let block = shader.get_interface_block_info("block1").expect("block");
    assert_eq!(block.array_size, 1);
    assert!(!block.static_use);
    assert_eq!(block.instance_name, "block1instance");
    assert_eq!(block.fields, interface_block_fields);
    // A field is found through the block name.
    assert_eq!(
        shader.get_original_name_from_hashed_name("block1.field1"),
        Some("block1")
    );
    assert_eq!(shader.output_variable_list(), &output_variable_list);
    for expected in &output_variable_list {
        assert_eq!(
            shader.get_output_variable_info(&expected.mapped_name),
            Some(expected)
        );
        assert_eq!(
            shader.get_original_name_from_hashed_name(&expected.mapped_name),
            Some(expected.name.as_str())
        );
    }
}

#[test]
fn do_compile_translation_failure_records_the_log_only() {
    let mut fixture = Fixture::new();
    let shader1 = fixture.manager.create_shader(1, 11, GL_VERTEX_SHADER);
    shader1.borrow_mut().set_source(b"hello world");
    let translator = Rc::new(FakeTranslator::new(TranslateOutcome {
        log_info: b"foo".to_vec(),
        translation: None,
    }));
    shader1
        .borrow_mut()
        .request_compile(Some(translator), TranslatedShaderSourceType::Angle);
    shader1.borrow_mut().do_compile();
    let shader = shader1.borrow();
    assert!(!shader.valid());
    assert_eq!(shader.log_info(), b"foo");
    // The driver does not see the shader, and nothing is translated.
    assert!(shader.translated_source().is_empty());
    assert!(shader.attrib_map().is_empty());
    assert!(shader.uniform_map().is_empty());
    assert!(shader.varying_map().is_empty());
    assert!(shader.output_variable_list().is_empty());
    assert_eq!(fixture.gl.compiles.get(), 0);
    assert_eq!(shader.shader_state(), ShaderState::Compiled);
}

#[test]
fn do_compile_gl_failure_records_the_driver_log() {
    let mut fixture = Fixture::new();
    let shader1 = fixture.manager.create_shader(1, 11, GL_VERTEX_SHADER);
    shader1.borrow_mut().set_source(b"hello world");
    fixture.gl.compile_status.set(GL_FALSE);
    fixture.gl.info_log.replace(b"driver says no".to_vec());
    shader1
        .borrow_mut()
        .request_compile(None, TranslatedShaderSourceType::Gl);
    shader1.borrow_mut().do_compile();
    let shader = shader1.borrow();
    assert!(!shader.valid());
    assert_eq!(shader.log_info(), b"driver says no");
    // Without a translator the driver compiles the source as it is.
    assert_eq!(
        fixture.gl.sources.borrow().as_slice(),
        [b"hello world".to_vec()]
    );
    assert!(shader.translated_source().is_empty());
}

#[test]
fn do_compile_angle_reads_the_translated_source_from_gl() {
    let mut fixture = Fixture::new();
    let shader1 = fixture.manager.create_shader(1, 11, GL_VERTEX_SHADER);
    shader1.borrow_mut().set_source(b"src");
    fixture.gl.translated_source.replace(b"translated".to_vec());
    fixture.gl.compile_status.set(GL_TRUE);
    shader1
        .borrow_mut()
        .request_compile(None, TranslatedShaderSourceType::Angle);
    shader1.borrow_mut().do_compile();
    assert!(shader1.borrow().valid());
    assert_eq!(shader1.borrow().translated_source(), b"translated");
}

#[test]
fn do_compile_truncates_the_source_at_the_first_nul() {
    let mut fixture = Fixture::new();
    let shader1 = fixture.manager.create_shader(1, 11, GL_VERTEX_SHADER);
    shader1.borrow_mut().set_source(b"ab\0cd");
    fixture.gl.compile_status.set(GL_TRUE);
    shader1
        .borrow_mut()
        .request_compile(None, TranslatedShaderSourceType::Gl);
    shader1.borrow_mut().do_compile();
    assert_eq!(fixture.gl.sources.borrow().as_slice(), [b"ab".to_vec()]);
}

#[test]
fn shader_info_use_count() {
    let mut fixture = Fixture::new();
    let client1_id = 1;
    let service1_id = 11;
    // Check we can create a shader.
    let shader1 = fixture
        .manager
        .create_shader(client1_id, service1_id, GL_VERTEX_SHADER);
    assert!(!shader1.borrow().in_use());
    assert!(!shader1.borrow().is_deleted());
    fixture.manager.use_shader(&shader1);
    assert!(shader1.borrow().in_use());
    fixture.manager.use_shader(&shader1);
    assert!(shader1.borrow().in_use());
    fixture.manager.delete(&shader1);
    assert!(shader1.borrow().is_deleted());
    let shader2 = fixture.manager.get_shader(client1_id).expect("still owned");
    assert!(Rc::ptr_eq(&shader1, &shader2));
    fixture.manager.unuse_shader(&shader1);
    assert!(shader1.borrow().in_use());
    // This deletes the shader, since it is deleted and not in use any more.
    fixture.manager.unuse_shader(&shader1);
    assert!(fixture.manager.get_shader(client1_id).is_none());
    assert_eq!(fixture.deleted(), [service1_id]);

    let shader1 = fixture
        .manager
        .create_shader(client1_id, service1_id, GL_VERTEX_SHADER);
    assert!(!shader1.borrow().in_use());
    fixture.manager.use_shader(&shader1);
    fixture.manager.use_shader(&shader1);
    assert!(shader1.borrow().in_use());
    fixture.manager.unuse_shader(&shader1);
    assert!(shader1.borrow().in_use());
    fixture.manager.unuse_shader(&shader1);
    assert!(!shader1.borrow().in_use());
    assert!(Rc::ptr_eq(
        &shader1,
        &fixture.manager.get_shader(client1_id).expect("owned")
    ));
    fixture.manager.delete(&shader1);
    assert!(fixture.manager.get_shader(client1_id).is_none());
    assert_eq!(fixture.deleted(), [service1_id, service1_id]);
}

#[test]
fn get_client_id_finds_the_client_of_a_service_id() {
    let mut fixture = Fixture::new();
    fixture.manager.create_shader(5, 50, GL_VERTEX_SHADER);
    assert_eq!(fixture.manager.get_client_id(50), Some(5));
    assert_eq!(fixture.manager.get_client_id(51), None);
}

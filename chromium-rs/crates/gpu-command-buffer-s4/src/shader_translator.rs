// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/shader_translator.h` and `.cc`: translates GLSL
//! shaders with the ANGLE compiler, and reports the attributes, uniforms,
//! varyings, interface blocks and output variables that the shader has.
//!
//! ANGLE is a third-party library, which is not ported. Its entry points are
//! the traits [`ShLibrary`] and [`ShCompiler`], which the caller supplies, and
//! all the logic of the translator is here. The unit tests use a fake library.
//!
//! The `sh::` types of ANGLE that this file stores are the associated types of
//! [`ShCompiler`]. Their maps are keyed by the mapped name, as in the C++.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

/// `GL_FRAGMENT_SHADER`.
pub const GL_FRAGMENT_SHADER: u32 = 0x8B30;
/// `GL_VERTEX_SHADER`.
pub const GL_VERTEX_SHADER: u32 = 0x8B31;

/// `ShShaderSpec`: the shader specifications that the translator accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShShaderSpec {
    /// `SH_GLES2_SPEC`.
    Gles2,
    /// `SH_WEBGL_SPEC`.
    WebGl,
    /// `SH_GLES3_SPEC`.
    Gles3,
    /// `SH_WEBGL2_SPEC`.
    WebGl2,
}

/// `ShShaderOutput`: the language that the translator writes. The value is
/// the ANGLE enum, which the library interprets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShShaderOutput(pub u32);

/// `ShCompileOptions`: the options of a compilation. Each field is a flag of
/// the ANGLE struct, with the C++ name in its documentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShCompileOptions {
    /// `objectCode`.
    pub object_code: bool,
    /// `limitExpressionComplexity`.
    pub limit_expression_complexity: bool,
    /// `limitCallStackDepth`.
    pub limit_call_stack_depth: bool,
    /// `clampIndirectArrayBounds`.
    pub clamp_indirect_array_bounds: bool,
    /// `emulateGLDrawID`.
    pub emulate_gl_draw_id: bool,
    /// `emulateGLBaseVertexBaseInstance`.
    pub emulate_gl_base_vertex_base_instance: bool,
    /// `initOutputVariables`.
    pub init_output_variables: bool,
    /// `intermediateTree`.
    pub intermediate_tree: bool,
    /// `initGLPosition`.
    pub init_gl_position: bool,
    /// `unfoldShortCircuit`.
    pub unfold_short_circuit: bool,
    /// `scalarizeVecAndMatConstructorArgs`.
    pub scalarize_vec_and_mat_constructor_args: bool,
    /// `regenerateStructNames`.
    pub regenerate_struct_names: bool,
    /// `emulateAbsIntFunction`.
    pub emulate_abs_int_function: bool,
    /// `rewriteTexelFetchOffsetToTexelFetch`.
    pub rewrite_texel_fetch_offset_to_texel_fetch: bool,
    /// `addAndTrueToLoopCondition`.
    pub add_and_true_to_loop_condition: bool,
    /// `emulateIsnanFloatFunction`.
    pub emulate_isnan_float_function: bool,
    /// `useUnusedStandardSharedBlocks`.
    pub use_unused_standard_shared_blocks: bool,
    /// `removeInvariantAndCentroidForESSL3`.
    pub remove_invariant_and_centroid_for_essl3: bool,
    /// `dontUseLoopsToInitializeVariables`.
    pub dont_use_loops_to_initialize_variables: bool,
    /// `removeDynamicIndexingOfSwizzledVector`.
    pub remove_dynamic_indexing_of_swizzled_vector: bool,
    /// `initializeUninitializedLocals`.
    pub initialize_uninitialized_locals: bool,
}

/// A variable whose map is keyed by its mapped name: the `sh::Attribute`,
/// `sh::Uniform`, `sh::Varying` and `sh::InterfaceBlock` of ANGLE.
pub trait MappedVariable: Clone {
    /// The `mappedName` field.
    fn mapped_name(&self) -> &str;
}

/// `AttributeMap`, keyed by the mapped name.
pub type AttributeMap<A> = HashMap<String, A>;
/// `OutputVariableList`.
pub type OutputVariableList<O> = Vec<O>;
/// `UniformMap`, keyed by the mapped name.
pub type UniformMap<U> = HashMap<String, U>;
/// `VaryingMap`, keyed by the mapped name.
pub type VaryingMap<V> = HashMap<String, V>;
/// `InterfaceBlockMap`, keyed by the mapped name.
pub type InterfaceBlockMap<B> = HashMap<String, B>;

/// `OptionsAffectingCompilationString`: `base::RefCountedData<std::string>`.
#[derive(Debug, PartialEq, Eq)]
pub struct OptionsAffectingCompilationString {
    /// The string, which is unique for a set of options that would affect the
    /// compilation.
    pub data: String,
}

/// One compiler instance of the ANGLE library, `ShHandle`.
pub trait ShCompiler {
    /// The `sh::Attribute` type.
    type Attribute: MappedVariable;
    /// The `sh::Uniform` type.
    type Uniform: MappedVariable;
    /// The `sh::Varying` type.
    type Varying: MappedVariable;
    /// The `sh::InterfaceBlock` type.
    type InterfaceBlock: MappedVariable;
    /// The `sh::OutputVariable` type.
    type OutputVariable: Clone;

    /// `sh::Compile(compiler, sources, count, options)`.
    fn compile(&mut self, sources: &[&str], options: &ShCompileOptions) -> bool;
    /// `sh::GetObjectCode(compiler)`.
    fn get_object_code(&self) -> String;
    /// `sh::GetShaderVersion(compiler)`.
    fn get_shader_version(&self) -> i32;
    /// `sh::GetAttributes(compiler)`. `None` is the null pointer of the C++.
    fn get_attributes(&self) -> Option<Vec<Self::Attribute>>;
    /// `sh::GetUniforms(compiler)`.
    fn get_uniforms(&self) -> Option<Vec<Self::Uniform>>;
    /// `sh::GetVaryings(compiler)`.
    fn get_varyings(&self) -> Option<Vec<Self::Varying>>;
    /// `sh::GetInterfaceBlocks(compiler)`.
    fn get_interface_blocks(&self) -> Option<Vec<Self::InterfaceBlock>>;
    /// `sh::GetOutputVariables(compiler)`, which the C++ dereferences.
    fn get_output_variables(&self) -> Vec<Self::OutputVariable>;
    /// `sh::GetInfoLog(compiler)`.
    fn get_info_log(&self) -> String;
    /// `sh::ClearResults(compiler)`.
    fn clear_results(&mut self);
    /// `sh::GetBuiltInResourcesString(compiler)`.
    fn get_built_in_resources_string(&self) -> String;
}

/// The ANGLE library: the process-wide functions and the constructor of the
/// compiler.
pub trait ShLibrary {
    /// The `ShBuiltInResources` struct.
    type Resources;
    /// The compiler type.
    type Compiler: ShCompiler;

    /// `sh::Initialize()`: returns false on failure.
    fn initialize() -> bool;
    /// `sh::Finalize()`.
    fn finalize();
    /// `sh::ConstructCompiler(...)`. `None` is the null handle.
    fn construct_compiler(
        shader_type: u32,
        shader_spec: ShShaderSpec,
        shader_output_language: ShShaderOutput,
        resources: &Self::Resources,
    ) -> Option<Self::Compiler>;
}

/// `gpu::gles2::ShaderTranslatorInterface`: the translator as the command
/// decoder uses it.
pub trait ShaderTranslatorInterface {
    /// The compiler that the translator uses.
    type Library: ShLibrary;

    /// `Init(...)`: must be called once before the translator is used.
    fn init(
        &mut self,
        shader_type: u32,
        shader_spec: ShShaderSpec,
        resources: &<Self::Library as ShLibrary>::Resources,
        shader_output_language: ShShaderOutput,
        driver_bug_workarounds: &ShCompileOptions,
        gl_shader_interm_output: bool,
    ) -> bool;

    /// `GetStringForOptionsThatWouldAffectCompilation()`.
    fn get_string_for_options_that_would_affect_compilation(
        &self,
    ) -> Option<Rc<OptionsAffectingCompilationString>>;
}

/// The outputs of [`ShaderTranslator::translate`]. The C++ takes pointers that
/// may be null, and they are `None` here. The info log is filled whether or not
/// the shader compiled, and the rest only on success.
pub struct TranslateOutputs<'a, L: ShLibrary> {
    /// `info_log`.
    pub info_log: Option<&'a mut String>,
    /// `translated_source`.
    pub translated_source: Option<&'a mut String>,
    /// `shader_version`.
    pub shader_version: Option<&'a mut i32>,
    /// `attrib_map`.
    pub attrib_map: Option<&'a mut AttributeMap<<L::Compiler as ShCompiler>::Attribute>>,
    /// `uniform_map`.
    pub uniform_map: Option<&'a mut UniformMap<<L::Compiler as ShCompiler>::Uniform>>,
    /// `varying_map`.
    pub varying_map: Option<&'a mut VaryingMap<<L::Compiler as ShCompiler>::Varying>>,
    /// `interface_block_map`.
    pub interface_block_map:
        Option<&'a mut InterfaceBlockMap<<L::Compiler as ShCompiler>::InterfaceBlock>>,
    /// `output_variable_list`.
    pub output_variable_list:
        Option<&'a mut OutputVariableList<<L::Compiler as ShCompiler>::OutputVariable>>,
}

impl<L: ShLibrary> Default for TranslateOutputs<'_, L> {
    fn default() -> Self {
        Self {
            info_log: None,
            translated_source: None,
            shader_version: None,
            attrib_map: None,
            uniform_map: None,
            varying_map: None,
            interface_block_map: None,
            output_variable_list: None,
        }
    }
}

/// `ShaderTranslatorInitializer`: the process-wide initialization of ANGLE. ANGLE
/// has one global state, so the flag is one for the process, whichever library
/// type is used. The C++ calls `sh::Finalize` at exit, which is not done here,
/// since the statics of Rust are not destroyed at exit.
fn ensure_initialized(initialize: fn() -> bool) {
    static INITIALIZED: OnceLock<bool> = OnceLock::new();
    // The C++ CHECKs the result, so an initialization failure stops the process.
    let initialized = INITIALIZED.get_or_init(initialize);
    assert!(*initialized, "sh::Initialize() failed");
}

/// `ShaderTranslator::DestructionObserver`.
pub trait DestructionObserver {
    /// `OnDestruct(translator)`. The translator is being destroyed, so it is not
    /// passed.
    fn on_destruct(&self);
}

/// `gpu::gles2::ShaderTranslator`.
pub struct ShaderTranslator<L: ShLibrary> {
    /// The compiler, or `None` before `init` succeeds. It is in a cell because
    /// `translate` takes `&self`, as in the C++, and the compiler changes.
    compiler: RefCell<Option<L::Compiler>>,
    compile_options: ShCompileOptions,
    options_affecting_compilation: Option<Rc<OptionsAffectingCompilationString>>,
    destruction_observers: Vec<Rc<dyn DestructionObserver>>,
}

impl<L: ShLibrary> Default for ShaderTranslator<L> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L: ShLibrary> ShaderTranslator<L> {
    /// `ShaderTranslator()`: not initialized.
    pub fn new() -> Self {
        Self {
            compiler: RefCell::new(None),
            compile_options: ShCompileOptions::default(),
            options_affecting_compilation: None,
            destruction_observers: Vec::new(),
        }
    }

    /// `GetCompileOptions()`.
    pub fn get_compile_options(&self) -> &ShCompileOptions {
        &self.compile_options
    }

    /// `AddDestructionObserver(observer)`. An observer is added once.
    pub fn add_destruction_observer(&mut self, observer: Rc<dyn DestructionObserver>) {
        if !self
            .destruction_observers
            .iter()
            .any(|known| Rc::ptr_eq(known, &observer))
        {
            self.destruction_observers.push(observer);
        }
    }

    /// `RemoveDestructionObserver(observer)`.
    pub fn remove_destruction_observer(&mut self, observer: &Rc<dyn DestructionObserver>) {
        self.destruction_observers
            .retain(|known| !Rc::ptr_eq(known, observer));
    }

    /// `Translate(...)`: compiles `shader_source`. Returns true on success.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when the translator is not initialized.
    pub fn translate(&self, shader_source: &str, outputs: TranslateOutputs<'_, L>) -> bool {
        let mut compiler_cell = self.compiler.borrow_mut();
        let Some(compiler) = compiler_cell.as_mut() else {
            debug_assert!(false, "the translator is not initialized");
            return false;
        };

        let success = compiler.compile(&[shader_source], &self.compile_options);

        let TranslateOutputs {
            info_log,
            translated_source,
            shader_version,
            attrib_map,
            uniform_map,
            varying_map,
            interface_block_map,
            output_variable_list,
        } = outputs;

        if success {
            // Get the translated shader.
            if let Some(translated_source) = translated_source {
                *translated_source = compiler.get_object_code();
            }
            // Get the shader version.
            if let Some(shader_version) = shader_version {
                *shader_version = compiler.get_shader_version();
            }
            // Get the info for attributes, uniforms, varyings, interface blocks
            // and output variables.
            fill_map(compiler.get_attributes(), attrib_map, |a| {
                a.mapped_name().to_owned()
            });
            fill_map(compiler.get_uniforms(), uniform_map, |u| {
                u.mapped_name().to_owned()
            });
            fill_map(compiler.get_varyings(), varying_map, |v| {
                v.mapped_name().to_owned()
            });
            fill_map(compiler.get_interface_blocks(), interface_block_map, |b| {
                b.mapped_name().to_owned()
            });
            if let Some(list) = output_variable_list {
                *list = compiler.get_output_variables();
            }
        }

        // Get the info log.
        if let Some(info_log) = info_log {
            *info_log = compiler.get_info_log();
        }

        // The compiler does not need the results any more.
        compiler.clear_results();
        success
    }
}

/// `GetAttributes`, `GetUniforms` and the others: clears the map, then fills it
/// with each variable under its mapped name. A later variable with the same
/// name replaces an earlier one. A `None` map is left alone, as is a `None`
/// list.
fn fill_map<V: Clone, K: Fn(&V) -> String>(
    list: Option<Vec<V>>,
    map: Option<&mut HashMap<String, V>>,
    key: K,
) {
    let Some(map) = map else {
        return;
    };
    map.clear();
    if let Some(list) = list {
        for variable in list {
            map.insert(key(&variable), variable);
        }
    }
}

impl<L: ShLibrary> ShaderTranslatorInterface for ShaderTranslator<L> {
    type Library = L;

    fn init(
        &mut self,
        shader_type: u32,
        shader_spec: ShShaderSpec,
        resources: &L::Resources,
        shader_output_language: ShShaderOutput,
        driver_bug_workarounds: &ShCompileOptions,
        gl_shader_interm_output: bool,
    ) -> bool {
        // Make sure init is called only once.
        debug_assert!(self.compiler.borrow().is_none(), "init is called once");
        debug_assert!(shader_type == GL_FRAGMENT_SHADER || shader_type == GL_VERTEX_SHADER);

        ensure_initialized(L::initialize);

        let compiler =
            L::construct_compiler(shader_type, shader_spec, shader_output_language, resources);

        self.compile_options = *driver_bug_workarounds;
        self.compile_options.object_code = true;
        self.compile_options.limit_expression_complexity = true;
        self.compile_options.limit_call_stack_depth = true;
        self.compile_options.clamp_indirect_array_bounds = true;
        self.compile_options.emulate_gl_draw_id = true;
        self.compile_options.emulate_gl_base_vertex_base_instance = true;
        self.compile_options.init_output_variables = true;

        let mut compile_options_string = String::from(
            "objectCode:\
             limitExpressionComplexity:limitCallStackDepth:clampIndirectArrayBounds:\
             emulateGLDrawID:emulateGLBaseVertexBaseInstance:initOutputVariables",
        );
        if gl_shader_interm_output {
            self.compile_options.intermediate_tree = true;
            compile_options_string.push_str(":intermediateTree");
        }

        // The options of the caller are added as well. The validating command
        // decoder, which is deprecated, is the only user of them.
        let options = &self.compile_options;
        let extra = [
            (options.init_gl_position, ":initGLPosition"),
            (options.unfold_short_circuit, ":unfoldShortCircuit"),
            (
                options.scalarize_vec_and_mat_constructor_args,
                ":scalarizeVecAndMatConstructorArgs",
            ),
            (options.regenerate_struct_names, ":regenerateStructNames"),
            (options.emulate_abs_int_function, ":emulateAbsIntFunction"),
            (
                options.rewrite_texel_fetch_offset_to_texel_fetch,
                ":rewriteTexelFetchOffsetToTexelFetch",
            ),
            (
                options.add_and_true_to_loop_condition,
                ":addAndTrueToLoopCondition",
            ),
            (
                options.emulate_isnan_float_function,
                ":emulateIsnanFloatFunction",
            ),
            (
                options.use_unused_standard_shared_blocks,
                ":useUnusedStandardSharedBlocks",
            ),
            (
                options.remove_invariant_and_centroid_for_essl3,
                ":removeInvariantAndCentroidForESSL3",
            ),
            (
                options.dont_use_loops_to_initialize_variables,
                ":dontUseLoopsToInitializeVariables",
            ),
            (
                options.remove_dynamic_indexing_of_swizzled_vector,
                ":removeDynamicIndexingOfSwizzledVector",
            ),
            (
                options.initialize_uninitialized_locals,
                ":initializeUninitializedLocals",
            ),
        ];
        for (enabled, name) in extra {
            if enabled {
                compile_options_string.push_str(name);
            }
        }

        let has_compiler = compiler.is_some();
        if let Some(compiler) = compiler.as_ref() {
            self.options_affecting_compilation = Some(Rc::new(OptionsAffectingCompilationString {
                data: format!(
                    ":CompileOptions:{}{}",
                    compile_options_string,
                    compiler.get_built_in_resources_string()
                ),
            }));
        }
        *self.compiler.borrow_mut() = compiler;
        has_compiler
    }

    fn get_string_for_options_that_would_affect_compilation(
        &self,
    ) -> Option<Rc<OptionsAffectingCompilationString>> {
        self.options_affecting_compilation.clone()
    }
}

impl<L: ShLibrary> Drop for ShaderTranslator<L> {
    /// `~ShaderTranslator()`: tells the observers, and then the compiler is
    /// destroyed when its field is dropped.
    fn drop(&mut self) {
        for observer in &self.destruction_observers {
            observer.on_destruct();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Var {
        name: String,
        mapped: String,
    }

    impl MappedVariable for Var {
        fn mapped_name(&self) -> &str {
            &self.mapped
        }
    }

    thread_local! {
        static LAST_OPTIONS: RefCell<Option<ShCompileOptions>> = const { RefCell::new(None) };
        static RESULTS_CLEARED: Cell<u32> = const { Cell::new(0) };
        static COMPILE_SUCCEEDS: Cell<bool> = const { Cell::new(true) };
        static BUILT_IN: RefCell<String> = const { RefCell::new(String::new()) };
    }

    struct FakeCompiler;

    impl ShCompiler for FakeCompiler {
        type Attribute = Var;
        type Uniform = Var;
        type Varying = Var;
        type InterfaceBlock = Var;
        type OutputVariable = Var;

        fn compile(&mut self, sources: &[&str], options: &ShCompileOptions) -> bool {
            assert_eq!(sources.len(), 1);
            LAST_OPTIONS.with(|last| *last.borrow_mut() = Some(*options));
            COMPILE_SUCCEEDS.with(Cell::get)
        }

        fn get_object_code(&self) -> String {
            "void main() {}".to_owned()
        }

        fn get_shader_version(&self) -> i32 {
            300
        }

        fn get_attributes(&self) -> Option<Vec<Var>> {
            Some(vec![
                Var {
                    name: "a".into(),
                    mapped: "a_m".into(),
                },
                Var {
                    name: "b".into(),
                    mapped: "a_m".into(),
                },
            ])
        }

        fn get_uniforms(&self) -> Option<Vec<Var>> {
            None
        }

        fn get_varyings(&self) -> Option<Vec<Var>> {
            Some(vec![Var {
                name: "v".into(),
                mapped: "v_m".into(),
            }])
        }

        fn get_interface_blocks(&self) -> Option<Vec<Var>> {
            Some(Vec::new())
        }

        fn get_output_variables(&self) -> Vec<Var> {
            vec![Var {
                name: "color".into(),
                mapped: "color".into(),
            }]
        }

        fn get_info_log(&self) -> String {
            "log".to_owned()
        }

        fn clear_results(&mut self) {
            RESULTS_CLEARED.with(|count| count.set(count.get() + 1));
        }

        fn get_built_in_resources_string(&self) -> String {
            BUILT_IN.with(|built_in| built_in.borrow().clone())
        }
    }

    /// The resources of the fake library. The built-in resources string of
    /// the compiler is the string of these resources.
    type FakeResources = String;

    struct FakeLibrary;

    impl ShLibrary for FakeLibrary {
        type Resources = FakeResources;
        type Compiler = FakeCompiler;

        fn initialize() -> bool {
            true
        }

        fn finalize() {}

        fn construct_compiler(
            _shader_type: u32,
            _shader_spec: ShShaderSpec,
            _shader_output_language: ShShaderOutput,
            resources: &FakeResources,
        ) -> Option<FakeCompiler> {
            BUILT_IN.with(|built_in| *built_in.borrow_mut() = resources.clone());
            Some(FakeCompiler)
        }
    }

    fn fake_resources() -> FakeResources {
        ":Resources".to_owned()
    }

    fn initialized() -> ShaderTranslator<FakeLibrary> {
        let mut translator = ShaderTranslator::<FakeLibrary>::new();
        assert!(translator.init(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            &fake_resources(),
            ShShaderOutput(0),
            &ShCompileOptions::default(),
            false,
        ));
        translator
    }

    #[test]
    fn output_variables_are_initialized_for_all_specs() {
        // The C++ OutputVariablesInitializedForAllSpecs test. The option is set
        // by the translator itself, so it does not depend on the library.
        for spec in [
            ShShaderSpec::Gles2,
            ShShaderSpec::Gles3,
            ShShaderSpec::WebGl,
            ShShaderSpec::WebGl2,
        ] {
            let mut translator = ShaderTranslator::<FakeLibrary>::new();
            assert!(translator.init(
                GL_FRAGMENT_SHADER,
                spec,
                &fake_resources(),
                ShShaderOutput(0),
                &ShCompileOptions::default(),
                false,
            ));
            let options = translator
                .get_string_for_options_that_would_affect_compilation()
                .expect("initialized");
            assert!(
                options.data.contains("initOutputVariables"),
                "spec={spec:?}"
            );
        }
    }

    #[test]
    fn options_string_depends_on_the_options_and_the_resources() {
        // The C++ OptionsString test. The same resources and options give the
        // same string, and each change gives a different one. As in the C++,
        // the second comparison reads translator_1 again.
        let mut translator_1 = ShaderTranslator::<FakeLibrary>::new();
        let mut translator_2 = ShaderTranslator::<FakeLibrary>::new();
        let mut translator_3 = ShaderTranslator::<FakeLibrary>::new();

        let resources = fake_resources();
        let with_init_gl_position = ShCompileOptions {
            init_gl_position: true,
            ..ShCompileOptions::default()
        };
        assert!(translator_1.init(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            &resources,
            ShShaderOutput(0),
            &ShCompileOptions::default(),
            false,
        ));
        assert!(translator_2.init(
            GL_FRAGMENT_SHADER,
            ShShaderSpec::Gles2,
            &resources,
            ShShaderOutput(0),
            &with_init_gl_position,
            false,
        ));
        // EXT_draw_buffers = 1 in the C++ resources.
        let resources_with_draw_buffers = ":Resources:EXT_draw_buffers".to_owned();
        assert!(translator_3.init(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            &resources_with_draw_buffers,
            ShShaderOutput(0),
            &ShCompileOptions::default(),
            false,
        ));

        let options = |translator: &ShaderTranslator<FakeLibrary>| {
            translator
                .get_string_for_options_that_would_affect_compilation()
                .expect("initialized")
                .data
                .clone()
        };
        let options_1 = options(&translator_1);
        let options_2 = options(&translator_1);
        let options_3 = options(&translator_2);
        let options_4 = options(&translator_3);

        assert_eq!(options_1, options_2);
        assert_ne!(options_1, options_3);
        assert_ne!(options_1, options_4);
        assert_ne!(options_3, options_4);
    }

    #[test]
    fn init_sets_the_forced_options() {
        let translator = initialized();
        let options = translator.get_compile_options();
        assert!(options.object_code);
        assert!(options.limit_expression_complexity);
        assert!(options.limit_call_stack_depth);
        assert!(options.clamp_indirect_array_bounds);
        assert!(options.emulate_gl_draw_id);
        assert!(options.emulate_gl_base_vertex_base_instance);
        assert!(options.init_output_variables);
        assert!(!options.intermediate_tree);
    }

    #[test]
    fn options_string_lists_the_options() {
        let translator = initialized();
        let string = translator
            .get_string_for_options_that_would_affect_compilation()
            .expect("initialized");
        assert_eq!(
            string.data,
            ":CompileOptions:objectCode:limitExpressionComplexity:limitCallStackDepth:\
             clampIndirectArrayBounds:emulateGLDrawID:emulateGLBaseVertexBaseInstance:\
             initOutputVariables:Resources"
        );
    }

    #[test]
    fn options_string_adds_the_caller_options_in_order() {
        let mut translator = ShaderTranslator::<FakeLibrary>::new();
        let workarounds = ShCompileOptions {
            init_gl_position: true,
            initialize_uninitialized_locals: true,
            ..ShCompileOptions::default()
        };
        assert!(translator.init(
            GL_FRAGMENT_SHADER,
            ShShaderSpec::WebGl2,
            &fake_resources(),
            ShShaderOutput(0),
            &workarounds,
            true
        ));
        let string = translator
            .get_string_for_options_that_would_affect_compilation()
            .expect("initialized");
        assert!(string.data.contains(":intermediateTree:initGLPosition:"));
        // The built-in resources string follows the options, as in the C++.
        assert!(string
            .data
            .ends_with(":initializeUninitializedLocals:Resources"));
        assert!(translator.get_compile_options().intermediate_tree);
    }

    #[test]
    fn translate_fills_the_maps_by_mapped_name() {
        let translator = initialized();
        let mut info_log = String::new();
        let mut source = String::new();
        let mut version = 0;
        let mut attributes = AttributeMap::<Var>::new();
        let mut uniforms = UniformMap::<Var>::new();
        let mut varyings = VaryingMap::<Var>::new();
        let mut blocks = InterfaceBlockMap::<Var>::new();
        let mut outputs = OutputVariableList::<Var>::new();
        let ok = translator.translate(
            "shader",
            TranslateOutputs {
                info_log: Some(&mut info_log),
                translated_source: Some(&mut source),
                shader_version: Some(&mut version),
                attrib_map: Some(&mut attributes),
                uniform_map: Some(&mut uniforms),
                varying_map: Some(&mut varyings),
                interface_block_map: Some(&mut blocks),
                output_variable_list: Some(&mut outputs),
            },
        );
        assert!(ok);
        assert_eq!(info_log, "log");
        assert_eq!(source, "void main() {}");
        assert_eq!(version, 300);
        // The second variable with the same mapped name replaces the first.
        assert_eq!(attributes.len(), 1);
        assert_eq!(attributes["a_m"].name, "b");
        // A null list from the compiler leaves the map empty.
        assert!(uniforms.is_empty());
        assert_eq!(varyings["v_m"].name, "v");
        assert!(blocks.is_empty());
        assert_eq!(outputs.len(), 1);
    }

    #[test]
    fn translate_failure_only_fills_the_info_log() {
        COMPILE_SUCCEEDS.with(|flag| flag.set(false));
        let translator = initialized();
        let mut info_log = String::new();
        let mut source = String::from("unchanged");
        let mut attributes = AttributeMap::<Var>::new();
        let ok = translator.translate(
            "bad",
            TranslateOutputs {
                info_log: Some(&mut info_log),
                translated_source: Some(&mut source),
                attrib_map: Some(&mut attributes),
                ..TranslateOutputs::default()
            },
        );
        COMPILE_SUCCEEDS.with(|flag| flag.set(true));
        assert!(!ok);
        assert_eq!(info_log, "log");
        assert_eq!(source, "unchanged");
        assert!(attributes.is_empty());
    }

    #[test]
    fn translate_clears_the_results_and_passes_the_options() {
        let translator = initialized();
        let before = RESULTS_CLEARED.with(Cell::get);
        assert!(translator.translate("s", TranslateOutputs::default()));
        assert_eq!(RESULTS_CLEARED.with(Cell::get), before + 1);
        let options = LAST_OPTIONS.with(|last| last.borrow().expect("compiled"));
        assert!(options.object_code);
    }

    #[test]
    fn a_failed_construction_is_not_initialized() {
        struct NoCompiler;
        impl ShLibrary for NoCompiler {
            type Resources = ();
            type Compiler = FakeCompiler;
            fn initialize() -> bool {
                true
            }
            fn finalize() {}
            fn construct_compiler(
                _: u32,
                _: ShShaderSpec,
                _: ShShaderOutput,
                _: &(),
            ) -> Option<FakeCompiler> {
                None
            }
        }
        let mut translator = ShaderTranslator::<NoCompiler>::new();
        assert!(!translator.init(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            &(),
            ShShaderOutput(0),
            &ShCompileOptions::default(),
            false
        ));
        assert!(translator
            .get_string_for_options_that_would_affect_compilation()
            .is_none());
    }

    #[test]
    fn destruction_observers_are_told_once_when_dropped() {
        struct Counter(Cell<u32>);
        impl DestructionObserver for Counter {
            fn on_destruct(&self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let counter = Rc::new(Counter(Cell::new(0)));
        let observer: Rc<dyn DestructionObserver> = counter.clone();
        let mut translator = initialized();
        translator.add_destruction_observer(observer.clone());
        translator.add_destruction_observer(observer.clone());
        drop(translator);
        assert_eq!(counter.0.get(), 1);
    }
}

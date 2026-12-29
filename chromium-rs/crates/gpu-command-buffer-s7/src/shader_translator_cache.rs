// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/shader_translator_cache.h` and `.cc`.
//!
//! Keeps one shader translator for each set of parameters, so that shaders with
//! the same parameters share a compiler. The translators are not kept alive by
//! the cache: a translator removes its entry when it is destroyed.
//!
//! The ANGLE types are the associated types of
//! [`gpu_command_buffer_s4::shader_translator::ShLibrary`].

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use gpu_command_buffer_s4::shader_translator::{
    DestructionObserver, ShCompileOptions, ShLibrary, ShShaderOutput, ShShaderSpec,
    ShaderTranslator, ShaderTranslatorInterface,
};
use gpu_config_s1::gpu_preferences::GpuPreferences;

/// `ShaderTranslatorCache::ShaderTranslatorInitParams`: the parameters that
/// are passed to `ShaderTranslator::Init`.
///
/// The C++ compares the bytes of the struct, so that the padding must be
/// zeroed. Here the fields are compared, so there is no padding to clear. The
/// order is by the fields in turn, which is not the order of the bytes in C++;
/// only equality is used by the cache.
#[derive(Clone, Debug)]
pub struct ShaderTranslatorInitParams<R> {
    /// `shader_type`: `GL_VERTEX_SHADER` or `GL_FRAGMENT_SHADER`.
    pub shader_type: u32,
    /// `shader_spec`.
    pub shader_spec: ShShaderSpec,
    /// `resources`: the `ShBuiltInResources` struct.
    pub resources: R,
    /// `shader_output_language`.
    pub shader_output_language: ShShaderOutput,
    /// `driver_bug_workarounds`.
    pub driver_bug_workarounds: ShCompileOptions,
}

impl<R> ShaderTranslatorInitParams<R> {
    /// `ShaderTranslatorInitParams(shader_type, shader_spec, resources,
    /// shader_output_language, driver_bug_workarounds)`.
    pub fn new(
        shader_type: u32,
        shader_spec: ShShaderSpec,
        resources: R,
        shader_output_language: ShShaderOutput,
        driver_bug_workarounds: ShCompileOptions,
    ) -> Self {
        Self {
            shader_type,
            shader_spec,
            resources,
            shader_output_language,
            driver_bug_workarounds,
        }
    }

    /// The fields in order, for comparing. `ShShaderSpec` is a fieldless enum,
    /// and the options are their flags in the order of the struct.
    fn sort_key(&self) -> (u32, u8, u32, Vec<bool>) {
        let o = &self.driver_bug_workarounds;
        let flags = vec![
            o.object_code,
            o.limit_expression_complexity,
            o.limit_call_stack_depth,
            o.clamp_indirect_array_bounds,
            o.emulate_gl_draw_id,
            o.emulate_gl_base_vertex_base_instance,
            o.init_output_variables,
            o.intermediate_tree,
            o.init_gl_position,
            o.unfold_short_circuit,
            o.scalarize_vec_and_mat_constructor_args,
            o.regenerate_struct_names,
            o.emulate_abs_int_function,
            o.rewrite_texel_fetch_offset_to_texel_fetch,
            o.add_and_true_to_loop_condition,
            o.emulate_isnan_float_function,
            o.use_unused_standard_shared_blocks,
            o.remove_invariant_and_centroid_for_essl3,
            o.dont_use_loops_to_initialize_variables,
            o.remove_dynamic_indexing_of_swizzled_vector,
            o.initialize_uninitialized_locals,
        ];
        (
            self.shader_type,
            self.shader_spec as u8,
            self.shader_output_language.0,
            flags,
        )
    }
}

impl<R> PartialEq for ShaderTranslatorInitParams<R>
where
    R: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.shader_type == other.shader_type
            && self.shader_spec == other.shader_spec
            && self.resources == other.resources
            && self.shader_output_language == other.shader_output_language
            && self.driver_bug_workarounds == other.driver_bug_workarounds
    }
}

impl<R: Eq> Eq for ShaderTranslatorInitParams<R> {}

impl<R: Ord> PartialOrd for ShaderTranslatorInitParams<R> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<R: Ord> Ord for ShaderTranslatorInitParams<R> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.sort_key()
            .cmp(&other.sort_key())
            .then_with(|| self.resources.cmp(&other.resources))
    }
}

/// The translators of the cache, by their parameters. The entries are weak, so
/// the cache does not keep a translator alive.
type Cache<L> =
    BTreeMap<ShaderTranslatorInitParams<<L as ShLibrary>::Resources>, Weak<ShaderTranslator<L>>>;

/// The destruction observer of the translators. It removes the entry of a
/// translator when it is destroyed.
struct CacheObserver<L: ShLibrary + 'static> {
    cache: Weak<RefCell<Cache<L>>>,
}

impl<L: ShLibrary + 'static> DestructionObserver for CacheObserver<L>
where
    L::Resources: Ord,
{
    /// `OnDestruct(translator)`. The translator being destroyed has no live
    /// reference, so its entry is the one with a weak reference that is dead.
    fn on_destruct(&self) {
        let Some(cache) = self.cache.upgrade() else {
            return;
        };
        // Dropping the weak references runs no code, so the borrow is safe.
        cache
            .borrow_mut()
            .retain(|_, translator| translator.strong_count() > 0);
    }
}

/// `gpu::gles2::ShaderTranslatorCache`.
pub struct ShaderTranslatorCache<L: ShLibrary + 'static>
where
    L::Resources: Clone + Ord,
{
    /// `gpu_preferences_`.
    gpu_preferences: GpuPreferences,
    /// `cache_`.
    cache: Rc<RefCell<Cache<L>>>,
    /// The observer that every translator of the cache has.
    observer: Rc<CacheObserver<L>>,
}

impl<L: ShLibrary + 'static> ShaderTranslatorCache<L>
where
    L::Resources: Clone + Ord,
{
    /// `ShaderTranslatorCache(gpu_preferences)`.
    pub fn new(gpu_preferences: GpuPreferences) -> Self {
        let cache = Rc::new(RefCell::new(BTreeMap::new()));
        let observer = Rc::new(CacheObserver {
            cache: Rc::downgrade(&cache),
        });
        Self {
            gpu_preferences,
            cache,
            observer,
        }
    }

    /// `GetTranslator(shader_type, shader_spec, resources,
    /// shader_output_language, driver_bug_workarounds)`. Returns the translator
    /// with these parameters, making one if needed. Returns `None` when
    /// initializing it fails.
    pub fn get_translator(
        &self,
        shader_type: u32,
        shader_spec: ShShaderSpec,
        resources: &L::Resources,
        shader_output_language: ShShaderOutput,
        driver_bug_workarounds: &ShCompileOptions,
    ) -> Option<Rc<ShaderTranslator<L>>> {
        let params = ShaderTranslatorInitParams::new(
            shader_type,
            shader_spec,
            resources.clone(),
            shader_output_language,
            *driver_bug_workarounds,
        );
        // The C++ returns the translator of the entry. A live entry always has
        // a translator, since a destroyed one removes its entry.
        if let Some(existing) = self.cache.borrow().get(&params).and_then(Weak::upgrade) {
            return Some(existing);
        }

        let mut translator = ShaderTranslator::<L>::new();
        if !translator.init(
            shader_type,
            shader_spec,
            resources,
            shader_output_language,
            driver_bug_workarounds,
            self.gpu_preferences.gl_shader_interm_output,
        ) {
            return None;
        }
        let observer: Rc<dyn DestructionObserver> = self.observer.clone();
        translator.add_destruction_observer(observer);
        let translator = Rc::new(translator);
        self.cache
            .borrow_mut()
            .insert(params, Rc::downgrade(&translator));
        Some(translator)
    }
}

impl<L: ShLibrary + 'static> Drop for ShaderTranslatorCache<L>
where
    L::Resources: Clone + Ord,
{
    /// `~ShaderTranslatorCache()`: the cache must be empty.
    fn drop(&mut self) {
        debug_assert!(self.cache.borrow().is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpu_command_buffer_s4::shader_translator::GL_VERTEX_SHADER;

    /// Resources of a test translator: the fields that the built-in resources
    /// have, here with two numbers.
    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Resources {
        max_draw_buffers: i32,
        max_vertex_attribs: i32,
    }

    impl Resources {
        /// `sh::InitBuiltInResources`: sets the defaults.
        fn init() -> Self {
            Self {
                max_draw_buffers: 1,
                max_vertex_attribs: 16,
            }
        }
    }

    #[test]
    fn init_param_comparable() {
        // The C++ test also checks that the padding bytes do not affect the
        // equality of the struct. Rust compares fields, so it has no padding,
        // and only equal fields are compared here.
        let a_resources = Resources::init();
        let b_resources = Resources::init();
        assert_eq!(a_resources, b_resources);

        let driver_bug_workarounds = ShCompileOptions::default();
        let a = ShaderTranslatorInitParams::new(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            a_resources,
            ShShaderOutput(0),
            driver_bug_workarounds,
        );
        let b = ShaderTranslatorInitParams::new(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            b_resources.clone(),
            ShShaderOutput(0),
            driver_bug_workarounds,
        );
        assert!(a == b);
        assert!(!(a < b || b < a));

        let c = a.clone();
        assert!(c == b);
        assert!(!(c < b || b < c));

        // Parameters that differ in one field are not equal, so that the cache
        // does not share a translator between them.
        let mut other_resources = Resources::init();
        other_resources.max_draw_buffers = 2;
        let d = ShaderTranslatorInitParams::new(
            GL_VERTEX_SHADER,
            ShShaderSpec::Gles2,
            other_resources,
            ShShaderOutput(0),
            driver_bug_workarounds,
        );
        assert_ne!(a, d);
        assert!(a < d || d < a);
    }
}

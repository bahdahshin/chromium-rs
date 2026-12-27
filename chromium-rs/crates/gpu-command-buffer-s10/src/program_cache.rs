// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/program_cache.h` and `.cc`.
//!
//! `ProgramCache` is the trait of the C++ abstract class. Its state, which the
//! C++ keeps in the base class, is [`ProgramCacheBase`], which the implementors
//! return from `base` and `base_mut`. The methods that the C++ base class
//! implements are default methods of the trait.
//!
//! The SHA-1 of the C++ `crypto::obsolete::Sha1` is the trait
//! [`ObsoletePrimitives`]. The ANGLE commit hash, which the C++ reads from
//! `angle_version_info.h`, is passed to the constructor.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hasher;
use std::rc::Rc;
use std::sync::Mutex;

use chrome_services_s2::gpu::command_buffer::service::decoder_client::DecoderClient;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::{Sha1, SHA1_SIZE};
use gpu_command_buffer_s3::gl2_types::{GLenum, GLint, GLuint};

use crate::shader_manager::{Shader, ShaderVariableTypes};

/// `ProgramCache::kHashLength`.
pub const HASH_LENGTH: usize = SHA1_SIZE;

/// `ProgramCache::Hash`.
pub type Hash = [u8; HASH_LENGTH];

/// `ProgramCache::LocationMap`: the attribute locations, by name.
pub type LocationMap = BTreeMap<Vec<u8>, GLint>;

/// `ProgramCache::CacheProgramCallback`: called with a key and a program.
pub type CacheProgramCallback = Box<dyn Fn(&[u8], &[u8]) + Send>;

/// `ProgramCache::LinkedProgramStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedProgramStatus {
    /// `LINK_UNKNOWN`.
    LinkUnknown,
    /// `LINK_SUCCEEDED`.
    LinkSucceeded,
}

/// `ProgramCache::ProgramLoadResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramLoadResult {
    /// `PROGRAM_LOAD_FAILURE`.
    Failure,
    /// `PROGRAM_LOAD_SUCCESS`.
    Success,
}

/// `ProgramCache::HashHasher`: the hash of a [`Hash`]. The C++ uses
/// `base::FastHash`, which is seeded for each process, so no value is fixed.
/// This port uses the standard library's hasher.
#[derive(Clone, Copy, Debug, Default)]
pub struct HashHasher;

impl HashHasher {
    /// `operator()(hash)`.
    pub fn hash_value(&self, hash: &Hash) -> usize {
        let mut hasher = DefaultHasher::new();
        hasher.write(hash);
        hasher.finish() as usize
    }
}

/// The state that `ProgramCache` keeps: the size limit, the link status, the
/// compiled shaders and the lock of the callback.
pub struct ProgramCacheBase {
    max_size_bytes: usize,
    link_status: HashMap<Hash, LinkedProgramStatus>,
    compiled_shaders: HashSet<Hash>,
    primitives: Rc<dyn ObsoletePrimitives>,
    angle_commit_hash: Vec<u8>,
    /// `cache_program_callback_`, guarded by `lock_`.
    cache_program_callback: Mutex<Option<CacheProgramCallback>>,
}

impl ProgramCacheBase {
    /// `ProgramCache(max_cache_size_bytes)`. `primitives` computes the SHA-1
    /// digests. `angle_commit_hash` is `angle::GetANGLECommitHash()`.
    pub fn new(
        max_cache_size_bytes: usize,
        primitives: Rc<dyn ObsoletePrimitives>,
        angle_commit_hash: Vec<u8>,
    ) -> Self {
        Self {
            max_size_bytes: max_cache_size_bytes,
            link_status: HashMap::new(),
            compiled_shaders: HashSet::new(),
            primitives,
            angle_commit_hash,
            cache_program_callback: Mutex::new(None),
        }
    }

    /// `Sha1ForProgramCache(data)`: the SHA-1 of `data`.
    fn sha1_for_program_cache(&self, data: &[u8]) -> Hash {
        Sha1::hash(self.primitives.as_ref(), data)
    }

    /// Whether a callback is installed, for the tests of the scoped use.
    pub fn has_cache_program_callback(&self) -> bool {
        self.cache_program_callback
            .lock()
            .map(|callback| callback.is_some())
            .unwrap_or(false)
    }
}

/// `ProgramCache::ScopedCacheUse`: installs the callback of a cache for the
/// time the value lives.
pub struct ScopedCacheUse<'a> {
    cache: Option<&'a ProgramCacheBase>,
}

impl<'a> ScopedCacheUse<'a> {
    /// `ScopedCacheUse(cache, callback)`. Does nothing if `cache` is `None`.
    ///
    /// # Panics
    ///
    /// Panics if the cache already has a callback, as the C++ `DCHECK` checks.
    pub fn new(cache: Option<&'a ProgramCacheBase>, callback: CacheProgramCallback) -> Self {
        if let Some(base) = cache {
            if let Ok(mut slot) = base.cache_program_callback.lock() {
                // The existing callback should be null, otherwise it would be
                // overwritten.
                debug_assert!(slot.is_none());
                *slot = Some(callback);
            }
        }
        Self { cache }
    }
}

impl Drop for ScopedCacheUse<'_> {
    fn drop(&mut self) {
        if let Some(base) = self.cache {
            if let Ok(mut slot) = base.cache_program_callback.lock() {
                // The callback is the one that the constructor installed.
                debug_assert!(slot.is_some());
                *slot = None;
            }
        }
    }
}

/// The length of the map data in a program hash: `CalculateMapSize`.
fn calculate_map_size(map: Option<&LocationMap>) -> usize {
    map.map_or(0, |map| map.keys().map(|key| 4 + key.len()).sum::<usize>())
}

/// `CalculateVaryingsSize`.
fn calculate_varyings_size(varyings: &[Vec<u8>]) -> usize {
    varyings.iter().map(|varying| 1 + varying.len()).sum()
}

/// `ProgramCache`: the cache of linked programs and compiled shaders. The
/// implementors keep the programs in their backend.
pub trait ProgramCache<T: ShaderVariableTypes> {
    /// The state of the base class.
    fn base(&self) -> &ProgramCacheBase;

    /// The state of the base class, for changing it.
    fn base_mut(&mut self) -> &mut ProgramCacheBase;

    /// `LoadLinkedProgram(program, shader_a, shader_b, ...)`.
    #[allow(clippy::too_many_arguments)]
    fn load_linked_program(
        &mut self,
        program: GLuint,
        shader_a: &Rc<std::cell::RefCell<Shader<T>>>,
        shader_b: &Rc<std::cell::RefCell<Shader<T>>>,
        bind_attrib_location_map: Option<&LocationMap>,
        transform_feedback_varyings: &[Vec<u8>],
        transform_feedback_buffer_mode: GLenum,
        client: &dyn DecoderClient,
    ) -> ProgramLoadResult;

    /// `SaveLinkedProgram(program, shader_a, shader_b, ...)`.
    #[allow(clippy::too_many_arguments)]
    fn save_linked_program(
        &mut self,
        program: GLuint,
        shader_a: &Rc<std::cell::RefCell<Shader<T>>>,
        shader_b: &Rc<std::cell::RefCell<Shader<T>>>,
        bind_attrib_location_map: Option<&LocationMap>,
        transform_feedback_varyings: &[Vec<u8>],
        transform_feedback_buffer_mode: GLenum,
        client: &dyn DecoderClient,
    );

    /// `LoadProgram(key, program)`.
    fn load_program(&mut self, key: &[u8], program: &[u8]);

    /// `Trim(limit)`: discards the excess contents, down to `limit`. Returns the
    /// number of bytes freed, as the C++ does.
    fn trim(&mut self, limit: usize) -> usize;

    /// `ClearBackend()`.
    fn clear_backend(&mut self);

    /// `max_size_bytes()`.
    fn max_size_bytes(&self) -> usize {
        self.base().max_size_bytes
    }

    /// `Clear()`.
    fn clear(&mut self) {
        self.clear_backend();
        let base = self.base_mut();
        base.link_status.clear();
        base.compiled_shaders.clear();
    }

    /// `HasSuccessfullyCompiledShader(shader_signature)`.
    fn has_successfully_compiled_shader(&self, shader_signature: &[u8]) -> bool {
        let base = self.base();
        let sha = base.sha1_for_program_cache(shader_signature);
        base.compiled_shaders.contains(&sha)
    }

    /// `GetLinkedProgramStatus(a, b, map, varyings, mode)`.
    fn get_linked_program_status(
        &self,
        shader_signature_a: &[u8],
        shader_signature_b: &[u8],
        bind_attrib_location_map: Option<&LocationMap>,
        transform_feedback_varyings: &[Vec<u8>],
        transform_feedback_buffer_mode: GLenum,
    ) -> LinkedProgramStatus {
        let base = self.base();
        let a_sha = base.sha1_for_program_cache(shader_signature_a);
        let b_sha = base.sha1_for_program_cache(shader_signature_b);
        let program_sha = self.compute_program_hash(
            &a_sha,
            &b_sha,
            bind_attrib_location_map,
            transform_feedback_varyings,
            transform_feedback_buffer_mode,
        );
        self.base()
            .link_status
            .get(&program_sha)
            .copied()
            .unwrap_or(LinkedProgramStatus::LinkUnknown)
    }

    /// `LinkedProgramCacheSuccess(a, b, map, varyings, mode)`: records that the
    /// two shaders link to a program.
    fn linked_program_cache_success(
        &mut self,
        shader_signature_a: &[u8],
        shader_signature_b: &[u8],
        bind_attrib_location_map: Option<&LocationMap>,
        transform_feedback_varyings: &[Vec<u8>],
        transform_feedback_buffer_mode: GLenum,
    ) {
        let base = self.base();
        let a_sha = base.sha1_for_program_cache(shader_signature_a);
        let b_sha = base.sha1_for_program_cache(shader_signature_b);
        let program_sha = self.compute_program_hash(
            &a_sha,
            &b_sha,
            bind_attrib_location_map,
            transform_feedback_varyings,
            transform_feedback_buffer_mode,
        );
        self.compiled_shader_cache_success(&a_sha);
        self.compiled_shader_cache_success(&b_sha);
        self.linked_program_cache_success_hash(&program_sha);
    }

    /// `LinkedProgramCacheSuccess(program_hash)`.
    fn linked_program_cache_success_hash(&mut self, program_hash: &Hash) {
        self.base_mut()
            .link_status
            .insert(*program_hash, LinkedProgramStatus::LinkSucceeded);
    }

    /// `CompiledShaderCacheSuccess(shader_hash)`.
    fn compiled_shader_cache_success(&mut self, shader_hash: &Hash) {
        self.base_mut().compiled_shaders.insert(*shader_hash);
    }

    /// `ComputeShaderHash(shader, result)`.
    fn compute_shader_hash(&self, shader: &[u8]) -> Hash {
        self.base().sha1_for_program_cache(shader)
    }

    /// `ComputeProgramHash(hashed_shader_0, hashed_shader_1, map, varyings,
    /// mode, result)`. The hash is the SHA-1 of the two shader hashes, the ANGLE
    /// commit, the location map, the varyings and the buffer mode.
    fn compute_program_hash(
        &self,
        hashed_shader_0: &Hash,
        hashed_shader_1: &Hash,
        bind_attrib_location_map: Option<&LocationMap>,
        transform_feedback_varyings: &[Vec<u8>],
        transform_feedback_buffer_mode: GLenum,
    ) -> Hash {
        let base = self.base();
        let map_size = calculate_map_size(bind_attrib_location_map);
        let var_size = calculate_varyings_size(transform_feedback_varyings);
        let total_size = hashed_shader_0.len()
            + hashed_shader_1.len()
            + base.angle_commit_hash.len()
            + map_size
            + var_size
            + std::mem::size_of::<GLenum>();
        let mut buffer = Vec::with_capacity(total_size);
        buffer.extend_from_slice(hashed_shader_0);
        buffer.extend_from_slice(hashed_shader_1);
        buffer.extend_from_slice(&base.angle_commit_hash);
        if let Some(map) = bind_attrib_location_map {
            // Copy the map.
            for (name, location) in map {
                buffer.extend_from_slice(name);
                buffer.extend_from_slice(&location.to_be_bytes());
            }
        }
        // Copy the transform feedback varyings.
        for varying in transform_feedback_varyings {
            buffer.extend_from_slice(varying);
            buffer.push(b' ');
        }
        buffer.extend_from_slice(&transform_feedback_buffer_mode.to_ne_bytes());
        debug_assert_eq!(buffer.len(), total_size);
        base.sha1_for_program_cache(&buffer)
    }

    /// `Evict(program_hash, shader_0_hash, shader_1_hash)`.
    fn evict(&mut self, program_hash: &Hash, shader_0_hash: &Hash, shader_1_hash: &Hash) {
        let base = self.base_mut();
        base.link_status.remove(program_hash);
        base.compiled_shaders.remove(shader_0_hash);
        base.compiled_shaders.remove(shader_1_hash);
    }
}

#[cfg(test)]
mod tests;

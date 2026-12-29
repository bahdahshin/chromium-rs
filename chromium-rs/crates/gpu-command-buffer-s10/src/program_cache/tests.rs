// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/program_cache_unittest.cc`.
//!
//! The SHA-1 is the reference implementation of `crypto-s1`, which computes
//! real digests, as the C++ tests do with the real `crypto::obsolete::Sha1`.

use std::cell::RefCell;
use std::rc::Rc;

use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, hmac, Alg};
use gpu_command_buffer_s3::gl2_types::GLenum;

use super::{
    Hash, LinkedProgramStatus, LocationMap, ProgramCache, ProgramCacheBase, ProgramLoadResult,
    ScopedCacheUse,
};
use crate::shader_manager::{Shader, ShaderVariable, ShaderVariableTypes};
use chrome_services_s2::gpu::command_buffer::service::decoder_client::DecoderClient;
use gpu_command_buffer_s4::shader_translator::MappedVariable;

const GL_NONE: GLenum = 0;
const GL_INTERLEAVED_ATTRIBS: GLenum = 0x8C8C;
const GL_SEPARATE_ATTRIBS: GLenum = 0x8C8D;

/// A SHA-1 state that computes its digest with the reference implementation of
/// `crypto-s1` when it finishes.
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        Alg::Sha1.digest_len()
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 {
            data: self.data.clone(),
        })
    }
}

/// An HMAC-SHA1 state from the reference implementation.
struct ReferenceHmacSha1 {
    key: Vec<u8>,
    data: Vec<u8>,
}

impl HmacState for ReferenceHmacSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        hmac(Alg::Sha1, &self.key, &self.data)
    }
}

/// The SHA-1 and HMAC of the tests, from the reference implementation.
struct ReferenceObsoletePrimitives;

impl ObsoletePrimitives for ReferenceObsoletePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("the program cache tests do not use MD5");
    }

    fn hmac_sha1_start(&self, key: &[u8]) -> Box<dyn HmacState> {
        Box::new(ReferenceHmacSha1 {
            key: key.to_vec(),
            data: Vec::new(),
        })
    }
}

/// The variables of the tests: the cache never reads them.
#[derive(Clone)]
struct NoVariable;

impl MappedVariable for NoVariable {
    fn mapped_name(&self) -> &str {
        ""
    }
}

impl ShaderVariable for NoVariable {
    fn original_name(&self) -> &str {
        ""
    }
}

struct NoVariables;

impl ShaderVariableTypes for NoVariables {
    type Attribute = NoVariable;
    type Uniform = NoVariable;
    type Varying = NoVariable;
    type InterfaceBlock = NoVariable;
    type OutputVariable = NoVariable;
}

/// `NoBackendProgramCache`: a cache whose backend keeps nothing.
struct NoBackendProgramCache {
    base: ProgramCacheBase,
}

impl NoBackendProgramCache {
    fn new() -> Self {
        Self {
            base: ProgramCacheBase::new(0, Rc::new(ReferenceObsoletePrimitives), b"angle".to_vec()),
        }
    }

    /// `SaySuccessfullyCached`: records the link of the two shaders.
    fn say_successfully_cached(
        &mut self,
        shader1: &[u8],
        shader2: &[u8],
        attrib_map: Option<&LocationMap>,
        varyings: &[Vec<u8>],
        buffer_mode: GLenum,
    ) {
        self.linked_program_cache_success(shader1, shader2, attrib_map, varyings, buffer_mode);
    }
}

impl ProgramCache<NoVariables> for NoBackendProgramCache {
    fn base(&self) -> &ProgramCacheBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut ProgramCacheBase {
        &mut self.base
    }

    fn load_linked_program(
        &mut self,
        _program: u32,
        _shader_a: &Rc<RefCell<Shader<NoVariables>>>,
        _shader_b: &Rc<RefCell<Shader<NoVariables>>>,
        _bind_attrib_location_map: Option<&LocationMap>,
        _transform_feedback_varyings: &[Vec<u8>],
        _transform_feedback_buffer_mode: GLenum,
        _client: &dyn DecoderClient,
    ) -> ProgramLoadResult {
        ProgramLoadResult::Success
    }

    fn save_linked_program(
        &mut self,
        _program: u32,
        _shader_a: &Rc<RefCell<Shader<NoVariables>>>,
        _shader_b: &Rc<RefCell<Shader<NoVariables>>>,
        _bind_attrib_location_map: Option<&LocationMap>,
        _transform_feedback_varyings: &[Vec<u8>],
        _transform_feedback_buffer_mode: GLenum,
        _client: &dyn DecoderClient,
    ) {
    }

    fn load_program(&mut self, _key: &[u8], _program: &[u8]) {}

    fn trim(&mut self, _limit: usize) -> usize {
        0
    }

    fn clear_backend(&mut self) {}
}

/// `ProgramCacheTest`: the fixture, with the varyings of the tests.
struct ProgramCacheTest {
    cache: NoBackendProgramCache,
    varyings: Vec<Vec<u8>>,
}

impl ProgramCacheTest {
    fn new() -> Self {
        Self {
            cache: NoBackendProgramCache::new(),
            varyings: Vec::new(),
        }
    }

    fn status(&self, shader_a: &[u8], shader_b: &[u8], mode: GLenum) -> LinkedProgramStatus {
        self.cache
            .get_linked_program_status(shader_a, shader_b, None, &self.varyings, mode)
    }
}

const SHADER1: &[u8] = b"abcd1234";
const SHADER2: &[u8] = b"abcda sda b1~#4 bbbbb1234";
const SHADER3: &[u8] = b"asbjbbjj239a";

#[test]
fn link_status_save() {
    let mut test = ProgramCacheTest::new();
    let mut shader_a = SHADER1.to_vec();
    let mut shader_b = SHADER2.to_vec();
    assert_eq!(
        test.status(&shader_a, &shader_b, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
    test.cache
        .say_successfully_cached(&shader_a, &shader_b, None, &test.varyings, GL_NONE);
    shader_a.clear();
    shader_b.clear();
    // The cache keeps its own copy of the link, not the strings.
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_NONE),
        LinkedProgramStatus::LinkSucceeded
    );
}

#[test]
fn link_unknown_on_fragment_source_change() {
    let mut test = ProgramCacheTest::new();
    test.cache
        .say_successfully_cached(SHADER1, SHADER2, None, &test.varyings, GL_NONE);
    assert_eq!(
        test.status(SHADER1, b"different!", GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
}

#[test]
fn link_unknown_on_vertex_source_change() {
    let mut test = ProgramCacheTest::new();
    test.cache
        .say_successfully_cached(SHADER1, SHADER2, None, &test.varyings, GL_NONE);
    assert_eq!(
        test.status(b"different!", SHADER2, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
}

#[test]
fn status_eviction() {
    let mut test = ProgramCacheTest::new();
    test.cache
        .say_successfully_cached(SHADER1, SHADER2, None, &test.varyings, GL_NONE);
    let a_sha = test.cache.compute_shader_hash(SHADER1);
    let b_sha = test.cache.compute_shader_hash(SHADER2);
    let program_sha =
        test.cache
            .compute_program_hash(&a_sha, &b_sha, None, &test.varyings, GL_NONE);
    test.cache.evict(&program_sha, &a_sha, &b_sha);
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
}

#[test]
fn eviction_with_reused_shader() {
    let mut test = ProgramCacheTest::new();
    test.cache
        .say_successfully_cached(SHADER1, SHADER2, None, &test.varyings, GL_NONE);
    test.cache
        .say_successfully_cached(SHADER1, SHADER3, None, &test.varyings, GL_NONE);
    let a_sha = test.cache.compute_shader_hash(SHADER1);
    let b_sha = test.cache.compute_shader_hash(SHADER2);
    let c_sha = test.cache.compute_shader_hash(SHADER3);
    let program_sha =
        test.cache
            .compute_program_hash(&a_sha, &b_sha, None, &test.varyings, GL_NONE);
    test.cache.evict(&program_sha, &a_sha, &b_sha);
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
    // The second link still holds, since its shader was not evicted.
    assert_eq!(
        test.status(SHADER1, SHADER3, GL_NONE),
        LinkedProgramStatus::LinkSucceeded
    );
    let program_sha =
        test.cache
            .compute_program_hash(&a_sha, &c_sha, None, &test.varyings, GL_NONE);
    test.cache.evict(&program_sha, &a_sha, &c_sha);
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
    assert_eq!(
        test.status(SHADER1, SHADER3, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
}

#[test]
fn status_clear() {
    let mut test = ProgramCacheTest::new();
    test.cache
        .say_successfully_cached(SHADER1, SHADER2, None, &test.varyings, GL_NONE);
    test.cache
        .say_successfully_cached(SHADER1, SHADER3, None, &test.varyings, GL_NONE);
    test.cache.clear();
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
    assert_eq!(
        test.status(SHADER1, SHADER3, GL_NONE),
        LinkedProgramStatus::LinkUnknown
    );
}

#[test]
fn link_unknown_on_transform_feedback_change() {
    let mut test = ProgramCacheTest::new();
    test.varyings.push(b"a".to_vec());
    test.cache.say_successfully_cached(
        SHADER1,
        SHADER2,
        None,
        &test.varyings,
        GL_INTERLEAVED_ATTRIBS,
    );
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_SEPARATE_ATTRIBS),
        LinkedProgramStatus::LinkUnknown
    );
    test.varyings.push(b"b".to_vec());
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_INTERLEAVED_ATTRIBS),
        LinkedProgramStatus::LinkUnknown
    );
}

#[test]
fn shader_compile_status() {
    let mut test = ProgramCacheTest::new();
    assert!(!test.cache.has_successfully_compiled_shader(SHADER1));
    assert!(!test.cache.has_successfully_compiled_shader(SHADER2));
    test.cache
        .say_successfully_cached(SHADER1, SHADER2, None, &test.varyings, GL_NONE);
    // The link was recorded, and so were the two shaders.
    assert_eq!(
        test.status(SHADER1, SHADER2, GL_NONE),
        LinkedProgramStatus::LinkSucceeded
    );
    assert!(test.cache.has_successfully_compiled_shader(SHADER1));
    assert!(test.cache.has_successfully_compiled_shader(SHADER2));
}

#[test]
fn scoped_cache_use_with_null_cache() {
    let _scoped = ScopedCacheUse::new(None, Box::new(|_, _| {}));
}

#[test]
fn scoped_cache_use_installs_and_removes_the_callback() {
    let cache = NoBackendProgramCache::new();
    assert!(!cache.base().has_cache_program_callback());
    {
        let _scoped = ScopedCacheUse::new(Some(cache.base()), Box::new(|_, _| {}));
        assert!(cache.base().has_cache_program_callback());
    }
    assert!(!cache.base().has_cache_program_callback());
}

#[test]
fn program_hash_depends_on_the_map_and_the_buffer_mode() {
    let cache = NoBackendProgramCache::new();
    let a_sha = cache.compute_shader_hash(SHADER1);
    let b_sha = cache.compute_shader_hash(SHADER2);
    let mut map = LocationMap::new();
    map.insert(b"pos".to_vec(), 2);
    let with_map = cache.compute_program_hash(&a_sha, &b_sha, Some(&map), &[], GL_NONE);
    let without_map = cache.compute_program_hash(&a_sha, &b_sha, None, &[], GL_NONE);
    let other_mode: Hash =
        cache.compute_program_hash(&a_sha, &b_sha, None, &[], GL_SEPARATE_ATTRIBS);
    assert_ne!(with_map, without_map);
    assert_ne!(without_map, other_mode);
}

#[test]
fn shader_hash_is_sha1() {
    // The SHA-1 of "abc", from the test vectors of FIPS 180-1.
    let cache = NoBackendProgramCache::new();
    let expected: Hash = [
        0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50, 0xc2,
        0x6c, 0x9c, 0xd0, 0xd8, 0x9d,
    ];
    assert_eq!(cache.compute_shader_hash(b"abc"), expected);
}

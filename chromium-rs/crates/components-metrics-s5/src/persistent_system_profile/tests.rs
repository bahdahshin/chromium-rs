// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `persistent_system_profile.cc`.
//!
//! The C++ tests use `base::LocalPersistentMemoryAllocator`, which is in no
//! slice. [`LocalAllocator`] is the fake that stands in for it: a block
//! allocator in one byte buffer that follows the rules of the C++ allocator,
//! listed in [`crate::persistent_memory_allocator`]. Its blocks have the
//! 16-byte header of the C++ allocator, so the offsets of the references match.
//! The hashes of the field trial names are SHA-1 from the reference
//! implementation of `crypto-s1`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_proto::third_party::metrics_proto::system_profile::{
    SystemProfileProto, SystemProfileProto_FieldTrial, SystemProfileProto_Hardware_Graphics,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use super::{PersistentSystemProfile, RecordType};
use crate::persistent_memory_allocator::{
    PersistentMemoryAllocator, Reference, ALLOC_ALIGNMENT, TYPE_ID_ANY,
};

// The type ID of a system profile segment, as the C++ test writes it.
const TYPE_ID_SYSTEM_PROFILE: u32 = 0x330A_7150;
const SIZE_ANY: usize = 1;
const BLOCK_HEADER_SIZE: usize = 16;
const FIRST_BLOCK_OFFSET: usize = 64;

struct Block {
    type_id: u32,
    /// The usable size, which is a multiple of the alignment unless corrupted.
    size: usize,
}

struct Inner {
    memory: Vec<u8>,
    next_free: usize,
    blocks: BTreeMap<Reference, Block>,
    /// The iterable blocks, in the order they were made iterable.
    iterable: Vec<Reference>,
}

/// The fake of `base::LocalPersistentMemoryAllocator`.
pub(super) struct LocalAllocator {
    inner: RefCell<Inner>,
}

impl LocalAllocator {
    /// `LocalPersistentMemoryAllocator(size, 0, "")`.
    pub(super) fn new(size: usize) -> Self {
        Self {
            inner: RefCell::new(Inner {
                memory: vec![0; size],
                next_free: FIRST_BLOCK_OFFSET,
                blocks: BTreeMap::new(),
                iterable: Vec::new(),
            }),
        }
    }

    /// The test hook that the C++ test does by writing into the block header.
    pub(super) fn corrupt_block_size(&self, reference: Reference, size: usize) {
        if let Some(block) = self.inner.borrow_mut().blocks.get_mut(&reference) {
            block.size = size;
        }
    }
}

/// A block is valid when it exists and its size is a multiple of the alignment,
/// as the C++ allocator checks.
fn valid_block(inner: &Inner, reference: Reference) -> Option<&Block> {
    let block = inner.blocks.get(&reference)?;
    (block.size % ALLOC_ALIGNMENT == 0).then_some(block)
}

/// The memory position of `offset` in a block, when the `len` bytes are inside
/// the block.
fn block_range(inner: &Inner, reference: Reference, offset: usize, len: usize) -> Option<usize> {
    let block = valid_block(inner, reference)?;
    let end = offset.checked_add(len)?;
    if end > block.size {
        return None;
    }
    let start = reference as usize + BLOCK_HEADER_SIZE + offset;
    (start + len <= inner.memory.len()).then_some(start)
}

impl PersistentMemoryAllocator for LocalAllocator {
    fn allocate(&self, size: usize, type_id: u32) -> Option<(Reference, usize)> {
        let mut inner = self.inner.borrow_mut();
        let usable = size.next_multiple_of(ALLOC_ALIGNMENT);
        let total = BLOCK_HEADER_SIZE + usable;
        if inner.next_free + total > inner.memory.len() {
            return None;
        }
        let reference = inner.next_free as Reference;
        inner.next_free += total;
        inner.blocks.insert(
            reference,
            Block {
                type_id,
                size: usable,
            },
        );
        Some((reference, usable))
    }

    fn make_iterable(&self, reference: Reference) {
        let mut inner = self.inner.borrow_mut();
        if inner.blocks.contains_key(&reference) && !inner.iterable.contains(&reference) {
            inner.iterable.push(reference);
        }
    }

    fn change_type(&self, reference: Reference, to_type: u32, from_type: u32, clear: bool) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(block) = inner.blocks.get_mut(&reference) else {
            return false;
        };
        if block.type_id != from_type {
            return false;
        }
        block.type_id = to_type;
        let size = block.size;
        if clear {
            let start = reference as usize + BLOCK_HEADER_SIZE;
            if let Some(data) = inner.memory.get_mut(start..start + size) {
                data.fill(0);
            }
        }
        true
    }

    fn get_type(&self, reference: Reference) -> u32 {
        self.inner
            .borrow()
            .blocks
            .get(&reference)
            .map_or(0, |block| block.type_id)
    }

    fn next_iterable(
        &self,
        after: Reference,
        type_match: Option<u32>,
    ) -> Option<(Reference, u32, usize)> {
        let inner = self.inner.borrow();
        let start = if after == 0 {
            0
        } else {
            inner.iterable.iter().position(|&r| r == after)? + 1
        };
        for &reference in inner.iterable.iter().skip(start) {
            // An invalid block stops the iteration, as the C++ iterator does.
            let block = valid_block(&inner, reference)?;
            if type_match.is_none_or(|t| t == block.type_id) {
                return Some((reference, block.type_id, block.size));
            }
        }
        None
    }

    fn block_size(
        &self,
        reference: Reference,
        type_id: Option<u32>,
        min_bytes: usize,
    ) -> Option<usize> {
        let inner = self.inner.borrow();
        let block = valid_block(&inner, reference)?;
        if let Some(type_id) = type_id {
            if type_id != TYPE_ID_ANY && block.type_id != type_id {
                return None;
            }
        }
        (block.size >= min_bytes).then_some(block.size)
    }

    fn read_bytes(&self, reference: Reference, offset: usize, len: usize) -> Option<Vec<u8>> {
        let inner = self.inner.borrow();
        let start = block_range(&inner, reference, offset, len)?;
        Some(inner.memory[start..start + len].to_vec())
    }

    fn write_bytes(&self, reference: Reference, offset: usize, data: &[u8]) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Some(start) = block_range(&inner, reference, offset, data.len()) else {
            return false;
        };
        inner.memory[start..start + data.len()].copy_from_slice(data);
        true
    }

    fn load_u32(&self, reference: Reference, offset: usize) -> Option<u32> {
        let bytes = self.read_bytes(reference, offset, 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn store_u32(&self, reference: Reference, offset: usize, value: u32) -> bool {
        self.write_bytes(reference, offset, &value.to_le_bytes())
    }
}

/// `crypto_obsolete_s1::primitives::ObsoletePrimitives` for the tests, with the
/// SHA-1 of the reference implementation. MD5 and HMAC are not used by these
/// tests.
struct TestPrimitives;

/// A SHA-1 that collects its input and hashes it when it finishes.
#[derive(Clone, Default)]
struct Sha1State(Vec<u8>);

impl HashState for Sha1State {
    fn update(&mut self, data: &[u8]) {
        self.0.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.0)
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl ObsoletePrimitives for TestPrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(Sha1State::default())
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by the system profile tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC-SHA1 is not used by the system profile tests")
    }
}

/// `variations::HashName(name)`: the trial and group names of the profile are
/// hashed with this.
fn hash_name(name: &str) -> u32 {
    components_variations_s1::hashing::hash_name(&TestPrimitives, name)
}

/// `HashName(name)` for a group name. The C++ hash is the same for both.
fn hash_group(name: &str) -> u32 {
    components_variations_s1::hashing::hash_name(&TestPrimitives, name)
}

/// The C++ fixture: an allocator of `size` bytes, registered with a new profile.
struct Fixture {
    allocator: Rc<LocalAllocator>,
    profile: PersistentSystemProfile,
}

impl Fixture {
    fn new() -> Self {
        Self::with_size(1 << 20)
    }

    fn with_size(size: usize) -> Self {
        let allocator = Rc::new(LocalAllocator::new(size));
        let mut profile = PersistentSystemProfile::new();
        profile.register_persistent_allocator(allocator.clone());
        Self { allocator, profile }
    }

    /// `GetSystemProfile(*memory_allocator(), &proto)`.
    fn fetch(&self) -> Option<SystemProfileProto> {
        let mut fetched = SystemProfileProto::default();
        PersistentSystemProfile::get_system_profile(
            self.allocator.as_ref(),
            Some(&mut fetched),
            &TestPrimitives,
        )
        .then_some(fetched)
    }

    /// The `GetSystemProfile` of another allocator.
    fn fetch_from(allocator: &LocalAllocator) -> Option<SystemProfileProto> {
        let mut fetched = SystemProfileProto::default();
        PersistentSystemProfile::get_system_profile(allocator, Some(&mut fetched), &TestPrimitives)
            .then_some(fetched)
    }
}

fn trial(name_id: u32, group_id: u32) -> SystemProfileProto_FieldTrial {
    SystemProfileProto_FieldTrial {
        name_id: Some(name_id),
        group_id: Some(group_id),
        ..Default::default()
    }
}

fn gpu_with_gl_vendor(vendor: &str) -> SystemProfileProto_Hardware_Graphics {
    SystemProfileProto_Hardware_Graphics {
        gl_vendor: Some(vendor.to_string()),
        ..Default::default()
    }
}

/// The C++ `RecordAllocator` reader that the fixture keeps.
fn reader() -> super::RecordAllocator {
    super::RecordAllocator::new_for_reading()
}

#[test]
fn create() {
    let fixture = Fixture::new();
    let first = fixture.allocator.next_iterable(0, None);
    let Some((_reference, record_type, _size)) = first else {
        panic!("the registration must allocate a segment");
    };
    assert_ne!(0, record_type);
}

#[test]
fn record_splitting() {
    let mut fixture = Fixture::new();
    // The C++ test uses random bytes. These bytes have the same length and
    // include every value, which is what the splitting depends on.
    let buffer: Vec<u8> = (0..(100u32 << 10))
        .map(|i| (i * 37 + i / 251) as u8)
        .collect();

    let alloc = fixture.allocator.clone();
    fixture.profile.allocators[0].write(RecordType(42), &buffer);

    let mut records = reader();
    let mut record_type = RecordType(0);
    let mut record = Vec::new();
    assert!(records.read(alloc.as_ref(), &mut record_type, &mut record));
    assert_eq!(RecordType(42), record_type);
    assert_eq!(buffer, record);
}

#[test]
fn profile_storage() {
    let mut fixture = Fixture::new();
    let mut proto1 = SystemProfileProto::default();
    proto1.field_trial.push(trial(123, 456));

    fixture.profile.set_system_profile(&proto1, false);

    assert!(PersistentSystemProfile::has_system_profile(
        fixture.allocator.as_ref()
    ));
    let proto2 = fixture.fetch().expect("a profile");
    assert_eq!(1, proto2.field_trial.len());
    assert_eq!(123, proto2.field_trial[0].name_id());
    assert_eq!(456, proto2.field_trial[0].group_id());

    // The profile can be overwritten by another incomplete profile.
    proto1.field_trial.push(trial(34, 50));
    fixture.profile.set_system_profile(&proto1, false);

    let proto2 = fixture.fetch().expect("a profile");
    assert_eq!(2, proto2.field_trial.len());
    assert_eq!(123, proto2.field_trial[0].name_id());
    assert_eq!(456, proto2.field_trial[0].group_id());
    assert_eq!(34, proto2.field_trial[1].name_id());
    assert_eq!(50, proto2.field_trial[1].group_id());

    // The profile can be overwritten by a complete profile.
    proto1.field_trial.push(trial(78, 90));
    fixture.profile.set_system_profile(&proto1, true);

    let proto2 = fixture.fetch().expect("a profile");
    assert_eq!(3, proto2.field_trial.len());
    assert_eq!(123, proto2.field_trial[0].name_id());
    assert_eq!(456, proto2.field_trial[0].group_id());
    assert_eq!(34, proto2.field_trial[1].name_id());
    assert_eq!(50, proto2.field_trial[1].group_id());
    assert_eq!(78, proto2.field_trial[2].name_id());
    assert_eq!(90, proto2.field_trial[2].group_id());

    // The profile is not overwritten by a new incomplete profile.
    proto1.field_trial.push(trial(0xC0DE, 0xFEED));
    fixture.profile.set_system_profile(&proto1, false);

    let proto2 = fixture.fetch().expect("a profile");
    assert_eq!(3, proto2.field_trial.len());
    assert_eq!(123, proto2.field_trial[0].name_id());
    assert_eq!(456, proto2.field_trial[0].group_id());
    assert_eq!(34, proto2.field_trial[1].name_id());
    assert_eq!(50, proto2.field_trial[1].group_id());
    assert_eq!(78, proto2.field_trial[2].name_id());
    assert_eq!(90, proto2.field_trial[2].group_id());
}

#[test]
fn recover_profile_before_first_log_closes() {
    let mut fixture = Fixture::new();
    let mut startup_profile = SystemProfileProto::default();
    startup_profile
        .hardware
        .get_or_insert_with(Default::default)
        .cpu_architecture = Some("x86_64".to_string());
    fixture.profile.set_system_profile(&startup_profile, false);

    let recovered = fixture.fetch().expect("a profile");
    assert!(!recovered.hardware().has_gpu());

    let discovered_gpu = SystemProfileProto_Hardware_Graphics {
        vendor_id: Some(0x8086),
        gl_vendor: Some("Google Inc. (Intel)".to_string()),
        gl_renderer: Some("ANGLE (Intel)".to_string()),
        ..Default::default()
    };
    fixture.profile.record_gpu_info(&discovered_gpu);

    let recovered = fixture.fetch().expect("a profile");
    assert_eq!(
        "Google Inc. (Intel)",
        recovered.hardware().gpu().gl_vendor()
    );
    assert_eq!("ANGLE (Intel)", recovered.hardware().gpu().gl_renderer());
    assert_eq!(0x8086, recovered.hardware().gpu().vendor_id());
    assert_eq!("x86_64", recovered.hardware().cpu_architecture());
}

#[test]
fn gpu_info_survives_incomplete_profile_rewrite() {
    let mut fixture = Fixture::new();
    let mut startup_profile = SystemProfileProto::default();
    startup_profile
        .hardware
        .get_or_insert_with(Default::default)
        .cpu_architecture = Some("x86_64".to_string());
    fixture.profile.set_system_profile(&startup_profile, false);

    fixture
        .profile
        .record_gpu_info(&gpu_with_gl_vendor("Google Inc. (Intel)"));
    fixture.profile.set_system_profile(&startup_profile, false);

    let recovered = fixture.fetch().expect("a profile");
    assert_eq!(
        "Google Inc. (Intel)",
        recovered.hardware().gpu().gl_vendor()
    );

    startup_profile
        .hardware
        .get_or_insert_with(Default::default)
        .gpu = Some(gpu_with_gl_vendor("Google Inc. (NVIDIA)"));
    fixture.profile.set_system_profile(&startup_profile, true);
    let recovered = fixture.fetch().expect("a profile");
    assert_eq!(
        "Google Inc. (NVIDIA)",
        recovered.hardware().gpu().gl_vendor()
    );

    // A complete profile without GPU info also clears the cached update, so that
    // a registered allocator does not get stale GPU info on an incomplete write.
    startup_profile
        .hardware
        .get_or_insert_with(Default::default)
        .gpu = None;
    fixture.profile.set_system_profile(&startup_profile, true);
    let recovered = fixture.fetch().expect("a profile");
    assert!(!recovered.hardware().has_gpu());

    let second_allocator = Rc::new(LocalAllocator::new(64 << 10));
    fixture
        .profile
        .register_persistent_allocator(second_allocator.clone());
    fixture.profile.set_system_profile(&startup_profile, false);
    let recovered = Fixture::fetch_from(second_allocator.as_ref()).expect("a profile");
    assert!(!recovered.hardware().has_gpu());
    fixture
        .profile
        .deregister_persistent_allocator(second_allocator.as_ref());
}

#[test]
fn clears_gpu_info_when_last_allocator_deregistered() {
    let mut fixture = Fixture::new();
    let mut startup_profile = SystemProfileProto::default();
    startup_profile
        .hardware
        .get_or_insert_with(Default::default)
        .cpu_architecture = Some("x86_64".to_string());
    fixture.profile.set_system_profile(&startup_profile, false);

    let discovered_gpu = gpu_with_gl_vendor("Google Inc. (Intel)");
    fixture.profile.record_gpu_info(&discovered_gpu);

    let allocator = fixture.allocator.clone();
    fixture
        .profile
        .deregister_persistent_allocator(allocator.as_ref());
    // Calling RecordGpuInfo() while no allocator is registered does not cache
    // the GPU info for later registrations.
    fixture.profile.record_gpu_info(&discovered_gpu);
    fixture
        .profile
        .register_persistent_allocator(allocator.clone());
    fixture.profile.set_system_profile(&startup_profile, false);

    let recovered = fixture.fetch().expect("a profile");
    assert!(!recovered.hardware().has_gpu());

    // The same GPU info is accepted again for the new registration.
    fixture.profile.record_gpu_info(&discovered_gpu);
    let recovered = fixture.fetch().expect("a profile");
    assert_eq!(
        discovered_gpu.gl_vendor(),
        recovered.hardware().gpu().gl_vendor()
    );
}

#[test]
fn profile_extensions() {
    let mut fixture = Fixture::new();
    fixture.profile.add_field_trial(b"sna", b"foo");

    // A trial record without a profile is not a profile.
    assert!(fixture.fetch().is_none());

    let mut proto = SystemProfileProto::default();
    proto.field_trial.push(trial(123, 456));

    // The profile starts fresh. In practice, the trials are updated in later
    // profiles.
    fixture.profile.set_system_profile(&proto, false);
    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(1, fetched.field_trial.len());
    assert_eq!(123, fetched.field_trial[0].name_id());
    assert_eq!(456, fetched.field_trial[0].group_id());

    fixture.profile.add_field_trial(b"foo", b"bar");
    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(2, fetched.field_trial.len());
    assert_eq!(123, fetched.field_trial[0].name_id());
    assert_eq!(456, fetched.field_trial[0].group_id());
    assert_eq!(hash_name("foo"), fetched.field_trial[1].name_id());
    assert_eq!(hash_group("bar"), fetched.field_trial[1].group_id());
}

#[test]
fn overwrite_field_trials_in_profile() {
    let mut fixture = Fixture::new();
    // Set the system profile with the field trial.
    let mut proto = SystemProfileProto::default();
    proto.field_trial.push(trial(hash_name("foo"), 456));
    fixture.profile.set_system_profile(&proto, false);

    // Overwrite the same trial with a different group.
    fixture.profile.add_field_trial(b"foo", b"bar");

    // The fetched profile has the latest group.
    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(1, fetched.field_trial.len());
    assert_eq!(hash_name("foo"), fetched.field_trial[0].name_id());
    assert_eq!(hash_group("bar"), fetched.field_trial[0].group_id());
}

#[test]
fn overwrite_field_trials() {
    let mut fixture = Fixture::new();
    // Set up a non-empty system profile.
    let proto = SystemProfileProto {
        client_uuid: Some("id".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto, false);

    // Set the trial and overwrite it with a different group.
    fixture.profile.add_field_trial(b"foo", b"bar");
    fixture.profile.add_field_trial(b"foo", b"bar2");

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(1, fetched.field_trial.len());
    assert_eq!(hash_name("foo"), fetched.field_trial[0].name_id());
    assert_eq!(hash_group("bar2"), fetched.field_trial[0].group_id());
}

#[test]
fn delete_field_trials() {
    let mut fixture = Fixture::new();
    // Set up a non-empty system profile.
    let proto = SystemProfileProto {
        client_uuid: Some("id".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto, false);

    // Set and delete the trial.
    fixture.profile.add_field_trial(b"foo", b"bar");
    fixture.profile.remove_field_trial(b"foo");

    // The deleted trial is not in the fetched profile.
    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(0, fetched.field_trial.len());

    // A trial that is set again has the latest group.
    fixture.profile.add_field_trial(b"foo", b"bar2");
    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(1, fetched.field_trial.len());
    assert_eq!(hash_name("foo"), fetched.field_trial[0].name_id());
    assert_eq!(hash_group("bar2"), fetched.field_trial[0].group_id());
}

/// The first four bytes of the SHA-1 of `bytes`, as a little-endian integer,
/// from the reference implementation of `crypto-s1`.
fn reference_hash(bytes: &[u8]) -> u32 {
    let digest = digest(Alg::Sha1, bytes);
    u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]])
}

#[test]
fn field_trial_names_are_hashed_as_bytes() {
    let mut fixture = Fixture::new();
    let proto = SystemProfileProto {
        client_uuid: Some("id".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto, false);

    // Names that are not UTF-8 are hashed as bytes, as the C++ does.
    let trial_name: &[u8] = b"\xffname";
    let group_name: &[u8] = b"\x80group";
    fixture.profile.add_field_trial(trial_name, group_name);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(1, fetched.field_trial.len());
    assert_eq!(reference_hash(trial_name), fetched.field_trial[0].name_id());
    assert_eq!(
        reference_hash(group_name),
        fetched.field_trial[0].group_id()
    );
}

#[test]
fn corrupt_unaligned_segment_size() {
    let allocator = Rc::new(LocalAllocator::new(64 << 10));
    let (reference, _size) = allocator
        .allocate(32, TYPE_ID_SYSTEM_PROFILE)
        .expect("an allocation");
    allocator.make_iterable(reference);
    // Corrupt the block size to 21 bytes: a 16-byte header and 5 bytes of data.
    // That is not a multiple of the alignment.
    allocator.corrupt_block_size(reference, 21);

    let mut profile = PersistentSystemProfile::new();
    profile.register_persistent_allocator(allocator.clone());

    let proto = SystemProfileProto {
        client_uuid: Some("x".repeat(256)),
        ..Default::default()
    };
    profile.set_system_profile(&proto, true);
    profile.add_field_trial(b"trial", b"group");

    assert!(!PersistentSystemProfile::has_system_profile(
        allocator.as_ref()
    ));
    let mut fetched = SystemProfileProto::default();
    assert!(!PersistentSystemProfile::get_system_profile(
        allocator.as_ref(),
        Some(&mut fetched),
        &TestPrimitives,
    ));
}

#[test]
fn full_allocator_does_not_wrap_around() {
    // Room for only one 4 KiB segment.
    let mut fixture = Fixture::with_size(8 << 10);

    // Use up the rest of the allocator, so that no second segment can be
    // allocated when the first one is full.
    while fixture.allocator.allocate(64, 12345).is_some() {}

    let proto = SystemProfileProto {
        client_uuid: Some("test-client-uuid".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto, true);

    // Add trials until the segment is full and later writes fail. The writes
    // must not wrap around and overwrite the start of the segment.
    for _ in 0..300 {
        fixture
            .profile
            .add_field_trial(b"TrialNameThatTakesUpSpace", b"GroupName");
    }

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("test-client-uuid", fetched.client_uuid());
}

#[test]
fn pre_existing_non_zero_segment_is_reset() {
    let allocator = Rc::new(LocalAllocator::new(64 << 10));
    let (reference, _size) = allocator
        .allocate(4 << 10, TYPE_ID_SYSTEM_PROFILE)
        .expect("an allocation");
    assert!(allocator.store_u32(reference, 0, 0xDEAD_BEEF));
    allocator.make_iterable(reference);

    let mut profile = PersistentSystemProfile::new();
    profile.register_persistent_allocator(allocator.clone());
    assert!(!PersistentSystemProfile::has_system_profile(
        allocator.as_ref()
    ));

    let proto = SystemProfileProto {
        client_uuid: Some("clean-uuid".to_string()),
        ..Default::default()
    };
    profile.set_system_profile(&proto, true);

    let fetched = Fixture::fetch_from(allocator.as_ref()).expect("a profile");
    assert_eq!("clean-uuid", fetched.client_uuid());
}

#[test]
fn multi_segment_reuse_across_resets() {
    let mut fixture = Fixture::with_size(256 << 10);

    // Interleave many unrelated allocations with the segments.
    for _ in 0..50 {
        let (reference, _size) = fixture
            .allocator
            .allocate(64, 12345)
            .expect("an allocation");
        fixture.allocator.make_iterable(reference);
    }

    // A profile that spans several 4 KiB segments.
    let large_proto = SystemProfileProto {
        client_uuid: Some("a".repeat(20 << 10)),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&large_proto, false);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(large_proto.client_uuid(), fetched.client_uuid());

    // A small profile overwrites it. The cached segments that follow must not
    // have stale data.
    let small_proto = SystemProfileProto {
        client_uuid: Some("short-uuid".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&small_proto, false);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("short-uuid", fetched.client_uuid());

    // A larger profile reuses the cached segments in order and adds new ones.
    let larger_proto = SystemProfileProto {
        client_uuid: Some("b".repeat(30 << 10)),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&larger_proto, true);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(larger_proto.client_uuid(), fetched.client_uuid());
}

#[test]
fn double_buffered_writes_preserve_previous_slot_and_reuse() {
    let mut fixture = Fixture::new();
    let alloc = fixture.allocator.clone();

    let proto1 = SystemProfileProto {
        client_uuid: Some("uuid-generation-1".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto1, false);

    let refs1 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert_eq!(1, refs1.len());
    assert_ne!(0, refs1[0]);

    // Snapshot the payload of slot 0.
    let slot0_alloc_size = alloc
        .block_size(refs1[0], Some(TYPE_ID_ANY), SIZE_ANY)
        .expect("the segment");
    let slot0_payload_before = alloc
        .read_bytes(refs1[0], 0, slot0_alloc_size)
        .expect("the payload");

    // The second write stages in a separate slot, and leaves slot 0 alone.
    let proto2 = SystemProfileProto {
        client_uuid: Some("uuid-generation-2".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto2, false);

    let refs2 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert_eq!(1, refs2.len());
    assert_ne!(refs1[0], refs2[0]);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("uuid-generation-2", fetched.client_uuid());

    assert_eq!(
        slot0_payload_before,
        alloc
            .read_bytes(refs1[0], 0, slot0_alloc_size)
            .expect("the payload")
    );

    // The third write goes back to slot 0, without a third segment.
    let proto3 = SystemProfileProto {
        client_uuid: Some("uuid-generation-3".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto3, true);

    let refs3 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert_eq!(1, refs3.len());
    assert_eq!(refs1[0], refs3[0]);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("uuid-generation-3", fetched.client_uuid());
}

#[test]
fn multi_segment_interleaved_slots_and_flush_refs() {
    let mut fixture = Fixture::with_size(64 << 10);
    let alloc = fixture.allocator.clone();

    let unregistered = LocalAllocator::new(64 << 10);
    assert!(fixture.profile.get_flush_refs(&unregistered).is_empty());

    // Step 1: a small profile in slot 0 (ref A).
    let small1 = SystemProfileProto {
        client_uuid: Some("slot0-small".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&small1, false);
    let refs1 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert_eq!(1, refs1.len());
    let ref_a = refs1[0];

    // Step 2: a small profile in slot 1 (ref B, after A).
    let small2 = SystemProfileProto {
        client_uuid: Some("slot1-small".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&small2, false);
    let refs2 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert_eq!(1, refs2.len());
    let ref_b = refs2[0];
    assert!(ref_b > ref_a);

    // Step 3: a 20 KiB profile back in slot 0, with continuation segments after
    // ref B.
    let large_proto = SystemProfileProto {
        client_uuid: Some("m".repeat(20 << 10)),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&large_proto, false);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!(large_proto.client_uuid(), fetched.client_uuid());

    // The flush refs are the active segments of slot 0: ref A and the ones after
    // B. Ref B is retired.
    let refs3 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert!(refs3.len() >= 2);
    assert_eq!(ref_a, refs3[0]);
    let mut found_segment_after_b = false;
    for &reference in &refs3 {
        assert_ne!(ref_b, reference);
        if reference > ref_b {
            found_segment_after_b = true;
        }
    }
    assert!(found_segment_after_b);

    // Step 4: a small profile in slot 1, which has only ref B active.
    let small3 = SystemProfileProto {
        client_uuid: Some("small".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&small3, true);

    let refs4 = fixture.profile.get_flush_refs(alloc.as_ref());
    assert_eq!(1, refs4.len());
    assert_eq!(ref_b, refs4[0]);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("small", fetched.client_uuid());

    fixture
        .profile
        .deregister_persistent_allocator(alloc.as_ref());
    assert!(fixture.profile.get_flush_refs(alloc.as_ref()).is_empty());
}

#[test]
fn staging_failure_preserves_prior_profile_and_incomplete_state() {
    // Room for only one 4 KiB segment.
    let mut fixture = Fixture::with_size(8 << 10);
    let alloc = fixture.allocator.clone();

    // Use up the rest of the allocator, so that no standby slot can be allocated.
    while alloc.allocate(64, 12345).is_some() {}

    let proto1 = SystemProfileProto {
        client_uuid: Some("first-incomplete".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto1, false);

    fixture
        .profile
        .record_gpu_info(&gpu_with_gl_vendor("Google Inc. (Intel)"));

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("first-incomplete", fetched.client_uuid());
    assert_eq!("Google Inc. (Intel)", fetched.hardware().gpu().gl_vendor());

    // The second write cannot stage. It leaves the prior profile intact.
    let proto2 = SystemProfileProto {
        client_uuid: Some("second-complete".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto2, true);

    let fetched = fixture.fetch().expect("a profile");
    assert_eq!("first-incomplete", fetched.client_uuid());
    assert_eq!("Google Inc. (Intel)", fetched.hardware().gpu().gl_vendor());

    // A second allocator takes an incomplete profile and replays the cached GPU
    // info. The first allocator keeps its prior profile.
    let second_allocator = Rc::new(LocalAllocator::new(64 << 10));
    fixture
        .profile
        .register_persistent_allocator(second_allocator.clone());
    let proto3 = SystemProfileProto {
        client_uuid: Some("third-incomplete".to_string()),
        ..Default::default()
    };
    fixture.profile.set_system_profile(&proto3, false);

    let fetched = Fixture::fetch_from(second_allocator.as_ref()).expect("a profile");
    assert_eq!("third-incomplete", fetched.client_uuid());
    assert_eq!("Google Inc. (Intel)", fetched.hardware().gpu().gl_vendor());
    fixture
        .profile
        .deregister_persistent_allocator(second_allocator.as_ref());
}

#[test]
fn reader_without_segments_has_no_data() {
    let allocator = LocalAllocator::new(64 << 10);
    let mut records = reader();
    let mut record_type = RecordType(0);
    let mut record = Vec::new();
    assert!(!records.read(&allocator, &mut record_type, &mut record));
    assert_eq!(RecordType::UNUSED_SPACE, record_type);
    assert!(record.is_empty());
}

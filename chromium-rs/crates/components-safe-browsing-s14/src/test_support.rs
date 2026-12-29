// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of this crate: the SHA-1 of the tests, and the local
//! persistent memory allocator of `base`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};

use components_metrics_s5::persistent_memory_allocator::{
    PersistentMemoryAllocator, Reference, ALLOC_ALIGNMENT, TYPE_ID_ANY,
};

/// The SHA-1 of the tests. The reference digest is used. MD5 and HMAC are not
/// used by the tests of this crate.
#[derive(Clone, Copy, Debug, Default)]
pub struct TestPrimitives;

/// The SHA-1 state of [`TestPrimitives`]: it keeps the data until `finish`.
#[derive(Clone, Default)]
pub struct Sha1State(Vec<u8>);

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
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC-SHA1 is not used by these tests")
    }
}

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
pub struct LocalAllocator {
    inner: RefCell<Inner>,
}

impl LocalAllocator {
    /// `LocalPersistentMemoryAllocator(size, 0, "")`.
    pub fn new(size: usize) -> Self {
        Self {
            inner: RefCell::new(Inner {
                memory: vec![0; size],
                next_free: FIRST_BLOCK_OFFSET,
                blocks: BTreeMap::new(),
                iterable: Vec::new(),
            }),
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

// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/persistent_system_profile.{h,cc}`.
//!
//! The allocator is a [`PersistentMemoryAllocator`] trait object, and the
//! registered allocators are shared with `Rc`. The C++ raw pointers compare by
//! address, see [`same_allocator`]. The C++ `SEQUENCE_CHECKER` is the `!Send`
//! of the `Rc`s. The C++ `base::Singleton` is a thread-local.
//!
//! The C++ `DUMP_WILL_BE_NOTREACHED()` and the `SCOPED_CRASH_KEY_NUMBER`
//! calls only report to the crash system, so they are not ported. Their
//! failure path still returns the same result.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_proto::third_party::metrics_proto::system_profile::{
    SystemProfileProto, SystemProfileProto_FieldTrial, SystemProfileProto_Hardware_Graphics,
};
use chromium_proto::wire::Message;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

use crate::persistent_memory_allocator::{PersistentMemoryAllocator, Reference};

/// `kTypeIdSystemProfile`: SHA1("SystemProfile").
const TYPE_ID_SYSTEM_PROFILE: u32 = 0x330A_7150;
/// Type ID for inactive (staging or retired) system profile segments, used by
/// the double-buffered writes. Readers only iterate `TYPE_ID_SYSTEM_PROFILE`.
const TYPE_ID_SYSTEM_PROFILE_INACTIVE: u32 = TYPE_ID_SYSTEM_PROFILE + 1;
/// `kSystemProfileAllocSize`: 4 KiB.
const SYSTEM_PROFILE_ALLOC_SIZE: usize = 4 << 10;
/// `sizeof(RecordHeader)`.
const RECORD_HEADER_SIZE: usize = 4;
/// `kMaxRecordSize`.
const MAX_RECORD_SIZE: usize = (1 << 24) - RECORD_HEADER_SIZE;
/// `kFieldTrialDeletionSentinel`: an empty group removes the trial.
const FIELD_TRIAL_DELETION_SENTINEL: &[u8] = b"";

/// `PersistentSystemProfile::RecordType`: the type of a record. The C++ enum is
/// an 8-bit value, and a record of another value is still read as a record, so
/// the raw value is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordType(pub(crate) u8);

impl RecordType {
    /// `kUnusedSpace`: the default value for empty memory.
    pub(crate) const UNUSED_SPACE: Self = Self(0);
    /// `kSystemProfileProto`.
    pub(crate) const SYSTEM_PROFILE_PROTO: Self = Self(1);
    /// `kFieldTrialInfo`.
    pub(crate) const FIELD_TRIAL_INFO: Self = Self(2);
    /// `kGpuInfo`.
    pub(crate) const GPU_INFO: Self = Self(3);
}

/// `RecordHeader`: the first word of a record. The bits are, from the least
/// significant: `continued` (1 bit), `type` (7 bits) and `amount` (24 bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RecordHeader {
    continued: bool,
    /// The raw 7-bit type. Values that are not a [`RecordType`] are kept, as
    /// the C++ bitfield keeps them.
    type_bits: u32,
    amount: u32,
}

impl RecordHeader {
    fn from_word(word: u32) -> Self {
        Self {
            continued: word & 1 != 0,
            type_bits: (word >> 1) & 0x7f,
            amount: (word >> 8) & 0x00ff_ffff,
        }
    }

    fn to_word(self) -> u32 {
        u32::from(self.continued) | (self.type_bits << 1) | (self.amount << 8)
    }
}

/// `CalculateRecordSize`: the header plus the data, rounded up to a multiple of
/// the header size.
fn calculate_record_size(data_amount: usize) -> usize {
    (data_amount + RECORD_HEADER_SIZE).next_multiple_of(RECORD_HEADER_SIZE)
}

/// Whether two references to allocators are the same allocator.
fn same_allocator(
    registered: &Rc<dyn PersistentMemoryAllocator>,
    other: &dyn PersistentMemoryAllocator,
) -> bool {
    std::ptr::addr_eq(
        Rc::as_ptr(registered),
        other as *const dyn PersistentMemoryAllocator,
    )
}

/// `variations::HashName` of a name that is bytes. The C++ names are
/// `std::string_view`s, which may hold any bytes, so this hashes the bytes
/// directly: the first four bytes of the SHA-1, as a little-endian integer.
fn hash_name_bytes(primitives: &dyn ObsoletePrimitives, name: &[u8]) -> u32 {
    let [b0, b1, b2, b3, ..] = Sha1::hash(primitives, name);
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// `HasInitializedGpuInfo`: a non-zero adapter vendor ID or a non-empty GL
/// vendor string.
pub fn has_initialized_gpu_info(graphics: &SystemProfileProto_Hardware_Graphics) -> bool {
    graphics.vendor_id() != 0 || !graphics.gl_vendor().is_empty()
}

/// `PersistentSystemProfile::RecordAllocator`: writes or reads the records of
/// one slot, which is a list of segments of one type.
///
/// The allocator is passed to each call, rather than stored, so that the slots
/// can be stored next to the `Rc` of the allocator.
#[derive(Debug)]
pub(crate) struct RecordAllocator {
    type_id: u32,
    /// The segments of this slot, in order. They are cached to avoid a scan of
    /// all allocations on each write.
    segment_refs: Vec<Reference>,
    next_segment_index: usize,
    // Read and write cursor. The C++ reader mutates these in its const methods.
    alloc_reference: Reference,
    alloc_size: usize,
    end_offset: usize,
}

impl RecordAllocator {
    /// `RecordAllocator(memory_allocator, type_id, existing_refs, min_size)`:
    /// for writing. It adopts `existing_refs` and makes sure that one segment of
    /// `min_size` is ready.
    pub(crate) fn new_for_writing(
        allocator: &dyn PersistentMemoryAllocator,
        type_id: u32,
        existing_refs: Vec<Reference>,
        min_size: usize,
    ) -> Self {
        let mut records = Self {
            type_id,
            segment_refs: existing_refs,
            next_segment_index: 0,
            alloc_reference: 0,
            alloc_size: 0,
            end_offset: 0,
        };
        records.reset(allocator);
        // The result is ignored, as in C++.
        let _ = records.add_segment(allocator, min_size);
        records
    }

    /// `RecordAllocator(memory_allocator)`: for reading.
    pub(crate) fn new_for_reading() -> Self {
        Self {
            type_id: TYPE_ID_SYSTEM_PROFILE,
            segment_refs: Vec::new(),
            next_segment_index: 0,
            alloc_reference: 0,
            alloc_size: 0,
            end_offset: 0,
        }
    }

    /// `IsEmpty`.
    pub(crate) fn is_empty(&self) -> bool {
        self.end_offset == 0 && self.next_segment_index <= 1
    }

    /// `Reset`: zeroes the first header of each segment, and the cursors.
    pub(crate) fn reset(&mut self, allocator: &dyn PersistentMemoryAllocator) {
        for &reference in &self.segment_refs {
            // The block may be missing if the memory was corrupted after the
            // segment was validated. Then there is nothing to clear.
            if allocator
                .block_size(reference, None, RECORD_HEADER_SIZE)
                .is_some()
            {
                allocator.store_u32(reference, 0, 0);
            }
        }

        self.next_segment_index = 0;
        self.alloc_reference = 0;
        self.alloc_size = 0;
        self.end_offset = 0;
    }

    /// `Write(type, record)`.
    pub(crate) fn write(
        &mut self,
        allocator: &dyn PersistentMemoryAllocator,
        record_type: RecordType,
        record: &[u8],
    ) -> bool {
        let mut data = record;
        // Allocate space and write records until everything is stored.
        loop {
            if self.end_offset == self.alloc_size && !self.add_segment(allocator, data.len()) {
                return false;
            }
            // Write as much of the data as fits. `data` shrinks in place.
            if !self.write_data(allocator, record_type, &mut data) {
                return false;
            }
            if data.is_empty() {
                return true;
            }
        }
    }

    /// `SetType(new_type_id)`: activates the used segments head to tail, or
    /// retires them tail to head.
    pub(crate) fn set_type(&mut self, allocator: &dyn PersistentMemoryAllocator, new_type_id: u32) {
        if new_type_id == TYPE_ID_SYSTEM_PROFILE {
            // A continuation segment is never active without its head.
            for &reference in self.segment_refs.iter().take(self.next_segment_index) {
                allocator.change_type(
                    reference,
                    TYPE_ID_SYSTEM_PROFILE,
                    TYPE_ID_SYSTEM_PROFILE_INACTIVE,
                    false,
                );
            }
        } else {
            // A continuation segment is never left active after its head.
            for &reference in self.segment_refs.iter().rev() {
                allocator.change_type(
                    reference,
                    TYPE_ID_SYSTEM_PROFILE_INACTIVE,
                    TYPE_ID_SYSTEM_PROFILE,
                    false,
                );
            }
        }
        self.type_id = new_type_id;
    }

    /// `GetActiveSegmentRefs`.
    pub(crate) fn get_active_segment_refs(&self) -> Vec<Reference> {
        self.segment_refs
            .iter()
            .take(self.next_segment_index)
            .copied()
            .collect()
    }

    /// `HasMoreData`.
    pub(crate) fn has_more_data(&mut self, allocator: &dyn PersistentMemoryAllocator) -> bool {
        if self.alloc_reference == 0 && !self.next_segment(allocator) {
            return false;
        }

        if allocator
            .block_size(
                self.alloc_reference,
                Some(TYPE_ID_SYSTEM_PROFILE),
                self.alloc_size,
            )
            .is_none()
        {
            return false;
        }

        let Some(word) = allocator.load_u32(self.alloc_reference, self.end_offset) else {
            return false;
        };
        RecordHeader::from_word(word).type_bits != 0
    }

    /// `Read(&type, &record)`: reads the next record. It appends the data of
    /// continued records. Returns false at the end of the records.
    pub(crate) fn read(
        &mut self,
        allocator: &dyn PersistentMemoryAllocator,
        record_type: &mut RecordType,
        record: &mut Vec<u8>,
    ) -> bool {
        *record_type = RecordType::UNUSED_SPACE;
        record.clear();

        // Access data and read records until everything is loaded.
        loop {
            if self.end_offset == self.alloc_size && !self.next_segment(allocator) {
                return false;
            }
            if self.read_data(allocator, record_type, record) {
                return *record_type != RecordType::UNUSED_SPACE;
            }
        }
    }

    /// `NextSegment` (reader only): moves to the next segment of the type.
    fn next_segment(&mut self, allocator: &dyn PersistentMemoryAllocator) -> bool {
        let Some((reference, _type, size)) =
            allocator.next_iterable(self.alloc_reference, Some(TYPE_ID_SYSTEM_PROFILE))
        else {
            return false;
        };
        self.alloc_reference = reference;
        self.alloc_size = size;
        self.end_offset = 0;
        true
    }

    /// `AddSegment(min_size)`: moves to a cached segment, or allocates one.
    fn add_segment(&mut self, allocator: &dyn PersistentMemoryAllocator, min_size: usize) -> bool {
        if self.next_segment_index < self.segment_refs.len() {
            let reference = self.segment_refs[self.next_segment_index];
            self.next_segment_index += 1;
            if self.type_id == TYPE_ID_SYSTEM_PROFILE
                && allocator.get_type(reference) == TYPE_ID_SYSTEM_PROFILE_INACTIVE
                && !allocator.change_type(
                    reference,
                    TYPE_ID_SYSTEM_PROFILE,
                    TYPE_ID_SYSTEM_PROFILE_INACTIVE,
                    false,
                )
            {
                return false;
            }
            self.alloc_reference = reference;
            self.end_offset = 0;
            // The first header was zeroed by the allocation or by `reset`.
            let Some(size) =
                allocator.block_size(reference, Some(self.type_id), RECORD_HEADER_SIZE)
            else {
                return false;
            };
            self.alloc_size = size;
            debug_assert_eq!(allocator.load_u32(reference, 0), Some(0));
            return true;
        }

        let size = calculate_record_size(min_size).max(SYSTEM_PROFILE_ALLOC_SIZE);
        // An allocator that is full has no segment.
        let Some((reference, new_alloc_size)) = allocator.allocate(size, self.type_id) else {
            return false;
        };
        allocator.make_iterable(reference);

        self.segment_refs.push(reference);
        self.next_segment_index = self.segment_refs.len();
        self.alloc_reference = reference;
        self.alloc_size = new_alloc_size;
        self.end_offset = 0;
        true
    }

    /// `WriteData(type, &data, &data_size)`: writes as much of `data` as fits in
    /// the current segment, and shrinks `data` by what was written.
    fn write_data(
        &mut self,
        allocator: &dyn PersistentMemoryAllocator,
        record_type: RecordType,
        data: &mut &[u8],
    ) -> bool {
        if allocator
            .block_size(self.alloc_reference, Some(self.type_id), self.alloc_size)
            .is_none()
        {
            // It is bad if there is no accessible block.
            return false;
        }

        let Some(space) = self
            .alloc_size
            .checked_sub(self.end_offset)
            .and_then(|space| space.checked_sub(RECORD_HEADER_SIZE))
        else {
            return false;
        };
        let max_write_size = MAX_RECORD_SIZE.min(space);
        let write_size = data.len().min(max_write_size);
        let record_size = calculate_record_size(write_size);
        debug_assert!(write_size < record_size);

        // Write the data and the record header.
        let header = RecordHeader {
            continued: write_size < data.len(),
            type_bits: u32::from(record_type.0),
            amount: write_size as u32,
        };
        let offset = self.end_offset;
        self.end_offset += record_size;
        debug_assert!(self.alloc_size >= self.end_offset);
        if self.end_offset < self.alloc_size {
            // An empty record header has to be next before this one is written.
            allocator.store_u32(self.alloc_reference, self.end_offset, 0);
        }
        if !allocator.write_bytes(
            self.alloc_reference,
            offset + RECORD_HEADER_SIZE,
            &data[..write_size],
        ) {
            return false;
        }
        allocator.store_u32(self.alloc_reference, offset, header.to_word());

        // Prepare for the records that follow, with the data that is left.
        *data = &data[write_size..];
        true
    }

    /// `ReadData(&type, &record)`. Returns true when the record is complete, or
    /// when reading must stop, in which case `record_type` says whether a record
    /// was found.
    fn read_data(
        &mut self,
        allocator: &dyn PersistentMemoryAllocator,
        record_type: &mut RecordType,
        record: &mut Vec<u8>,
    ) -> bool {
        debug_assert!(self.alloc_size > self.end_offset);

        if allocator
            .block_size(
                self.alloc_reference,
                Some(TYPE_ID_SYSTEM_PROFILE),
                self.alloc_size,
            )
            .is_none()
        {
            // No more data.
            *record_type = RecordType::UNUSED_SPACE;
            return true;
        }

        // Get and validate the record header.
        let Some(word) = allocator.load_u32(self.alloc_reference, self.end_offset) else {
            *record_type = RecordType::UNUSED_SPACE;
            return true;
        };
        let header = RecordHeader::from_word(word);
        let continued = header.continued;
        if header.type_bits == 0 {
            // End of all records.
            *record_type = RecordType::UNUSED_SPACE;
            return true;
        }
        let header_type = RecordType(header.type_bits as u8);
        if *record_type == RecordType::UNUSED_SPACE {
            *record_type = header_type;
        } else if *record_type != header_type {
            // A continuation does not match the start of the record.
            *record_type = RecordType::UNUSED_SPACE;
            record.clear();
            return false;
        }

        let read_size = header.amount as usize;
        if self.end_offset + RECORD_HEADER_SIZE + read_size > self.alloc_size {
            // An invalid header amount. Do not try again.
            *record_type = RecordType::UNUSED_SPACE;
            return true;
        }

        // Append the record data to the output.
        let Some(bytes) = allocator.read_bytes(
            self.alloc_reference,
            self.end_offset + RECORD_HEADER_SIZE,
            read_size,
        ) else {
            *record_type = RecordType::UNUSED_SPACE;
            return true;
        };
        record.extend_from_slice(&bytes);
        self.end_offset += calculate_record_size(read_size);
        debug_assert!(self.alloc_size >= self.end_offset);

        !continued
    }
}

/// `PersistentSystemProfile::DoubleBufferedRecordAllocator`: two slots, one of
/// which is active. A profile is staged into the other slot, so the active
/// profile is not overwritten in place.
pub(crate) struct DoubleBufferedRecordAllocator {
    allocator: Rc<dyn PersistentMemoryAllocator>,
    slots: [RecordAllocator; 2],
    active_slot: usize,
    has_complete_profile: bool,
}

impl DoubleBufferedRecordAllocator {
    /// `DoubleBufferedRecordAllocator(memory_allocator, min_size)`.
    pub(crate) fn new(allocator: Rc<dyn PersistentMemoryAllocator>, min_size: usize) -> Self {
        let slots = Self::create_slots(allocator.as_ref(), min_size);
        Self {
            allocator,
            slots,
            active_slot: 0,
            has_complete_profile: false,
        }
    }

    /// `Write(type, record)`: into the active slot.
    pub(crate) fn write(&mut self, record_type: RecordType, record: &[u8]) -> bool {
        let allocator = Rc::clone(&self.allocator);
        self.slots[self.active_slot].write(allocator.as_ref(), record_type, record)
    }

    /// `WriteProfile(serialized_profile, serialized_gpu_info)`: stages a new
    /// profile in the inactive slot, then makes that slot the active one. The
    /// previous profile is retired only after the new one is staged.
    pub(crate) fn write_profile(
        &mut self,
        serialized_profile: &[u8],
        serialized_gpu_info: &[u8],
    ) -> bool {
        let allocator = Rc::clone(&self.allocator);
        let allocator = allocator.as_ref();
        let write_records = |slot: &mut RecordAllocator| {
            if !slot.write(
                allocator,
                RecordType::SYSTEM_PROFILE_PROTO,
                serialized_profile,
            ) {
                return false;
            }
            if !serialized_gpu_info.is_empty() {
                // A failure to write the optional GPU info is ignored, so that the
                // profile write still succeeds.
                slot.write(allocator, RecordType::GPU_INFO, serialized_gpu_info);
            }
            true
        };

        let active = self.active_slot;
        // A completely empty active slot is written in place. This also works for
        // allocators that only have room for one 4 KiB segment.
        if self.slots[active].is_empty() {
            if !write_records(&mut self.slots[active]) {
                self.slots[active].reset(allocator);
                return false;
            }
            return true;
        }

        // Stage the new profile in the inactive slot. The active profile stays
        // intact, and is not touched when staging fails.
        let staging = 1 - active;
        self.slots[staging].reset(allocator);
        if !write_records(&mut self.slots[staging]) {
            self.slots[staging].reset(allocator);
            return false;
        }

        // Retire the old slot before publishing the staged one, so that a reader
        // never mixes the segments of the two slots.
        self.slots[active].set_type(allocator, TYPE_ID_SYSTEM_PROFILE_INACTIVE);
        self.slots[staging].set_type(allocator, TYPE_ID_SYSTEM_PROFILE);
        self.active_slot = staging;
        true
    }

    /// `GetFlushRefs`: only the active slot. Flushing the retired slot would
    /// add a second disk barrier per write, and recovery reads the previous
    /// valid profile anyway.
    pub(crate) fn get_flush_refs(&self) -> Vec<Reference> {
        self.slots[self.active_slot].get_active_segment_refs()
    }

    pub(crate) fn has_complete_profile(&self) -> bool {
        self.has_complete_profile
    }

    pub(crate) fn set_complete_profile(&mut self) {
        self.has_complete_profile = true;
    }

    /// The allocator that this object writes to.
    pub(crate) fn allocator(&self) -> &Rc<dyn PersistentMemoryAllocator> {
        &self.allocator
    }

    /// `CreateSlots`: adopts the segments that exist. Every existing active
    /// segment is made inactive, so that only the head of slot 0 is visible.
    fn create_slots(
        allocator: &dyn PersistentMemoryAllocator,
        min_size: usize,
    ) -> [RecordAllocator; 2] {
        // Scan once, to adopt the active and inactive segments that exist.
        let mut active_refs = Vec::new();
        let mut inactive_refs = Vec::new();
        let mut after = 0;
        while let Some((reference, record_type, _size)) = allocator.next_iterable(after, None) {
            after = reference;
            if record_type == TYPE_ID_SYSTEM_PROFILE {
                active_refs.push(reference);
                // Only the head segment that is reactivated in slot 0 is visible.
                allocator.change_type(
                    reference,
                    TYPE_ID_SYSTEM_PROFILE_INACTIVE,
                    TYPE_ID_SYSTEM_PROFILE,
                    false,
                );
            } else if record_type == TYPE_ID_SYSTEM_PROFILE_INACTIVE {
                inactive_refs.push(reference);
            }
        }
        let slot0 = RecordAllocator::new_for_writing(
            allocator,
            TYPE_ID_SYSTEM_PROFILE,
            active_refs,
            min_size,
        );
        let slot1 = RecordAllocator::new_for_writing(
            allocator,
            TYPE_ID_SYSTEM_PROFILE_INACTIVE,
            inactive_refs,
            min_size,
        );
        [slot0, slot1]
    }
}

/// `metrics::PersistentSystemProfile`: a copy of the system profile in
/// persistent memory, in one or more registered allocators.
pub struct PersistentSystemProfile {
    /// The registered allocators, in registration order.
    allocators: Vec<DoubleBufferedRecordAllocator>,
    /// The serialized GPU info of the latest `record_gpu_info` call. It is
    /// replayed on incomplete profile writes.
    serialized_gpu_info: Vec<u8>,
    /// Whether a complete profile is stored in all allocators.
    all_have_complete_profile: bool,
}

impl Default for PersistentSystemProfile {
    fn default() -> Self {
        Self::new()
    }
}

impl PersistentSystemProfile {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self {
            allocators: Vec::new(),
            serialized_gpu_info: Vec::new(),
            all_have_complete_profile: false,
        }
    }

    /// `RegisterPersistentAllocator`. The profile is kept in `allocator`, which
    /// stays shared with the caller.
    pub fn register_persistent_allocator(&mut self, allocator: Rc<dyn PersistentMemoryAllocator>) {
        // A `min_size` of one makes sure that a block is reserved now.
        self.allocators
            .push(DoubleBufferedRecordAllocator::new(allocator, 1));
        self.all_have_complete_profile = false;
    }

    /// `DeregisterPersistentAllocator`: stops using `allocator`. Clears the GPU
    /// info when no allocator is left.
    pub fn deregister_persistent_allocator(&mut self, allocator: &dyn PersistentMemoryAllocator) {
        self.allocators
            .retain(|records| !same_allocator(records.allocator(), allocator));
        if self.allocators.is_empty() {
            self.serialized_gpu_info.clear();
        }
    }

    /// `SetSystemProfile(serialized_profile, complete)`. The `complete` flag
    /// means that the profile has all the information, and can replace any
    /// profile. An incomplete profile replaces only an incomplete one.
    pub fn set_serialized_system_profile(&mut self, serialized_profile: &[u8], complete: bool) {
        if self.allocators.is_empty() || serialized_profile.is_empty() {
            return;
        }

        let mut all_complete = true;
        for allocator in &mut self.allocators {
            // Do not overwrite a complete profile with an incomplete one.
            if !complete && allocator.has_complete_profile() {
                continue;
            }
            // The system profile always starts fresh in double-buffered segments.
            let gpu_info: &[u8] = if !complete && !self.serialized_gpu_info.is_empty() {
                &self.serialized_gpu_info
            } else {
                &[]
            };
            let written = allocator.write_profile(serialized_profile, gpu_info);
            if written && complete {
                allocator.set_complete_profile();
            }
            if !allocator.has_complete_profile() {
                all_complete = false;
            }
        }

        if complete && all_complete {
            self.all_have_complete_profile = true;
            self.serialized_gpu_info.clear();
        }
    }

    /// `SetSystemProfile(profile, complete)`.
    pub fn set_system_profile(&mut self, profile: &SystemProfileProto, complete: bool) {
        // Skip the serialization when all allocators have a complete profile
        // and this one is not complete.
        if !complete && self.all_have_complete_profile {
            return;
        }

        let serialized_profile = profile.encode();
        self.set_serialized_system_profile(&serialized_profile, complete);
    }

    /// `RecordGpuInfo`: GPU info that became available after the startup profile
    /// was saved. It is applied on recovery when the profile lacks GPU info.
    pub fn record_gpu_info(&mut self, gpu_info: &SystemProfileProto_Hardware_Graphics) {
        if self.allocators.is_empty() || !has_initialized_gpu_info(gpu_info) {
            return;
        }

        let serialized_gpu_info = gpu_info.encode();
        if serialized_gpu_info != self.serialized_gpu_info {
            self.serialized_gpu_info = serialized_gpu_info;
            let record = self.serialized_gpu_info.clone();
            self.write_to_all(RecordType::GPU_INFO, &record);
        }
    }

    /// `AddFieldTrial(trial, group)`: records that the field trial exists.
    pub fn add_field_trial(&mut self, trial: &[u8], group: &[u8]) {
        debug_assert!(!trial.is_empty());

        let mut pickler = Pickle::new();
        pickler.write_string(trial);
        pickler.write_string(group);

        self.write_to_all(RecordType::FIELD_TRIAL_INFO, &pickler.as_bytes());
    }

    /// `RemoveFieldTrial(trial)`: removes the field trial from the profile.
    pub fn remove_field_trial(&mut self, trial: &[u8]) {
        debug_assert!(!trial.is_empty());

        let mut pickler = Pickle::new();
        pickler.write_string(trial);
        pickler.write_string(FIELD_TRIAL_DELETION_SENTINEL);

        self.write_to_all(RecordType::FIELD_TRIAL_INFO, &pickler.as_bytes());
    }

    /// `GetFlushRefs(memory_allocator)`: the references of the active segments of
    /// `memory_allocator` that are flushed after a write. Empty when the
    /// allocator is not registered.
    pub fn get_flush_refs(
        &self,
        memory_allocator: &dyn PersistentMemoryAllocator,
    ) -> Vec<Reference> {
        for allocator in &self.allocators {
            if same_allocator(allocator.allocator(), memory_allocator) {
                return allocator.get_flush_refs();
            }
        }
        Vec::new()
    }

    /// `HasSystemProfile`: whether the allocator contains a system profile.
    pub fn has_system_profile(memory_allocator: &dyn PersistentMemoryAllocator) -> bool {
        let mut records = RecordAllocator::new_for_reading();
        records.has_more_data(memory_allocator)
    }

    /// `GetSystemProfile(memory_allocator, system_profile)`. Returns true when a
    /// profile was read. With `None`, it only checks that one exists.
    /// `primitives` computes the SHA-1 hashes of the field trial names.
    pub fn get_system_profile(
        memory_allocator: &dyn PersistentMemoryAllocator,
        system_profile: Option<&mut SystemProfileProto>,
        primitives: &dyn ObsoletePrimitives,
    ) -> bool {
        let mut records = RecordAllocator::new_for_reading();

        let mut record_type = RecordType::UNUSED_SPACE;
        let mut record = Vec::new();
        loop {
            if !records.read(memory_allocator, &mut record_type, &mut record) {
                return false;
            }
            if record_type == RecordType::SYSTEM_PROFILE_PROTO {
                break;
            }
        }

        let Some(system_profile) = system_profile else {
            return true;
        };

        let Ok(parsed) = SystemProfileProto::decode(&record) else {
            return false;
        };
        *system_profile = parsed;

        Self::merge_update_records(memory_allocator, system_profile, primitives);

        // An independent log must not have `fg_bg_id` set: the last profile on
        // disk may come from before the app was backgrounded.
        // Tracked in crbug.com/383881315.
        system_profile.fg_bg_id = None;

        true
    }

    /// `MergeUpdateRecords`: applies the GPU info and field trial records to
    /// `system_profile`.
    fn merge_update_records(
        memory_allocator: &dyn PersistentMemoryAllocator,
        system_profile: &mut SystemProfileProto,
        primitives: &dyn ObsoletePrimitives,
    ) {
        let mut records = RecordAllocator::new_for_reading();

        let mut record_type = RecordType::UNUSED_SPACE;
        let mut record = Vec::new();
        let mut field_trials: BTreeMap<u32, u32> = BTreeMap::new();
        let mut updated = false;
        let needs_gpu_info = !has_initialized_gpu_info(system_profile.hardware().gpu());

        // This is separate from the code that reads the profile: it can be reused
        // to merge update records into a complete profile.
        while records.read(memory_allocator, &mut record_type, &mut record) {
            if record_type == RecordType::SYSTEM_PROFILE_PROTO {
                // The profile was passed in, so this one is ignored.
            } else if record_type == RecordType::GPU_INFO {
                if needs_gpu_info {
                    if let Ok(gpu_info) = SystemProfileProto_Hardware_Graphics::decode(&record) {
                        if has_initialized_gpu_info(&gpu_info) {
                            system_profile
                                .hardware
                                .get_or_insert_with(Default::default)
                                .gpu = Some(gpu_info);
                        }
                    }
                }
            } else if record_type == RecordType::FIELD_TRIAL_INFO {
                // The known trial IDs, so that duplicates are not added.
                if field_trials.is_empty() {
                    for trial in &system_profile.field_trial {
                        field_trials
                            .insert(trial.name_id.unwrap_or(0), trial.group_id.unwrap_or(0));
                    }
                }

                let mut iter = PickleIterator::with_data(&record);
                if let (Some(trial), Some(group)) = (iter.read_string(), iter.read_string()) {
                    // `MakeActiveGroupId(trial, group)`, on the bytes as C++ does.
                    let name = hash_name_bytes(primitives, trial);
                    let group_id = hash_name_bytes(primitives, group);
                    if group == FIELD_TRIAL_DELETION_SENTINEL {
                        field_trials.remove(&name);
                    } else {
                        field_trials.insert(name, group_id);
                    }
                }
                updated = true;
            }
            // Other types are ignored, as the C++ switch has no case for them.
        }

        // Skip rewriting the field trials when there was no update.
        if !updated {
            return;
        }

        // Rewrite the whole list of field trials, without duplicates, in the
        // order of the names.
        system_profile.field_trial.clear();
        for (name, group) in field_trials {
            system_profile
                .field_trial
                .push(SystemProfileProto_FieldTrial {
                    name_id: Some(name),
                    group_id: Some(group),
                    ..Default::default()
                });
        }
    }

    /// `WriteToAll(type, record)`.
    fn write_to_all(&mut self, record_type: RecordType, record: &[u8]) {
        for allocator in &mut self.allocators {
            allocator.write(record_type, record);
        }
    }
}

thread_local! {
    static GLOBAL_PROFILE: RefCell<PersistentSystemProfile> =
        RefCell::new(PersistentSystemProfile::new());
}

/// `metrics::GlobalPersistentSystemProfile`: the singleton of
/// [`PersistentSystemProfile`]. C++ shares it across threads under a sequence
/// checker, so each thread here has its own, which is the thread-local form of
/// the singleton.
pub struct GlobalPersistentSystemProfile;

impl GlobalPersistentSystemProfile {
    /// `GetInstance()`: runs `f` with this thread's profile.
    pub fn with_instance<R>(f: impl FnOnce(&mut PersistentSystemProfile) -> R) -> R {
        GLOBAL_PROFILE.with(|profile| f(&mut profile.borrow_mut()))
    }
}

#[cfg(test)]
mod tests;

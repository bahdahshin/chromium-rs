// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/patch_reader.h` and `patch_reader.cc`.
//!
//! The `*Source` types are copies of a cursor over the patch bytes. They
//! borrow those bytes for `'a`, as the C++ `BufferSource` copies do.
//!
//! Failed reads return `None` or `false`. The C++ `LOG(ERROR)` lines and the
//! stack traces are left out.

use std::collections::BTreeMap;

use chrome_installer_s2::buffer_source::BufferSource;
use chrome_installer_s2::patch_utils::{
    decode_var_int, decode_var_uint, PatchElementHeader, PatchHeader, RawDeltaUnit, VarSigned,
    VarUnsigned,
};
use components_segmentation_platform_s2::zucchini::crc32::calculate_crc32;
use components_segmentation_platform_s2::zucchini::version_info::{INVALID_VERSION, MAJOR_VERSION};
use components_signin_s1::algorithm::range_is_bounded;
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView};
use components_signin_s1::image_utils::{
    cast_to_executable_type, is_image_size_valid, Element, ElementMatch, Equivalence,
    ExecutableType, OffsetT, PoolTag, NO_POOL_TAG,
};
use components_zucchini_s1::element_detection::{disassembler_version_of_type, Disassemblers};

/// `patch::ParseVarUInt`: reads a varint of type `T` at the start of `source`
/// and consumes it. Returns `None`, and does not consume, if there is none.
pub fn parse_var_uint<T: VarUnsigned>(source: &mut BufferSource<'_>) -> Option<T> {
    let (value, bytes_read) = decode_var_uint::<T>(source.as_span())?;
    if source.skip(bytes_read) {
        Some(value)
    } else {
        None
    }
}

/// `patch::ParseVarInt`: the signed version of [`parse_var_uint`].
pub fn parse_var_int<T: VarSigned>(source: &mut BufferSource<'_>) -> Option<T> {
    let (value, bytes_read) = decode_var_int::<T>(source.as_span())?;
    if source.skip(bytes_read) {
        Some(value)
    } else {
        None
    }
}

/// Reads exactly `N` bytes, as `GetValue` of a packed C++ struct does. Does not
/// consume anything if fewer bytes are left.
fn take_bytes<const N: usize>(source: &mut BufferSource<'_>) -> Option<[u8; N]> {
    let region = source.get_region(N)?;
    region.as_span().try_into().ok()
}

/// Adds the exact integer `rhs` to `lhs`, and returns the sum if it fits in
/// `OffsetT`. This is what `base::CheckedNumeric<offset_t>` does: `None` for an
/// invalid `lhs`, and for a sum out of range.
fn offset_add(lhs: Option<OffsetT>, rhs: i64) -> Option<OffsetT> {
    let sum = i64::from(lhs?) + rhs;
    OffsetT::try_from(sum).ok()
}

/// `patch::ParseElementMatch`: reads an element header from `source`, checks it,
/// and writes the match into `element_match`. `disassemblers` gives the
/// disassembler versions. The header is consumed as soon as it is read, so if a
/// later check fails, `source` is partly consumed.
pub fn parse_element_match(
    source: &mut BufferSource<'_>,
    disassemblers: &dyn Disassemblers,
    element_match: &mut ElementMatch,
) -> bool {
    let Some(bytes) = take_bytes::<{ PatchElementHeader::SIZE }>(source) else {
        return false;
    };
    let element_header = PatchElementHeader::from_ne_bytes(&bytes);
    let exe_type = cast_to_executable_type(element_header.exe_type);
    if exe_type == ExecutableType::Unknown {
        return false;
    }
    let element_version = disassembler_version_of_type(disassemblers, exe_type);
    if element_version == INVALID_VERSION {
        return false;
    }
    if element_version != element_header.version {
        return false;
    }
    if element_header.old_length == 0 || element_header.new_length == 0 {
        return false;
    }
    // Offsets and lengths can still be out of the image bounds. That is
    // checked later, in `PatchElementReader::validate_equivalences_and_extra_data`.
    element_match.old_element = Element::new(
        BufferRegion {
            offset: offset_to_usize(element_header.old_offset),
            size: offset_to_usize(element_header.old_length),
        },
        exe_type,
    );
    element_match.new_element = Element::new(
        BufferRegion {
            offset: offset_to_usize(element_header.new_offset),
            size: offset_to_usize(element_header.new_length),
        },
        exe_type,
    );
    true
}

/// Converts a `u32` from the patch to `usize`. Lossless on every target that
/// Chromium builds for, since `usize` has at least 32 bits there.
fn offset_to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// `patch::ParseBuffer`: reads a `u32` size and then that many bytes, and
/// returns them as a new source. Consumes nothing on failure, except the size if
/// the bytes are missing, as in the C++.
pub fn parse_buffer<'a>(source: &mut BufferSource<'a>) -> Option<BufferSource<'a>> {
    let size = source.get_value::<u32>()?;
    let region = source.get_region(usize::try_from(size).ok()?)?;
    Some(BufferSource::new(region))
}

/// `EquivalenceSource`: reads the equivalences of an element, one at a time.
#[derive(Clone, Copy, Debug)]
pub struct EquivalenceSource<'a> {
    src_skip: BufferSource<'a>,
    dst_skip: BufferSource<'a>,
    copy_count: BufferSource<'a>,
    /// `previous_src_offset_`. `None` if the C++ `CheckedNumeric` is invalid.
    previous_src_offset: Option<OffsetT>,
    /// `previous_dst_offset_`. `get_next` always sets it to a value.
    previous_dst_offset: Option<OffsetT>,
}

impl EquivalenceSource<'_> {
    /// The C++ default constructor.
    pub fn new() -> Self {
        EquivalenceSource {
            src_skip: BufferSource::default(),
            dst_skip: BufferSource::default(),
            copy_count: BufferSource::default(),
            previous_src_offset: Some(0),
            previous_dst_offset: Some(0),
        }
    }

    /// Accessor for the unit tests: the `src_skip` stream.
    pub fn src_skip(&self) -> BufferSource<'_> {
        self.src_skip
    }

    /// Accessor for the unit tests: the `dst_skip` stream.
    pub fn dst_skip(&self) -> BufferSource<'_> {
        self.dst_skip
    }

    /// Accessor for the unit tests: the `copy_count` stream.
    pub fn copy_count(&self) -> BufferSource<'_> {
        self.copy_count
    }

    /// `Done()`: true if no more equivalences remain.
    pub fn done(&self) -> bool {
        self.src_skip.empty() && self.dst_skip.empty() && self.copy_count.empty()
    }
}

impl Default for EquivalenceSource<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> EquivalenceSource<'a> {
    /// `Initialize`: reads the three streams from `source`.
    pub fn initialize(&mut self, source: &mut BufferSource<'a>) -> bool {
        let Some(src_skip) = parse_buffer(source) else {
            return false;
        };
        self.src_skip = src_skip;
        let Some(dst_skip) = parse_buffer(source) else {
            return false;
        };
        self.dst_skip = dst_skip;
        let Some(copy_count) = parse_buffer(source) else {
            return false;
        };
        self.copy_count = copy_count;
        true
    }

    /// `GetNext`: the next equivalence, or `None` if there is none or it is
    /// malformed. Equivalences are not checked against the images here.
    pub fn get_next(&mut self) -> Option<Equivalence> {
        if self.src_skip.empty() || self.dst_skip.empty() || self.copy_count.empty() {
            return None;
        }

        let length = parse_var_uint::<u32>(&mut self.copy_count)?;

        // Intentionally signed.
        let src_offset_diff = parse_var_int::<i32>(&mut self.src_skip)?;
        let src_offset = offset_add(self.previous_src_offset, i64::from(src_offset_diff))?;
        self.previous_src_offset = src_offset.checked_add(length);
        self.previous_src_offset?;

        // Intentionally unsigned.
        let dst_offset_diff = parse_var_uint::<u32>(&mut self.dst_skip)?;
        let dst_offset = offset_add(self.previous_dst_offset, i64::from(dst_offset_diff))?;
        // `offset_t` is a 32-bit unsigned type, so the sum wraps, as in the C++.
        self.previous_dst_offset = Some(dst_offset.wrapping_add(length));

        // `equivalence` is only safe once `validate_equivalences_and_extra_data`
        // has passed. Before that, the values are unchecked.
        Some(Equivalence {
            src_offset,
            dst_offset,
            length,
        })
    }
}

/// `ExtraDataSource`: the extra bytes of an element.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExtraDataSource<'a> {
    extra_data: BufferSource<'a>,
}

impl<'a> ExtraDataSource<'a> {
    /// `Initialize`: reads the extra data stream from `source`.
    pub fn initialize(&mut self, source: &mut BufferSource<'a>) -> bool {
        match parse_buffer(source) {
            Some(extra_data) => {
                self.extra_data = extra_data;
                true
            }
            None => false,
        }
    }

    /// `GetNext(size)`: the next `size` bytes of extra data, or `None` if fewer
    /// are left.
    pub fn get_next(&mut self, size: OffsetT) -> Option<ConstBufferView<'a>> {
        self.extra_data.get_region(offset_to_usize(size))
    }

    /// `Done()`.
    pub fn done(&self) -> bool {
        self.extra_data.empty()
    }

    /// Accessor for the unit tests.
    pub fn extra_data(&self) -> BufferSource<'a> {
        self.extra_data
    }
}

/// `RawDeltaSource`: the raw delta units of an element.
#[derive(Clone, Copy, Debug)]
pub struct RawDeltaSource<'a> {
    raw_delta_skip: BufferSource<'a>,
    raw_delta_diff: BufferSource<'a>,
    /// `copy_offset_compensation_`. `None` if the C++ `CheckedNumeric` is invalid.
    copy_offset_compensation: Option<OffsetT>,
}

impl RawDeltaSource<'_> {
    /// The C++ default constructor.
    pub fn new() -> Self {
        RawDeltaSource {
            raw_delta_skip: BufferSource::default(),
            raw_delta_diff: BufferSource::default(),
            copy_offset_compensation: Some(0),
        }
    }

    /// Accessor for the unit tests.
    pub fn raw_delta_skip(&self) -> BufferSource<'_> {
        self.raw_delta_skip
    }

    /// Accessor for the unit tests.
    pub fn raw_delta_diff(&self) -> BufferSource<'_> {
        self.raw_delta_diff
    }

    /// `Done()`.
    pub fn done(&self) -> bool {
        self.raw_delta_skip.empty() && self.raw_delta_diff.empty()
    }
}

impl Default for RawDeltaSource<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> RawDeltaSource<'a> {
    /// `Initialize`: reads the two streams from `source`.
    pub fn initialize(&mut self, source: &mut BufferSource<'a>) -> bool {
        let Some(raw_delta_skip) = parse_buffer(source) else {
            return false;
        };
        self.raw_delta_skip = raw_delta_skip;
        let Some(raw_delta_diff) = parse_buffer(source) else {
            return false;
        };
        self.raw_delta_diff = raw_delta_diff;
        true
    }

    /// `GetNext`: the next raw delta unit, or `None`.
    pub fn get_next(&mut self) -> Option<RawDeltaUnit> {
        if self.raw_delta_skip.empty() || self.raw_delta_diff.empty() {
            return None;
        }

        let copy_offset_diff = parse_var_uint::<u32>(&mut self.raw_delta_skip)?;
        let copy_offset = offset_add(self.copy_offset_compensation, i64::from(copy_offset_diff))?;

        // The byte is read as `int8_t`, so the bit pattern is kept.
        let diff = self.raw_delta_diff.get_value::<u8>()? as i8;

        // A 0 value for a delta.diff is invalid, since it has no meaning.
        if diff == 0 {
            return None;
        }

        // The compensation for the next offset takes into account the delta
        // encoding and the bias of -1.
        self.copy_offset_compensation = copy_offset.checked_add(1);
        self.copy_offset_compensation?;
        Some(RawDeltaUnit { copy_offset, diff })
    }
}

/// `ReferenceDeltaSource`: the reference deltas of an element.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReferenceDeltaSource<'a> {
    source: BufferSource<'a>,
}

impl<'a> ReferenceDeltaSource<'a> {
    /// `Initialize`: reads the stream from `source`.
    pub fn initialize(&mut self, source: &mut BufferSource<'a>) -> bool {
        match parse_buffer(source) {
            Some(stream) => {
                self.source = stream;
                true
            }
            None => false,
        }
    }

    /// `GetNext`: the next reference delta, or `None`.
    pub fn get_next(&mut self) -> Option<i32> {
        if self.source.empty() {
            return None;
        }
        parse_var_int::<i32>(&mut self.source)
    }

    /// `Done()`.
    pub fn done(&self) -> bool {
        self.source.empty()
    }

    /// Accessor for the unit tests.
    pub fn reference_delta(&self) -> BufferSource<'a> {
        self.source
    }
}

/// `TargetSource`: the additional targets of one pool.
#[derive(Clone, Copy, Debug)]
pub struct TargetSource<'a> {
    extra_targets: BufferSource<'a>,
    /// `target_compensation_`. `None` if the C++ `CheckedNumeric` is invalid.
    target_compensation: Option<OffsetT>,
}

impl TargetSource<'_> {
    /// The C++ default constructor.
    pub fn new() -> Self {
        TargetSource {
            extra_targets: BufferSource::default(),
            target_compensation: Some(0),
        }
    }

    /// Accessor for the unit tests.
    pub fn extra_targets(&self) -> BufferSource<'_> {
        self.extra_targets
    }

    /// `Done()`.
    pub fn done(&self) -> bool {
        self.extra_targets.empty()
    }
}

impl Default for TargetSource<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> TargetSource<'a> {
    /// `Initialize`: reads the stream from `source`.
    pub fn initialize(&mut self, source: &mut BufferSource<'a>) -> bool {
        match parse_buffer(source) {
            Some(stream) => {
                self.extra_targets = stream;
                true
            }
            None => false,
        }
    }

    /// `GetNext`: the next target, or `None`. The target is a valid offset, but
    /// the caller checks whether it lies in the image.
    pub fn get_next(&mut self) -> Option<OffsetT> {
        if self.extra_targets.empty() {
            return None;
        }

        let target_diff = parse_var_uint::<u32>(&mut self.extra_targets)?;
        let target = offset_add(self.target_compensation, i64::from(target_diff))?;

        // Compensation for the next target, with the delta encoding and the bias
        // of -1.
        self.target_compensation = target.checked_add(1);
        self.target_compensation?;
        Some(target)
    }
}

/// `PatchElementReader`: reads one patch element, which is the match, and the
/// streams that patch it.
#[derive(Clone, Debug)]
pub struct PatchElementReader<'a> {
    element_match: ElementMatch,

    // Cached sources.
    equivalences: EquivalenceSource<'a>,
    extra_data: ExtraDataSource<'a>,
    raw_delta: RawDeltaSource<'a>,
    reference_delta: ReferenceDeltaSource<'a>,
    extra_targets: BTreeMap<PoolTag, TargetSource<'a>>,
}

impl PatchElementReader<'_> {
    /// The C++ default constructor. The match has zero-length regions of the
    /// `Unknown` type until `initialize` sets it.
    pub fn new() -> Self {
        PatchElementReader {
            element_match: ElementMatch {
                old_element: Element::new(
                    BufferRegion { offset: 0, size: 0 },
                    ExecutableType::Unknown,
                ),
                new_element: Element::new(
                    BufferRegion { offset: 0, size: 0 },
                    ExecutableType::Unknown,
                ),
            },
            equivalences: EquivalenceSource::new(),
            extra_data: ExtraDataSource::default(),
            raw_delta: RawDeltaSource::new(),
            reference_delta: ReferenceDeltaSource::default(),
            extra_targets: BTreeMap::new(),
        }
    }

    /// The match of this element.
    pub fn element_match(&self) -> &ElementMatch {
        &self.element_match
    }

    /// The old element.
    pub fn old_element(&self) -> &Element {
        &self.element_match.old_element
    }

    /// The new element.
    pub fn new_element(&self) -> &Element {
        &self.element_match.new_element
    }

    /// A copy of the equivalence source.
    pub fn get_equivalence_source(&self) -> EquivalenceSource<'_> {
        self.equivalences
    }

    /// A copy of the extra data source.
    pub fn get_extra_data_source(&self) -> ExtraDataSource<'_> {
        self.extra_data
    }

    /// A copy of the raw delta source.
    pub fn get_raw_delta_source(&self) -> RawDeltaSource<'_> {
        self.raw_delta
    }

    /// A copy of the reference delta source.
    pub fn get_reference_delta_source(&self) -> ReferenceDeltaSource<'_> {
        self.reference_delta
    }

    /// A copy of the extra target source of `tag`, or an empty one if there is
    /// none.
    pub fn get_extra_target_source(&self, tag: PoolTag) -> TargetSource<'_> {
        self.extra_targets
            .get(&tag)
            .copied()
            .unwrap_or_else(TargetSource::new)
    }
}

impl Default for PatchElementReader<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> PatchElementReader<'a> {
    /// `Initialize`: reads the element from `source`, and checks the
    /// equivalences against it. Returns false if the data is malformed.
    pub fn initialize(
        &mut self,
        source: &mut BufferSource<'a>,
        disassemblers: &dyn Disassemblers,
    ) -> bool {
        let ok = parse_element_match(source, disassemblers, &mut self.element_match)
            && self.equivalences.initialize(source)
            && self.extra_data.initialize(source)
            && self.validate_equivalences_and_extra_data()
            && self.raw_delta.initialize(source)
            && self.reference_delta.initialize(source);
        if !ok {
            return false;
        }
        let Some(pool_count) = source.get_value::<u32>() else {
            return false;
        };
        for _ in 0..pool_count {
            let Some(pool_tag_value) = source.get_value::<u8>() else {
                return false;
            };
            let pool_tag = PoolTag::new(pool_tag_value);
            if pool_tag == NO_POOL_TAG {
                return false;
            }
            if self.extra_targets.contains_key(&pool_tag) {
                // Element already present.
                return false;
            }
            let mut target = TargetSource::new();
            if !target.initialize(source) {
                return false;
            }
            self.extra_targets.insert(pool_tag, target);
        }
        true
    }

    /// Checks that each "old" and "new" block of the equivalences lies in its
    /// image, that the blocks are in order, and that the amount of extra data
    /// is right.
    fn validate_equivalences_and_extra_data(&self) -> bool {
        let mut equivalences_copy = self.equivalences;

        let old_region_size = self.element_match.old_element.size;
        let new_region_size = self.element_match.new_element.size;

        // `CheckedNumeric<uint32_t>`: `None` once the sum overflows.
        let mut total_length: Option<u32> = Some(0);
        // Validate that each equivalence falls within the bounds of the element.
        let mut prev_dst_end: OffsetT = 0;
        while let Some(equivalence) = equivalences_copy.get_next() {
            if !range_is_bounded(equivalence.src_offset, equivalence.length, old_region_size)
                || !range_is_bounded(equivalence.dst_offset, equivalence.length, new_region_size)
            {
                return false;
            }
            if prev_dst_end > equivalence.dst_end() {
                return false;
            }
            prev_dst_end = equivalence.dst_end();
            total_length = total_length.and_then(|total| total.checked_add(equivalence.length));
        }
        let Some(total_length) = total_length else {
            return false;
        };
        let total_length = offset_to_usize(total_length);
        if self.element_match.new_element.size < total_length
            || self.extra_data.extra_data().size()
                != self.element_match.new_element.size - total_length
        {
            return false;
        }
        true
    }
}

/// `EnsemblePatchReader`: reads a Zucchini ensemble patch, which is a header
/// followed by a list of patch elements.
#[derive(Clone, Debug)]
pub struct EnsemblePatchReader<'a> {
    header: PatchHeader,
    elements: Vec<PatchElementReader<'a>>,
}

impl<'a> EnsemblePatchReader<'a> {
    /// Returns a reader for the patch in `buffer`, or `None` if the patch is
    /// malformed or unsupported, or if either header image size exceeds
    /// `OFFSET_BOUND`. The reader refers to the bytes in `buffer`, which must
    /// outlive it and stay unchanged.
    pub fn create(buffer: ConstBufferView<'a>, disassemblers: &dyn Disassemblers) -> Option<Self> {
        let mut source = BufferSource::new(buffer);
        let mut patch = Self::new();
        if !patch.initialize(&mut source, disassemblers) {
            return None;
        }
        Some(patch)
    }

    /// The C++ default constructor: an empty reader with a default header.
    pub fn new() -> Self {
        EnsemblePatchReader {
            header: PatchHeader::new(),
            elements: Vec::new(),
        }
    }

    /// Reads the patch in `source`, which must hold exactly one patch with no
    /// trailing bytes. Call it at most once, on a reader from [`Self::new`].
    /// Returns false if the patch is malformed or unsupported, or if either
    /// header image size exceeds `OFFSET_BOUND`. `source` may then be partly
    /// consumed, and the reader must not be used.
    pub fn initialize(
        &mut self,
        source: &mut BufferSource<'a>,
        disassemblers: &dyn Disassemblers,
    ) -> bool {
        let Some(header_bytes) = take_bytes::<{ PatchHeader::SIZE }>(source) else {
            return false;
        };
        self.header = PatchHeader::from_ne_bytes(&header_bytes);
        if self.header.magic != PatchHeader::MAGIC {
            return false;
        }
        if self.header.major_version != MAJOR_VERSION {
            return false;
        }
        if !is_image_size_valid(u64::from(self.header.old_size), "header.old_size")
            || !is_image_size_valid(u64::from(self.header.new_size), "header.new_size")
        {
            return false;
        }
        // `header_` is safe from this point on.

        let Some(element_count) = source.get_value::<u32>() else {
            return false;
        };

        let mut current_dst_offset: OffsetT = 0;
        for _ in 0..element_count {
            let mut element_patch = PatchElementReader::new();
            if !element_patch.initialize(source, disassemblers) {
                return false;
            }

            let old_fits = element_patch
                .old_element()
                .fits_in(offset_to_usize(self.header.old_size));
            let new_fits = element_patch
                .new_element()
                .fits_in(offset_to_usize(self.header.new_size));
            if !old_fits || !new_fits {
                return false;
            }

            if element_patch.new_element().begin_offset() != current_dst_offset {
                return false;
            }
            current_dst_offset = element_patch.new_element().end_offset();

            self.elements.push(element_patch);
        }
        if current_dst_offset != self.header.new_size {
            return false;
        }

        source.empty()
    }

    /// Checks the old image against the expected size and CRC32.
    pub fn check_old_file(&self, old_image: ConstBufferView<'_>) -> bool {
        usize::try_from(self.header.old_size).ok() == Some(old_image.size())
            && calculate_crc32(old_image.as_span()) == self.header.old_crc
    }

    /// Checks the new image against the expected size and CRC32.
    pub fn check_new_file(&self, new_image: ConstBufferView<'_>) -> bool {
        usize::try_from(self.header.new_size).ok() == Some(new_image.size())
            && calculate_crc32(new_image.as_span()) == self.header.new_crc
    }

    /// The header of the patch.
    pub fn header(&self) -> &PatchHeader {
        &self.header
    }

    /// The elements of the patch, in order of their new offset.
    pub fn elements(&self) -> &[PatchElementReader<'a>] {
        &self.elements
    }
}

impl Default for EnsemblePatchReader<'_> {
    fn default() -> Self {
        Self::new()
    }
}

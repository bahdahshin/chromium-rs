// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/patch_writer.h` and `patch_writer.cc`.
//!
//! The `*Sink` types collect the values of one stream, delta-encoded, and write
//! them to a [`BufferSink`] when asked. The C++ `DCHECK`s are `debug_assert!`s.
//!
//! The C++ `checked_cast`s are `CHECK`s, which stop the process. Here they make
//! the function return `false` (or `None` for [`EnsemblePatchWriter::from_images`]),
//! so that no panic can be reached from the data of the caller.

use std::collections::BTreeMap;

use chrome_installer_s2::patch_utils::{
    encode_var_int, encode_var_uint, PatchElementHeader, PatchHeader, RawDeltaUnit,
};
use components_segmentation_platform_s2::zucchini::crc32::calculate_crc32;
use components_segmentation_platform_s2::zucchini::version_info::{
    INVALID_VERSION, MAJOR_VERSION, MINOR_VERSION,
};
use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    Element, ElementMatch, Equivalence, ExecutableType, OffsetT, PoolTag, NO_POOL_TAG,
};
use components_zucchini_s1::buffer_sink::BufferSink;
use components_zucchini_s1::element_detection::{disassembler_version_of_type, Disassemblers};

/// `patch::SerializeElementMatch`: writes the header of `element_match` into
/// `sink`. Returns false if the match is not valid, has no disassembler, or
/// does not fit, or if there is not enough space.
pub fn serialize_element_match(
    element_match: &ElementMatch,
    disassemblers: &dyn Disassemblers,
    sink: &mut BufferSink<'_>,
) -> bool {
    if !element_match.is_valid() {
        return false;
    }
    let element_version = disassembler_version_of_type(disassemblers, element_match.exe_type());
    if element_version == INVALID_VERSION {
        return false;
    }

    let (Some(old_offset), Some(old_length), Some(new_offset), Some(new_length)) = (
        checked_offset(element_match.old_element.offset),
        checked_offset(element_match.old_element.size),
        checked_offset(element_match.new_element.offset),
        checked_offset(element_match.new_element.size),
    ) else {
        return false;
    };
    let element_header = PatchElementHeader {
        old_offset,
        old_length,
        new_offset,
        new_length,
        exe_type: element_match.exe_type() as u32,
        version: element_version,
    };

    sink.put_range(&element_header.to_ne_bytes())
}

/// Converts a `usize` to an `OffsetT`, if it fits.
fn checked_offset(value: usize) -> Option<OffsetT> {
    OffsetT::try_from(value).ok()
}

/// `patch::SerializedElementMatchSize`: the size of the header, whatever the
/// match.
pub fn serialized_element_match_size(_element_match: &ElementMatch) -> usize {
    PatchElementHeader::SIZE
}

/// `patch::SerializeBuffer`: writes a `u32` size and then the bytes of `buffer`.
/// Returns false if the size does not fit in a `u32`, or if there is not enough
/// space.
pub fn serialize_buffer(buffer: &[u8], sink: &mut BufferSink<'_>) -> bool {
    // `buffer.size()` is not a varint, to keep `serialized_buffer_size` simple.
    let Ok(size) = u32::try_from(buffer.len()) else {
        return false;
    };
    sink.put_value::<u32>(size) && sink.put_range(buffer)
}

/// `patch::SerializedBufferSize`: the size of `buffer` once serialized.
pub fn serialized_buffer_size(buffer: &[u8]) -> usize {
    std::mem::size_of::<u32>() + buffer.len()
}

/// `EquivalenceSink`: collects equivalences, given in order of `dst_offset`.
#[derive(Clone, Debug, Default)]
pub struct EquivalenceSink {
    /// Offset in the source, delta-encoded from the end of the last equivalence,
    /// as a signed varint.
    src_skip: Vec<u8>,
    /// Offset in the destination, delta-encoded from the end of the last
    /// equivalence, as an unsigned varint.
    dst_skip: Vec<u8>,
    /// Length of each equivalence, as an unsigned varint.
    copy_count: Vec<u8>,

    /// Last offset in the source.
    src_offset: OffsetT,
    /// Last offset in the destination.
    dst_offset: OffsetT,
}

impl EquivalenceSink {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The C++ constructor with the three streams already encoded. The offsets
    /// of the next equivalence start at zero, as in C++.
    pub fn from_streams(src_skip: Vec<u8>, dst_skip: Vec<u8>, copy_count: Vec<u8>) -> Self {
        EquivalenceSink {
            src_skip,
            dst_skip,
            copy_count,
            src_offset: 0,
            dst_offset: 0,
        }
    }

    /// `PutNext`: adds an equivalence. Equivalences must be given by increasing
    /// `dst_offset`.
    pub fn put_next(&mut self, equivalence: &Equivalence) {
        debug_assert!(equivalence.dst_offset >= self.dst_offset);
        // Unsigned values are ensured by the check above. The subtraction wraps,
        // as it does in C++, for negative values.
        let src_offset_diff = equivalence.src_offset.wrapping_sub(self.src_offset);
        encode_var_int(src_offset_diff as i32, &mut self.src_skip);

        encode_var_uint(
            equivalence.dst_offset.wrapping_sub(self.dst_offset),
            &mut self.dst_skip,
        );

        encode_var_uint(equivalence.length, &mut self.copy_count);

        self.src_offset = equivalence.src_offset.wrapping_add(equivalence.length);
        self.dst_offset = equivalence.dst_offset.wrapping_add(equivalence.length);
    }

    /// `SerializedSize`.
    pub fn serialized_size(&self) -> usize {
        serialized_buffer_size(&self.src_skip)
            + serialized_buffer_size(&self.dst_skip)
            + serialized_buffer_size(&self.copy_count)
    }

    /// `SerializeInto`.
    pub fn serialize_into(&self, sink: &mut BufferSink<'_>) -> bool {
        serialize_buffer(&self.src_skip, sink)
            && serialize_buffer(&self.dst_skip, sink)
            && serialize_buffer(&self.copy_count, sink)
    }
}

/// `ExtraDataSink`: collects the bytes that are not covered by an equivalence.
#[derive(Clone, Debug, Default)]
pub struct ExtraDataSink {
    extra_data: Vec<u8>,
}

impl ExtraDataSink {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The C++ constructor with the bytes already collected.
    pub fn from_bytes(extra_data: Vec<u8>) -> Self {
        ExtraDataSink { extra_data }
    }

    /// `PutNext`: appends the bytes of `region`.
    pub fn put_next(&mut self, region: ConstBufferView<'_>) {
        self.extra_data.extend_from_slice(region.as_span());
    }

    /// `SerializedSize`.
    pub fn serialized_size(&self) -> usize {
        serialized_buffer_size(&self.extra_data)
    }

    /// `SerializeInto`.
    pub fn serialize_into(&self, sink: &mut BufferSink<'_>) -> bool {
        serialize_buffer(&self.extra_data, sink)
    }
}

/// `RawDeltaSink`: collects the raw delta units, given in order of `copy_offset`.
#[derive(Clone, Debug, Default)]
pub struct RawDeltaSink {
    /// Copy offset, delta-encoded from the last delta, as an unsigned varint.
    raw_delta_skip: Vec<u8>,
    /// Bytewise difference.
    raw_delta_diff: Vec<u8>,

    /// The compensation for the next copy offset, which takes the delta encoding
    /// and the bias of -1 into account. The stored deltas are biased by -1, so a
    /// run of single-byte deltas is a run of zeros.
    copy_offset_compensation: OffsetT,
}

impl RawDeltaSink {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The C++ constructor with the two streams already encoded.
    pub fn from_streams(raw_delta_skip: Vec<u8>, raw_delta_diff: Vec<u8>) -> Self {
        RawDeltaSink {
            raw_delta_skip,
            raw_delta_diff,
            copy_offset_compensation: 0,
        }
    }

    /// `PutNext`: adds a delta unit. Deltas must be given by increasing
    /// `copy_offset`.
    pub fn put_next(&mut self, delta: &RawDeltaUnit) {
        debug_assert!(delta.copy_offset >= self.copy_offset_compensation);
        encode_var_uint(
            delta
                .copy_offset
                .wrapping_sub(self.copy_offset_compensation),
            &mut self.raw_delta_skip,
        );

        self.copy_offset_compensation = delta.copy_offset.wrapping_add(1);

        self.raw_delta_diff.push(delta.diff as u8);
    }

    /// `SerializedSize`.
    pub fn serialized_size(&self) -> usize {
        serialized_buffer_size(&self.raw_delta_skip) + serialized_buffer_size(&self.raw_delta_diff)
    }

    /// `SerializeInto`.
    pub fn serialize_into(&self, sink: &mut BufferSink<'_>) -> bool {
        serialize_buffer(&self.raw_delta_skip, sink) && serialize_buffer(&self.raw_delta_diff, sink)
    }
}

/// `ReferenceDeltaSink`: collects the reference deltas.
#[derive(Clone, Debug, Default)]
pub struct ReferenceDeltaSink {
    reference_delta: Vec<u8>,
}

impl ReferenceDeltaSink {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The C++ constructor with the stream already encoded.
    pub fn from_stream(reference_delta: Vec<u8>) -> Self {
        ReferenceDeltaSink { reference_delta }
    }

    /// `PutNext`: adds a reference delta, as a signed varint.
    pub fn put_next(&mut self, diff: i32) {
        encode_var_int(diff, &mut self.reference_delta);
    }

    /// `SerializedSize`.
    pub fn serialized_size(&self) -> usize {
        serialized_buffer_size(&self.reference_delta)
    }

    /// `SerializeInto`.
    pub fn serialize_into(&self, sink: &mut BufferSink<'_>) -> bool {
        serialize_buffer(&self.reference_delta, sink)
    }
}

/// `TargetSink`: collects the additional targets of one pool, in increasing
/// order.
#[derive(Clone, Debug, Default)]
pub struct TargetSink {
    /// Targets, delta-encoded and biased by 1, as unsigned varints.
    extra_targets: Vec<u8>,

    /// The compensation for the next target, which takes the delta encoding and
    /// the bias of -1 into account.
    target_compensation: OffsetT,
}

impl TargetSink {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The C++ constructor with the stream already encoded.
    pub fn from_stream(extra_targets: Vec<u8>) -> Self {
        TargetSink {
            extra_targets,
            target_compensation: 0,
        }
    }

    /// `PutNext`: adds a target. Targets must be given in increasing order.
    pub fn put_next(&mut self, target: OffsetT) {
        debug_assert!(target >= self.target_compensation);
        encode_var_uint(
            target.wrapping_sub(self.target_compensation),
            &mut self.extra_targets,
        );
        self.target_compensation = target.wrapping_add(1);
    }

    /// `SerializedSize`.
    pub fn serialized_size(&self) -> usize {
        serialized_buffer_size(&self.extra_targets)
    }

    /// `SerializeInto`.
    pub fn serialize_into(&self, sink: &mut BufferSink<'_>) -> bool {
        serialize_buffer(&self.extra_targets, sink)
    }
}

/// `PatchElementWriter`: writes one patch element. The streams are set one by one,
/// and all of them must be set before the element is serialized.
#[derive(Clone, Debug)]
pub struct PatchElementWriter {
    element_match: ElementMatch,
    equivalences: Option<EquivalenceSink>,
    extra_data: Option<ExtraDataSink>,
    raw_delta: Option<RawDeltaSink>,
    reference_delta: Option<ReferenceDeltaSink>,
    extra_targets: BTreeMap<PoolTag, TargetSink>,
}

impl PatchElementWriter {
    /// The C++ default constructor. The match has zero-length regions of the
    /// `Unknown` type.
    pub fn new() -> Self {
        Self::from_match(ElementMatch {
            old_element: Element::new(
                components_signin_s1::buffer_view::BufferRegion { offset: 0, size: 0 },
                ExecutableType::Unknown,
            ),
            new_element: Element::new(
                components_signin_s1::buffer_view::BufferRegion { offset: 0, size: 0 },
                ExecutableType::Unknown,
            ),
        })
    }

    /// The explicit constructor from a match.
    pub fn from_match(element_match: ElementMatch) -> Self {
        PatchElementWriter {
            element_match,
            equivalences: None,
            extra_data: None,
            raw_delta: None,
            reference_delta: None,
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

    /// Sets the equivalence stream. The previous one is replaced.
    pub fn set_equivalence_sink(&mut self, equivalences: EquivalenceSink) {
        self.equivalences = Some(equivalences);
    }

    /// Sets the extra data stream. The previous one is replaced.
    pub fn set_extra_data_sink(&mut self, extra_data: ExtraDataSink) {
        self.extra_data = Some(extra_data);
    }

    /// Sets the raw delta stream. The previous one is replaced.
    pub fn set_raw_delta_sink(&mut self, raw_delta: RawDeltaSink) {
        self.raw_delta = Some(raw_delta);
    }

    /// Sets the reference delta stream. The previous one is replaced.
    pub fn set_reference_delta_sink(&mut self, reference_delta: ReferenceDeltaSink) {
        self.reference_delta = Some(reference_delta);
    }

    /// Sets the additional targets of the pool `pool_tag`.
    ///
    /// The C++ uses `std::map::emplace`, which keeps an existing sink for the
    /// same pool. This port does the same.
    pub fn set_target_sink(&mut self, pool_tag: PoolTag, extra_targets: TargetSink) {
        debug_assert!(pool_tag != NO_POOL_TAG);
        self.extra_targets.entry(pool_tag).or_insert(extra_targets);
    }

    /// `SerializedSize`. A stream that was not set counts as empty here, and
    /// [`Self::serialize_into`] fails for it.
    pub fn serialized_size(&self) -> usize {
        let mut serialized_size = patch_element_header_size(&self.element_match)
            + self
                .equivalences
                .as_ref()
                .map_or(0, EquivalenceSink::serialized_size)
            + self
                .extra_data
                .as_ref()
                .map_or(0, ExtraDataSink::serialized_size)
            + self
                .raw_delta
                .as_ref()
                .map_or(0, RawDeltaSink::serialized_size)
            + self
                .reference_delta
                .as_ref()
                .map_or(0, ReferenceDeltaSink::serialized_size);

        serialized_size += std::mem::size_of::<u32>();
        for extra_symbols in self.extra_targets.values() {
            serialized_size += extra_symbols.serialized_size() + 1;
        }
        serialized_size
    }

    /// `SerializeInto`: writes the element to `sink`. Returns false if a stream
    /// was not set, or if the data does not fit or is malformed.
    pub fn serialize_into(
        &self,
        sink: &mut BufferSink<'_>,
        disassemblers: &dyn Disassemblers,
    ) -> bool {
        let (Some(equivalences), Some(extra_data), Some(raw_delta), Some(reference_delta)) = (
            self.equivalences.as_ref(),
            self.extra_data.as_ref(),
            self.raw_delta.as_ref(),
            self.reference_delta.as_ref(),
        ) else {
            return false;
        };
        let ok = serialize_element_match(&self.element_match, disassemblers, sink)
            && equivalences.serialize_into(sink)
            && extra_data.serialize_into(sink)
            && raw_delta.serialize_into(sink)
            && reference_delta.serialize_into(sink);
        if !ok {
            return false;
        }

        let Ok(count) = u32::try_from(self.extra_targets.len()) else {
            return false;
        };
        if !sink.put_value::<u32>(count) {
            return false;
        }
        for (pool_tag, extra_target_sink) in &self.extra_targets {
            if !sink.put_value::<u8>(pool_tag.value()) {
                return false;
            }
            if !extra_target_sink.serialize_into(sink) {
                return false;
            }
        }
        true
    }
}

impl Default for PatchElementWriter {
    fn default() -> Self {
        Self::new()
    }
}

/// `patch::SerializedElementMatchSize` as used by `PatchElementWriter`.
fn patch_element_header_size(element_match: &ElementMatch) -> usize {
    serialized_element_match_size(element_match)
}

/// `EnsemblePatchWriter`: writes a Zucchini ensemble patch, which is a header
/// followed by the patch elements.
#[derive(Clone, Debug)]
pub struct EnsemblePatchWriter {
    header: PatchHeader,
    elements: Vec<PatchElementWriter>,
    current_dst_offset: OffsetT,
}

impl EnsemblePatchWriter {
    /// The C++ constructor with a header. The version and magic must be valid.
    pub fn new(header: PatchHeader) -> Self {
        debug_assert_eq!(header.magic, PatchHeader::MAGIC);
        debug_assert_eq!(header.major_version, MAJOR_VERSION);
        debug_assert_eq!(header.minor_version, MINOR_VERSION);
        EnsemblePatchWriter {
            header,
            elements: Vec::new(),
            current_dst_offset: 0,
        }
    }

    /// The C++ constructor from the two images. It computes the header from them.
    /// Returns `None` if an image is too large for the `u32` sizes of the header.
    /// Callers check the image sizes with `is_image_size_valid` first.
    pub fn from_images(
        old_image: ConstBufferView<'_>,
        new_image: ConstBufferView<'_>,
    ) -> Option<Self> {
        let header = PatchHeader {
            magic: PatchHeader::MAGIC,
            major_version: MAJOR_VERSION,
            minor_version: MINOR_VERSION,
            old_size: u32::try_from(old_image.size()).ok()?,
            old_crc: calculate_crc32(old_image.as_span()),
            new_size: u32::try_from(new_image.size()).ok()?,
            new_crc: calculate_crc32(new_image.as_span()),
        };
        Some(EnsemblePatchWriter::new(header))
    }

    /// `ReserveElements`.
    pub fn reserve_elements(&mut self, count: usize) {
        self.elements.reserve(count);
    }

    /// `AddElement`: adds a patch element. Elements must be given in order of
    /// their location in the new image. Returns false if the end of the new
    /// element does not fit in an `OffsetT`, in which case nothing is added.
    pub fn add_element(&mut self, patch_element: PatchElementWriter) -> bool {
        let Some(end_offset) = element_end_offset(patch_element.new_element()) else {
            return false;
        };
        debug_assert_eq!(
            checked_offset(patch_element.new_element().offset),
            Some(self.current_dst_offset)
        );
        self.current_dst_offset = end_offset;
        self.elements.push(patch_element);
        true
    }

    /// `SerializedSize`.
    pub fn serialized_size(&self) -> usize {
        let mut serialized_size = PatchHeader::SIZE + std::mem::size_of::<u32>();
        for patch_element in &self.elements {
            serialized_size += patch_element.serialized_size();
        }
        serialized_size
    }

    /// `SerializeInto`: writes the patch to `sink`. Returns false if there is not
    /// enough space or an element cannot be written.
    pub fn serialize_into(
        &self,
        sink: &mut BufferSink<'_>,
        disassemblers: &dyn Disassemblers,
    ) -> bool {
        debug_assert_eq!(self.current_dst_offset, self.header.new_size);
        let Ok(count) = u32::try_from(self.elements.len()) else {
            return false;
        };
        let ok = sink.put_range(&self.header.to_ne_bytes()) && sink.put_value::<u32>(count);
        if !ok {
            return false;
        }

        for element in &self.elements {
            if !element.serialize_into(sink, disassemblers) {
                return false;
            }
        }
        true
    }

    /// `SerializeInto(MutableBufferView)`: writes the patch to `buffer`.
    pub fn serialize_into_buffer(
        &self,
        buffer: MutableBufferView<'_>,
        disassemblers: &dyn Disassemblers,
    ) -> bool {
        let mut sink = BufferSink::new(buffer);
        self.serialize_into(&mut sink, disassemblers)
    }
}

/// The begin and end offsets of an element, as `OffsetT`, if they fit.
fn element_end_offset(element: &Element) -> Option<OffsetT> {
    checked_offset(element.region().hi())
}

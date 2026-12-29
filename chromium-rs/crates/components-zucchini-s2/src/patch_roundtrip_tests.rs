// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Round trips of a patch through [`EnsemblePatchWriter`] and
//! [`EnsemblePatchReader`]. The C++ tests of these files are in
//! `patch_read_write_unittest.cc`, which is in no slice of this crate, so these
//! checks are the crate's own.

use chrome_installer_s2::patch_utils::{PatchHeader, RawDeltaUnit};
use components_signin_s1::buffer_view::BufferRegion;
use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::{
    Element, ElementMatch, Equivalence, ExecutableType, PoolTag,
};
use components_zucchini_s1::element_detection::{DisassemblerVersionInfo, Disassemblers};

use crate::patch_reader::EnsemblePatchReader;
use crate::patch_writer::{
    EnsemblePatchWriter, EquivalenceSink, ExtraDataSink, PatchElementWriter, RawDeltaSink,
    ReferenceDeltaSink, TargetSink,
};

/// Only the `NoOp` type is supported, at version 1. No disassembler is built.
struct NoOpDisassemblers;

impl Disassemblers for NoOpDisassemblers {
    fn supported(&self) -> Vec<DisassemblerVersionInfo> {
        vec![DisassemblerVersionInfo {
            exe_type: ExecutableType::NoOp,
            name: "NoOp",
            version: 1,
        }]
    }

    fn quick_detect(&self, _exe_type: ExecutableType, _image: ConstBufferView<'_>) -> bool {
        false
    }

    fn make<'a>(
        &self,
        _exe_type: ExecutableType,
        _image: ConstBufferView<'a>,
    ) -> Option<Box<dyn chrome_installer_s2::disassembler::Disassembler<'a> + 'a>> {
        None
    }
}

fn old_image() -> Vec<u8> {
    (0..64u8).collect()
}

fn new_image() -> Vec<u8> {
    let mut image: Vec<u8> = (100..164u8).collect();
    // Copy the first 16 bytes of the old image, and 30 bytes starting at old
    // offset 20 to new offset 24.
    image[..16].copy_from_slice(&old_image()[..16]);
    image[24..54].copy_from_slice(&old_image()[20..50]);
    image
}

fn element_match() -> ElementMatch {
    ElementMatch {
        old_element: Element::new(
            BufferRegion {
                offset: 0,
                size: 64,
            },
            ExecutableType::NoOp,
        ),
        new_element: Element::new(
            BufferRegion {
                offset: 0,
                size: 64,
            },
            ExecutableType::NoOp,
        ),
    }
}

/// Builds the serialized patch of one element covering the whole image.
fn build_patch(old: &[u8], new: &[u8]) -> Vec<u8> {
    let old_view = ConstBufferView::new(old);
    let new_view = ConstBufferView::new(new);
    let mut writer =
        EnsemblePatchWriter::from_images(old_view, new_view).expect("images are small");

    let mut element = PatchElementWriter::from_match(element_match());
    let mut equivalences = EquivalenceSink::new();
    equivalences.put_next(&Equivalence {
        src_offset: 0,
        dst_offset: 0,
        length: 16,
    });
    equivalences.put_next(&Equivalence {
        src_offset: 20,
        dst_offset: 24,
        length: 30,
    });
    element.set_equivalence_sink(equivalences);

    let mut extra = ExtraDataSink::new();
    extra.put_next(ConstBufferView::new(&new[16..24]));
    extra.put_next(ConstBufferView::new(&new[54..64]));
    element.set_extra_data_sink(extra);

    let mut raw = RawDeltaSink::new();
    raw.put_next(&RawDeltaUnit {
        copy_offset: 0,
        diff: 3,
    });
    element.set_raw_delta_sink(raw);
    element.set_reference_delta_sink(ReferenceDeltaSink::new());
    element.set_target_sink(PoolTag::new(7), {
        let mut targets = TargetSink::new();
        targets.put_next(5);
        targets.put_next(9);
        targets
    });

    assert!(writer.add_element(element));
    let mut bytes = vec![0u8; writer.serialized_size()];
    assert!(writer.serialize_into_buffer(MutableBufferView::new(&mut bytes), &NoOpDisassemblers));
    bytes
}

#[test]
fn write_then_read_back() {
    let old = old_image();
    let new = new_image();
    let bytes = build_patch(&old, &new);

    let reader = EnsemblePatchReader::create(ConstBufferView::new(&bytes), &NoOpDisassemblers)
        .expect("the patch is well formed");
    assert_eq!(reader.header().old_size, 64);
    assert_eq!(reader.header().new_size, 64);
    assert!(reader.check_old_file(ConstBufferView::new(&old)));
    assert!(reader.check_new_file(ConstBufferView::new(&new)));
    assert!(!reader.check_new_file(ConstBufferView::new(&old)));

    let [element] = reader.elements() else {
        panic!("one element");
    };
    assert_eq!(element.element_match(), &element_match());

    let mut equivalences = element.get_equivalence_source();
    assert_eq!(
        equivalences.get_next(),
        Some(Equivalence {
            src_offset: 0,
            dst_offset: 0,
            length: 16
        })
    );
    assert_eq!(
        equivalences.get_next(),
        Some(Equivalence {
            src_offset: 20,
            dst_offset: 24,
            length: 30
        })
    );
    assert_eq!(equivalences.get_next(), None);
    assert!(equivalences.done());

    // The extra data is the new image outside the two equivalences, in order.
    let new = new_image();
    let mut extra_expected = new[16..24].to_vec();
    extra_expected.extend_from_slice(&new[54..64]);
    let mut extra = element.get_extra_data_source();
    assert_eq!(
        extra.get_next(18).map(|view| view.as_span().to_vec()),
        Some(extra_expected)
    );
    assert!(extra.done());
    let mut raw = element.get_raw_delta_source();
    assert_eq!(
        raw.get_next(),
        Some(RawDeltaUnit {
            copy_offset: 0,
            diff: 3
        })
    );
    assert!(raw.done());

    let mut targets = element.get_extra_target_source(PoolTag::new(7));
    assert_eq!(targets.get_next(), Some(5));
    assert_eq!(targets.get_next(), Some(9));
    assert_eq!(targets.get_next(), None);
    assert!(targets.done());
    assert!(element.get_extra_target_source(PoolTag::new(8)).done());
}

#[test]
fn rejects_bad_magic_and_truncation() {
    let old = old_image();
    let new = new_image();
    let bytes = build_patch(&old, &new);

    let mut bad_magic = bytes.clone();
    bad_magic[0] ^= 0xff;
    assert!(
        EnsemblePatchReader::create(ConstBufferView::new(&bad_magic), &NoOpDisassemblers).is_none()
    );

    for len in 0..bytes.len() {
        let truncated = bytes.get(..len).unwrap_or_default();
        assert!(
            EnsemblePatchReader::create(ConstBufferView::new(truncated), &NoOpDisassemblers)
                .is_none(),
            "truncated to {len} bytes"
        );
    }
}

#[test]
fn header_round_trips_through_its_image() {
    let header = PatchHeader::new();
    assert_eq!(PatchHeader::from_ne_bytes(&header.to_ne_bytes()), header);
}

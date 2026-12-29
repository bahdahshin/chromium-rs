// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `ElementFinder` tests of `components/zucchini/element_detection_unittest.cc`.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView};
use components_signin_s1::image_utils::{Element, ExecutableType, OffsetT, OFFSET_BOUND};

use super::{
    disassembler_version_of_type, get_supported_disassemblers, DisassemblerVersionInfo,
    Disassemblers, ElementFinder,
};
use chrome_installer_s2::disassembler::Disassembler;
use components_segmentation_platform_s2::zucchini::version_info::INVALID_VERSION;

fn el(offset: usize, size: usize, exe_type: ExecutableType) -> Element {
    Element::new(BufferRegion { offset, size }, exe_type)
}

// Scans `buffer` with a detector that maps the byte value of each run to an
// executable type (1 -> Win32X86, 2 -> Win32X64). Returns all elements.
fn test_element_finder(buffer: &[u8], init_pos: OffsetT) -> Vec<Element> {
    let exe_map: HashMap<u8, ExecutableType> =
        HashMap::from([(1, ExecutableType::Win32X86), (2, ExecutableType::Win32X64)]);
    let detector = Box::new(move |region: ConstBufferView<'_>| -> Option<Element> {
        if region[0] != 0 {
            let mut length = 1;
            while length < region.size() && region[length] == region[0] {
                length += 1;
            }
            let exe_type = exe_map
                .get(&region[0])
                .copied()
                .unwrap_or(ExecutableType::Unknown);
            return Some(el(0, length, exe_type));
        }
        None
    });
    let mut finder = ElementFinder::new(ConstBufferView::new(buffer), detector, init_pos);
    let mut elements = Vec::new();
    while let Some(element) = finder.get_next() {
        elements.push(element);
    }
    elements
}

// Counts the calls that a detector that never finds an element gets.
fn count_detector_calls(view: ConstBufferView<'_>, init_pos: OffsetT) -> usize {
    let calls = Rc::new(Cell::new(0usize));
    let counter = Rc::clone(&calls);
    let detector = Box::new(move |region: ConstBufferView<'_>| -> Option<Element> {
        counter.set(counter.get() + 1);
        Some(el(0, region.size(), ExecutableType::NoOp))
    });
    let mut finder = ElementFinder::new(view, detector, init_pos);
    assert_eq!(None, finder.get_next());
    calls.get()
}

#[test]
fn element_finder_empty() {
    let buffer = vec![0u8; 10];
    let detector = Box::new(|_: ConstBufferView<'_>| -> Option<Element> { None });
    let mut finder = ElementFinder::new(ConstBufferView::new(&buffer), detector, 0);
    assert_eq!(None, finder.get_next());
}

#[test]
fn element_finder() {
    use ExecutableType::{Win32X64, Win32X86};
    assert_eq!(Vec::<Element>::new(), test_element_finder(&[], 0));
    assert_eq!(Vec::<Element>::new(), test_element_finder(&[0, 0], 0));
    assert_eq!(vec![el(0, 2, Win32X86)], test_element_finder(&[1, 1], 0));
    assert_eq!(
        vec![el(0, 2, Win32X86), el(2, 2, Win32X64)],
        test_element_finder(&[1, 1, 2, 2], 0)
    );
    assert_eq!(
        vec![el(1, 2, Win32X86)],
        test_element_finder(&[0, 1, 1, 0], 0)
    );
    assert_eq!(
        vec![el(1, 2, Win32X86), el(3, 3, Win32X64)],
        test_element_finder(&[0, 1, 1, 2, 2, 2], 0)
    );
    assert_eq!(
        vec![el(1, 2, Win32X86), el(4, 3, Win32X64)],
        test_element_finder(&[0, 1, 1, 0, 2, 2, 2], 0)
    );
    assert_eq!(
        vec![el(4, 3, Win32X64)],
        test_element_finder(&[0, 1, 1, 0, 2, 2, 2], 3)
    );
}

#[test]
fn element_finder_clamps_init_pos() {
    let buffer = vec![1u8; 10];
    assert_eq!(
        0,
        count_detector_calls(ConstBufferView::new(&buffer), OFFSET_BOUND)
    );
}

#[test]
fn element_finder_advances_past_zero_size_element() {
    let buffer = vec![0u8; 4];
    let calls = Rc::new(Cell::new(0usize));
    let counter = Rc::clone(&calls);
    let detector = Box::new(move |region: ConstBufferView<'_>| -> Option<Element> {
        counter.set(counter.get() + 1);
        if region.size() == 4 {
            return Some(el(0, 0, ExecutableType::NoOp));
        }
        None
    });
    let mut finder = ElementFinder::new(ConstBufferView::new(&buffer), detector, 0);
    let element = finder.get_next();
    assert_eq!(Some(el(0, 0, ExecutableType::NoOp)), element);
    assert_eq!(None, finder.get_next());
    assert_eq!(buffer.len(), calls.get());
}

#[test]
#[should_panic(expected = "does not fit")]
fn element_finder_rejects_out_of_bounds_element() {
    let buffer = vec![0u8; 4];
    let detector = Box::new(|region: ConstBufferView<'_>| -> Option<Element> {
        Some(el(0, region.size() + 1, ExecutableType::NoOp))
    });
    let mut finder = ElementFinder::new(ConstBufferView::new(&buffer), detector, 0);
    finder.get_next();
}

// Zeroed allocations are lazily mapped by the OS, so this does not touch
// two GiB of memory.
#[test]
fn element_finder_scans_at_offset_bound() {
    let buffer = vec![0u8; OFFSET_BOUND as usize];
    let calls = Rc::new(Cell::new(0usize));
    let counter = Rc::clone(&calls);
    let detector = Box::new(move |region: ConstBufferView<'_>| -> Option<Element> {
        counter.set(counter.get() + 1);
        assert_eq!(1, region.size());
        Some(el(0, 1, ExecutableType::NoOp))
    });
    let mut finder = ElementFinder::new(ConstBufferView::new(&buffer), detector, OFFSET_BOUND - 1);
    let element = finder.get_next();
    assert_eq!(
        Some(el((OFFSET_BOUND - 1) as usize, 1, ExecutableType::NoOp)),
        element
    );
    assert_eq!(None, finder.get_next());
    assert_eq!(1, calls.get());
}

#[test]
fn element_finder_rejects_oversized_image() {
    // One byte more than the bound. Zeroed allocations are lazily mapped.
    let buffer = vec![0u8; OFFSET_BOUND as usize + 1];
    assert_eq!(0, count_detector_calls(ConstBufferView::new(&buffer), 0));
    assert_eq!(
        0,
        count_detector_calls(ConstBufferView::new(&buffer), OFFSET_BOUND)
    );
}

// A caller's list of disassemblers, with no detection and no parsing. The C++
// test checks the concrete list; this checks the rules that hold for any list.
struct ListOnly(Vec<DisassemblerVersionInfo>);

impl Disassemblers for ListOnly {
    fn supported(&self) -> Vec<DisassemblerVersionInfo> {
        self.0.clone()
    }

    fn quick_detect(&self, _exe_type: ExecutableType, _image: ConstBufferView<'_>) -> bool {
        false
    }

    fn make<'a>(
        &self,
        _exe_type: ExecutableType,
        _image: ConstBufferView<'a>,
    ) -> Option<Box<dyn Disassembler<'a> + 'a>> {
        None
    }
}

#[test]
fn supported_disassemblers_list_rules() {
    let list = ListOnly(vec![
        DisassemblerVersionInfo {
            exe_type: ExecutableType::NoOp,
            name: "No-op (raw)",
            version: 1,
        },
        DisassemblerVersionInfo {
            exe_type: ExecutableType::Dex,
            name: "DEX",
            version: 2,
        },
    ]);
    let infos = get_supported_disassemblers(&list);
    assert_eq!(list.0, infos);

    let mut seen = std::collections::HashSet::new();
    for info in &infos {
        assert!(seen.insert(info.exe_type));
        assert!(!info.name.is_empty());
        assert_ne!(INVALID_VERSION, info.version);
    }
    assert_eq!(
        INVALID_VERSION,
        disassembler_version_of_type(&list, ExecutableType::Unknown)
    );
    assert_eq!(2, disassembler_version_of_type(&list, ExecutableType::Dex));
    assert!(seen.contains(&ExecutableType::NoOp));
}

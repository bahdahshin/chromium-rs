// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/element_detection.{h,cc}`.
//!
//! The concrete disassemblers (ELF, Win32, DEX, ZTF and the no-op one) are not
//! in any slice. The functions that choose among them take a `Disassemblers`
//! trait, which the caller implements. The rules that the C++ keeps in this file
//! are ported as they are: the detection order, the minimum program size, and
//! the lookup of versions.

use chrome_installer_s2::disassembler::Disassembler;
use components_segmentation_platform_s2::zucchini::version_info::INVALID_VERSION;
use components_signin_s1::buffer_view::{BufferRegion, ConstBufferView};
use components_signin_s1::image_utils::{Element, ExecutableType, OffsetT, OFFSET_BOUND};

/// `kMinProgramSize`: the smallest element that a disassembler may find.
pub const MIN_PROGRAM_SIZE: usize = 16;

/// `DisassemblerVersionInfo`: the type, the name and the version of one
/// disassembler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisassemblerVersionInfo {
    pub exe_type: ExecutableType,
    pub name: &'static str,
    pub version: u16,
}

/// The disassemblers that the caller provides, in place of the concrete classes.
pub trait Disassemblers {
    /// The disassemblers that are compiled in, as `GetSupportedDisassemblers()`
    /// lists them. Keep in sync with `make()`.
    fn supported(&self) -> Vec<DisassemblerVersionInfo>;

    /// `QuickDetect()` of the disassembler of `exe_type`. False if `exe_type` is
    /// not compiled in.
    fn quick_detect(&self, exe_type: ExecutableType, image: ConstBufferView<'_>) -> bool;

    /// `Disassembler::Make<D>(image)` for the disassembler of `exe_type`. `None`
    /// if the type is not compiled in or parsing fails.
    fn make<'a>(
        &self,
        exe_type: ExecutableType,
        image: ConstBufferView<'a>,
    ) -> Option<Box<dyn Disassembler<'a> + 'a>>;
}

/// The types that `make_disassembler_without_fallback()` tries, in order.
const DETECTION_ORDER: [ExecutableType; 8] = [
    ExecutableType::Win32X86,
    ExecutableType::Win32X64,
    ExecutableType::ElfX86,
    ExecutableType::ElfX64,
    ExecutableType::ElfAArch32,
    ExecutableType::ElfAArch64,
    ExecutableType::Dex,
    ExecutableType::Ztf,
];

/// `GetSupportedDisassemblers()`.
pub fn get_supported_disassemblers(
    disassemblers: &dyn Disassemblers,
) -> Vec<DisassemblerVersionInfo> {
    disassemblers.supported()
}

/// `MakeDisassemblerWithoutFallback()`: the first disassembler that detects
/// `image` and gives a program of at least `MIN_PROGRAM_SIZE` bytes. `None` if
/// there is none.
pub fn make_disassembler_without_fallback<'a>(
    disassemblers: &dyn Disassemblers,
    image: ConstBufferView<'a>,
) -> Option<Box<dyn Disassembler<'a> + 'a>> {
    for exe_type in DETECTION_ORDER {
        if !disassemblers.quick_detect(exe_type, image) {
            continue;
        }
        if let Some(disasm) = disassemblers.make(exe_type, image) {
            if disasm.size() >= MIN_PROGRAM_SIZE {
                return Some(disasm);
            }
        }
    }
    None
}

/// `MakeDisassemblerOfType()`: the disassembler of `exe_type`, if it parses
/// `image`.
pub fn make_disassembler_of_type<'a>(
    disassemblers: &dyn Disassemblers,
    image: ConstBufferView<'a>,
    exe_type: ExecutableType,
) -> Option<Box<dyn Disassembler<'a> + 'a>> {
    disassemblers.make(exe_type, image)
}

/// `DisassemblerVersionOfType()`: the version of the disassembler of `exe_type`,
/// or `INVALID_VERSION` if there is none.
pub fn disassembler_version_of_type(
    disassemblers: &dyn Disassemblers,
    exe_type: ExecutableType,
) -> u16 {
    disassemblers
        .supported()
        .iter()
        .find(|info| info.exe_type == exe_type)
        .map_or(INVALID_VERSION, |info| info.version)
}

/// `DetectElementFromDisassembler()`: the whole program of the first
/// disassembler that detects `image`.
pub fn detect_element_from_disassembler(
    disassemblers: &dyn Disassemblers,
    image: ConstBufferView<'_>,
) -> Option<Element> {
    let disasm = make_disassembler_without_fallback(disassemblers, image)?;
    Some(Element::new(
        BufferRegion {
            offset: 0,
            size: disasm.size(),
        },
        disasm.exe_type(),
    ))
}

/// The function that finds elements in an image: it is given a view that starts
/// at the current position, and returns the element at its start, if any. The
/// C++ `ElementDetector`.
pub type ElementDetector = Box<dyn for<'b> Fn(ConstBufferView<'b>) -> Option<Element>>;

/// Scans an image for elements, using a detector.
pub struct ElementFinder<'a> {
    image: ConstBufferView<'a>,
    detector: ElementDetector,
    pos: OffsetT,
}

impl<'a> ElementFinder<'a> {
    /// Scans `image` starting from `init_pos`. `init_pos` is clamped to the
    /// size of `image`. An image larger than `OFFSET_BOUND` is not scanned, and
    /// gives no elements.
    pub fn new(image: ConstBufferView<'a>, detector: ElementDetector, init_pos: OffsetT) -> Self {
        let image = if image.size() > OFFSET_BOUND as usize {
            ConstBufferView::new(&[])
        } else {
            image
        };
        let size = OffsetT::try_from(image.size()).unwrap_or(OffsetT::MAX);
        ElementFinder {
            image,
            detector,
            pos: init_pos.min(size),
        }
    }

    /// Scans for the next element with the detector. Returns the next element
    /// found, or `None` if no more element can be found.
    ///
    /// # Panics
    ///
    /// Panics if the detector returns an element that does not fit in the view
    /// that it was given (the C++ `CHECK`).
    pub fn get_next(&mut self) -> Option<Element> {
        while (self.pos as usize) < self.image.size() {
            let pos = self.pos as usize;
            let test_image = self.image.sub_view(BufferRegion {
                offset: pos,
                size: self.image.size() - pos,
            });
            if let Some(element) = (self.detector)(test_image) {
                // Defensive only: `detect_element_from_disassembler()` always
                // gives an element that fits. This check and the `+ 1` below guard
                // against a detector that gives an out-of-bounds or zero-size
                // element.
                assert!(
                    element.region().fits_in(test_image.size()),
                    "element does not fit in the image"
                );
                let shifted = Element::new(
                    BufferRegion {
                        offset: element.offset + pos,
                        size: element.size,
                    },
                    element.exe_type,
                );
                let end = (shifted.offset + shifted.size) as OffsetT;
                self.pos = end.max(self.pos.saturating_add(1));
                return Some(shifted);
            }
            self.pos += 1;
        }
        None
    }
}

#[cfg(test)]
mod tests;

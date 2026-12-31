// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/disassembler_no_op.{h,cc}`.

use chrome_installer_s2::disassembler::{Disassembler, DisassemblerBase, ReferenceGroup};
use components_signin_s1::buffer_view::ConstBufferView;
use components_signin_s1::image_utils::ExecutableType;

/// `DisassemblerNoOp`: a disassembler for any image. It finds no references.
#[derive(Clone, Debug, Default)]
pub struct DisassemblerNoOp<'a> {
    base: DisassemblerBase<'a>,
}

impl DisassemblerNoOp<'_> {
    /// `DisassemblerNoOp::kVersion`.
    pub const VERSION: u16 = 1;

    /// `DisassemblerNoOp()`: calls `Disassembler(1)`.
    pub fn new() -> Self {
        DisassemblerNoOp {
            base: DisassemblerBase::new(1),
        }
    }
}

impl<'a> Disassembler<'a> for DisassemblerNoOp<'a> {
    fn base(&self) -> &DisassemblerBase<'a> {
        &self.base
    }

    fn base_mut(&mut self) -> &mut DisassemblerBase<'a> {
        &mut self.base
    }

    /// `Parse`: keeps the whole image and always succeeds.
    fn parse(&mut self, image: ConstBufferView<'a>) -> bool {
        self.base.set_image(image);
        true
    }

    fn exe_type(&self) -> ExecutableType {
        ExecutableType::NoOp
    }

    fn exe_type_string(&self) -> String {
        "(Unknown)".to_string()
    }

    fn make_reference_groups(&self) -> Vec<ReferenceGroup<'a>> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_image_and_succeeds() {
        let data = [1u8, 2, 3, 4];
        let mut disassembler = DisassemblerNoOp::new();
        assert!(disassembler.parse(ConstBufferView::with_len(&data, data.len())));
        assert_eq!(disassembler.size(), 4);
        assert_eq!(disassembler.num_equivalence_iterations(), 1);
    }

    #[test]
    fn exe_type_and_string() {
        let disassembler = DisassemblerNoOp::new();
        assert_eq!(disassembler.exe_type(), ExecutableType::NoOp);
        assert_eq!(disassembler.exe_type_string(), "(Unknown)");
    }

    #[test]
    fn no_reference_groups() {
        let disassembler = DisassemblerNoOp::new();
        assert!(disassembler.make_reference_groups().is_empty());
    }

    #[test]
    fn version_is_one() {
        assert_eq!(DisassemblerNoOp::VERSION, 1);
    }
}

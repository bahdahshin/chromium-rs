// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/webnn_constant_operand.cc`.
//!
//! The class is ported in `services-webnn-s2`, with the rest of its header.
//! This file holds the constructor, which checks the length of the data.

use services_webnn_s2::operand_descriptor::OperandDescriptor;

pub use services_webnn_s2::webnn_constant_operand::WebNnConstantOperand;

/// `WebNNConstantOperand::descriptor()`.
pub fn descriptor(operand: &WebNnConstantOperand) -> &OperandDescriptor {
    operand.descriptor()
}

/// `WebNNConstantOperand::ByteSpan()`.
pub fn byte_span(operand: &WebNnConstantOperand) -> &[u8] {
    operand.byte_span()
}

/// `WebNNConstantOperand::TakeData()`.
pub fn take_data(operand: &mut WebNnConstantOperand) -> Box<[u8]> {
    operand.take_data()
}

/// `WebNNConstantOperand::SetData(data)`.
pub fn set_data(operand: &mut WebNnConstantOperand, data: Box<[u8]>) {
    operand.set_data(data);
}

/// `WebNNConstantOperand::WebNNConstantOperand(descriptor, data)`.
///
/// # Panics
///
/// Panics if the length of `data` is not the packed byte length of
/// `descriptor`, as the C++ `CHECK_EQ` does.
pub fn new_checked(descriptor: OperandDescriptor, data: Box<[u8]>) -> WebNnConstantOperand {
    assert_eq!(
        data.len(),
        descriptor.packed_byte_length(),
        "the data of a constant operand must match its descriptor"
    );
    WebNnConstantOperand::new(descriptor, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use services_webnn_s2::operand_descriptor::OperandDataType;

    #[test]
    fn constructor_keeps_the_descriptor_and_the_data() {
        // Four uint8 elements, so four bytes.
        let descriptor =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Uint8, &[2, 2], &[]);
        let constant = new_checked(descriptor, Box::new([1, 2, 3, 4]));
        assert_eq!(constant.descriptor().shape(), &[2, 2]);
        assert_eq!(constant.byte_span(), &[1, 2, 3, 4]);
    }

    #[test]
    #[should_panic(expected = "must match its descriptor")]
    fn constructor_checks_the_length() {
        let descriptor =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Uint8, &[2, 2], &[]);
        let _ = new_checked(descriptor, Box::new([1, 2, 3]));
    }
}

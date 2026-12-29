// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/webnn_constant_operand.h`, which no crate has. The
//! class is short, so the whole of it is ported here.
//!
//! The `base::HeapArray<uint8_t>` of the C++ is a `Box<[u8]>`.

use crate::operand_descriptor::OperandDescriptor;

/// `webnn::WebNNConstantOperand`: a constant operand, with its descriptor and
/// its bytes.
#[derive(Debug)]
pub struct WebNnConstantOperand {
    descriptor: OperandDescriptor,
    data: Box<[u8]>,
}

impl WebNnConstantOperand {
    /// `WebNNConstantOperand(descriptor, data)`: a constant from existing bytes.
    pub fn new(descriptor: OperandDescriptor, data: Box<[u8]>) -> Self {
        Self { descriptor, data }
    }

    /// `descriptor()`.
    pub fn descriptor(&self) -> &OperandDescriptor {
        &self.descriptor
    }

    /// `ByteSpan()`: the bytes of the constant.
    pub fn byte_span(&self) -> &[u8] {
        &self.data
    }

    /// `TakeData()`: moves the bytes out. The constant has no bytes afterwards.
    pub fn take_data(&mut self) -> Box<[u8]> {
        std::mem::take(&mut self.data)
    }

    /// `SetData(data)`.
    pub fn set_data(&mut self, data: Box<[u8]>) {
        self.data = data;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operand_descriptor::OperandDataType;

    #[test]
    fn take_data_leaves_the_constant_empty() {
        let descriptor =
            OperandDescriptor::unsafe_create_for_testing(OperandDataType::Uint8, &[3], &[]);
        let mut constant = WebNnConstantOperand::new(descriptor, Box::new([1, 2, 3]));
        assert_eq!(constant.byte_span(), &[1, 2, 3]);
        assert_eq!(&*constant.take_data(), &[1, 2, 3]);
        assert!(constant.byte_span().is_empty());
        constant.set_data(Box::new([9]));
        assert_eq!(constant.byte_span(), &[9]);
        assert_eq!(constant.descriptor().shape(), &[3]);
    }
}

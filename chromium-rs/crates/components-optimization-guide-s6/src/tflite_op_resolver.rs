// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/tflite_op_resolver.h` and `.cc`.
//!
//! The C++ class registers TFLite kernels with `AddBuiltin`. The kernels
//! themselves (`tflite::ops::builtin::Register_*`) are not in any crate. This
//! port keeps the table of registrations, with the operator and the range of
//! versions of each call, in the order of the C++ code. A caller that has a
//! TFLite binding maps each [`BuiltinOperator`] to its kernel.
//!
//! Differences from the C++:
//! - The C++ `MutableOpResolver` is not ported. [`TfliteOpResolver::builtins`]
//!   returns the calls that it would have made.
//! - The XNNPACK delegate creator is not called. The C++ adds it when the build
//!   has `BUILD_TFLITE_WITH_XNNPACK`, and the build flag is passed in as
//!   `build_tflite_with_xnnpack`. [`TfliteOpResolver::has_xnnpack_delegate`]
//!   reports whether the C++ would have added it.
//! - `AddBuiltin` without versions uses `min_version = max_version = 1`, the
//!   default of `MutableOpResolver::AddBuiltin`.

/// `tflite::BuiltinOperator`, for the operators that the resolver registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinOperator {
    Abs,
    HardSwish,
    Relu,
    ReluN1To1,
    Relu6,
    Tanh,
    Logistic,
    AveragePool2d,
    MaxPool2d,
    L2Pool2d,
    Conv2d,
    DepthwiseConv2d,
    Svdf,
    Rnn,
    BidirectionalSequenceRnn,
    UnidirectionalSequenceRnn,
    EmbeddingLookup,
    EmbeddingLookupSparse,
    FullyConnected,
    LshProjection,
    HashtableLookup,
    Softmax,
    Concatenation,
    Add,
    SpaceToBatchNd,
    BatchToSpaceNd,
    Mul,
    L2Normalization,
    LocalResponseNormalization,
    Lstm,
    BidirectionalSequenceLstm,
    UnidirectionalSequenceLstm,
    Pad,
    Padv2,
    Reshape,
    ResizeBilinear,
    ResizeNearestNeighbor,
    SkipGram,
    SpaceToDepth,
    DepthToSpace,
    Gather,
    Transpose,
    Mean,
    Div,
    Sub,
    Split,
    SplitV,
    Squeeze,
    StridedSlice,
    Exp,
    TopkV2,
    Log,
    LogSoftmax,
    Cast,
    Dequantize,
    Prelu,
    Maximum,
    Minimum,
    ArgMax,
    ArgMin,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    Floor,
    Ceil,
    Round,
    Neg,
    Select,
    SelectV2,
    Slice,
    Sin,
    Cos,
    TransposeConv,
    Tile,
    Sum,
    ReduceProd,
    ReduceMax,
    ReduceMin,
    ReduceAny,
    ExpandDims,
    SparseToDense,
    Equal,
    NotEqual,
    Sqrt,
    Rsqrt,
    Shape,
    Rank,
    Pow,
    FakeQuant,
    Pack,
    OneHot,
    LogicalOr,
    LogicalAnd,
    LogicalNot,
    Unpack,
    FloorDiv,
    Square,
    ZerosLike,
    FloorMod,
    Range,
    LeakyRelu,
    SquaredDifference,
    Fill,
    MirrorPad,
    Unique,
    ReverseV2,
    AddN,
    GatherNd,
    Where,
    Elu,
    ReverseSequence,
    MatrixDiag,
    Quantize,
    MatrixSetDiag,
    If,
    While,
    NonMaxSuppressionV4,
    NonMaxSuppressionV5,
    ScatterNd,
    Densify,
    SegmentSum,
    BatchMatmul,
    Gelu,
    RandomStandardNormal,
    RandomUniform,
    BroadcastTo,
    Cumsum,
    CallOnce,
    VarHandle,
    ReadVariable,
    AssignVariable,
}

/// One `AddBuiltin()` call: the operator, and the range of its versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinRegistration {
    pub op: BuiltinOperator,
    pub min_version: i32,
    pub max_version: i32,
}

/// The calls of the constructor, in the order of the C++ code.
const BUILTIN_REGISTRATIONS: &[BuiltinRegistration] = &[
    BuiltinRegistration {
        op: BuiltinOperator::Abs,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::HardSwish,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Relu,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReluN1To1,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Relu6,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Tanh,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Logistic,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::AveragePool2d,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::MaxPool2d,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::L2Pool2d,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Conv2d,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::DepthwiseConv2d,
        min_version: 1,
        max_version: 5,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Svdf,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Rnn,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::BidirectionalSequenceRnn,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::UnidirectionalSequenceRnn,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::EmbeddingLookup,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::EmbeddingLookupSparse,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::FullyConnected,
        min_version: 1,
        max_version: 12,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LshProjection,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::HashtableLookup,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Softmax,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Concatenation,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Add,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SpaceToBatchNd,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::BatchToSpaceNd,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Mul,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::L2Normalization,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LocalResponseNormalization,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Lstm,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::BidirectionalSequenceLstm,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::UnidirectionalSequenceLstm,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Pad,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Padv2,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Reshape,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ResizeBilinear,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ResizeNearestNeighbor,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SkipGram,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SpaceToDepth,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::DepthToSpace,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Gather,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Transpose,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Mean,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Div,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Sub,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Split,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SplitV,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Squeeze,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::StridedSlice,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Exp,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::TopkV2,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Log,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LogSoftmax,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Cast,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Dequantize,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Prelu,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Maximum,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Minimum,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ArgMax,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ArgMin,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Greater,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::GreaterEqual,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Less,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LessEqual,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Floor,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Ceil,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Round,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Neg,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Select,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SelectV2,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Slice,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Sin,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Cos,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::TransposeConv,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Tile,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Sum,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReduceProd,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReduceMax,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReduceMin,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReduceAny,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ExpandDims,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SparseToDense,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Equal,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::NotEqual,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Sqrt,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Rsqrt,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Shape,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Rank,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Pow,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::FakeQuant,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Pack,
        min_version: 1,
        max_version: 3,
    },
    BuiltinRegistration {
        op: BuiltinOperator::OneHot,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LogicalOr,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LogicalAnd,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LogicalNot,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Unpack,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::FloorDiv,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Square,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ZerosLike,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::FloorMod,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Range,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::LeakyRelu,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SquaredDifference,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Fill,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::MirrorPad,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Unique,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReverseV2,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::AddN,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::GatherNd,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Where,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Elu,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReverseSequence,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::MatrixDiag,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Quantize,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::MatrixSetDiag,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::If,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::While,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::NonMaxSuppressionV4,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::NonMaxSuppressionV5,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ScatterNd,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Densify,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::SegmentSum,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::BatchMatmul,
        min_version: 1,
        max_version: 4,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Gelu,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::RandomStandardNormal,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::RandomUniform,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::BroadcastTo,
        min_version: 1,
        max_version: 2,
    },
    BuiltinRegistration {
        op: BuiltinOperator::Cumsum,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::CallOnce,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::VarHandle,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::ReadVariable,
        min_version: 1,
        max_version: 1,
    },
    BuiltinRegistration {
        op: BuiltinOperator::AssignVariable,
        min_version: 1,
        max_version: 1,
    },
];

/// The calls of the C++ constructor that register builtin operators. `AddBuiltin`
/// without versions gives the range 1 to 1.
/// This resolver records the registrations: see the module documentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TfliteOpResolver {
    builtins: Vec<BuiltinRegistration>,
    xnnpack_delegate: bool,
}

impl TfliteOpResolver {
    /// `TFLiteOpResolver::TFLiteOpResolver()`. `build_tflite_with_xnnpack` is
    /// `BUILDFLAG(BUILD_TFLITE_WITH_XNNPACK)` of the build.
    pub fn new(build_tflite_with_xnnpack: bool) -> Self {
        Self {
            builtins: BUILTIN_REGISTRATIONS.to_vec(),
            xnnpack_delegate: build_tflite_with_xnnpack,
        }
    }

    /// The `AddBuiltin` calls, in order.
    pub fn builtins(&self) -> &[BuiltinRegistration] {
        &self.builtins
    }

    /// Whether the C++ constructor adds the XNNPACK delegate creator.
    pub fn has_xnnpack_delegate(&self) -> bool {
        self.xnnpack_delegate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_every_builtin_once() {
        let resolver = TfliteOpResolver::new(false);
        assert_eq!(resolver.builtins().len(), 132);
        let mut ops: Vec<BuiltinOperator> = resolver.builtins().iter().map(|r| r.op).collect();
        ops.sort_by_key(|op| format!("{op:?}"));
        ops.dedup();
        assert_eq!(ops.len(), 132);
    }

    #[test]
    fn versions_follow_the_calls() {
        let resolver = TfliteOpResolver::new(true);
        let find = |op| resolver.builtins().iter().find(|r| r.op == op).copied();
        // AddBuiltin(BuiltinOperator_RELU, ..., 1, 2)
        assert_eq!(
            find(BuiltinOperator::Relu),
            Some(BuiltinRegistration {
                op: BuiltinOperator::Relu,
                min_version: 1,
                max_version: 2
            })
        );
        // AddBuiltin(BuiltinOperator_ABS, Register_ABS()): no versions.
        assert_eq!(
            find(BuiltinOperator::Abs),
            Some(BuiltinRegistration {
                op: BuiltinOperator::Abs,
                min_version: 1,
                max_version: 1
            })
        );
        // AddBuiltin(BuiltinOperator_FAKE_QUANT, Register_FAKE_QUANT(), 1, 2)
        assert_eq!(
            find(BuiltinOperator::FakeQuant),
            Some(BuiltinRegistration {
                op: BuiltinOperator::FakeQuant,
                min_version: 1,
                max_version: 2
            })
        );
        // AddBuiltin(BuiltinOperator_FULLY_CONNECTED, ..., 1, 12)
        assert_eq!(
            find(BuiltinOperator::FullyConnected).map(|r| r.max_version),
            Some(12)
        );
    }

    #[test]
    fn xnnpack_flag_is_kept() {
        assert!(TfliteOpResolver::new(true).has_xnnpack_delegate());
        assert!(!TfliteOpResolver::new(false).has_xnnpack_delegate());
    }
}

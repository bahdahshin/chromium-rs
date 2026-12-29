// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/webnn_errors.{h,cc}`.
//!
//! The messages are the same text as in the C++. The C++ `CHECK` calls are
//! `assert!` calls, and the C++ `NOTREACHED()` calls are panics. Both are
//! documented on the functions that have them.

use services_webnn_s2::operand_descriptor::{OperandDataType, OperandDescriptor};
use services_webnn_s2::supported_data_types::SupportedDataTypes;
use services_webnn_s2::supported_tensors::{SupportedRanks, SupportedTensors};

use crate::data_type_limits::ALL_OPERAND_DATA_TYPES;

/// `webnn::ops`: the names of the operators, as WebNN spells them.
pub mod ops {
    /// `kArgMax`.
    pub const ARG_MAX: &str = "argMax";
    /// `kArgMin`.
    pub const ARG_MIN: &str = "argMin";
    /// `kBatchNormalization`.
    pub const BATCH_NORMALIZATION: &str = "batchNormalization";
    /// `kClamp`.
    pub const CLAMP: &str = "clamp";
    /// `kConcat`.
    pub const CONCAT: &str = "concat";
    /// `kCumulativeSum`.
    pub const CUMULATIVE_SUM: &str = "cumulativeSum";
    /// `kDequantizeLinear`.
    pub const DEQUANTIZE_LINEAR: &str = "dequantizeLinear";
    /// `kElu`.
    pub const ELU: &str = "elu";
    /// `kExpand`.
    pub const EXPAND: &str = "expand";
    /// `kGather`.
    pub const GATHER: &str = "gather";
    /// `kGatherElements`.
    pub const GATHER_ELEMENTS: &str = "gatherElements";
    /// `kGatherNd`.
    pub const GATHER_ND: &str = "gatherND";
    /// `kGelu`.
    pub const GELU: &str = "gelu";
    /// `kGemm`.
    pub const GEMM: &str = "gemm";
    /// `kGru`.
    pub const GRU: &str = "gru";
    /// `kGruCell`.
    pub const GRU_CELL: &str = "gruCell";
    /// `kHardSigmoid`.
    pub const HARD_SIGMOID: &str = "hardSigmoid";
    /// `kHardSwish`.
    pub const HARD_SWISH: &str = "hardSwish";
    /// `kInstanceNormalization`.
    pub const INSTANCE_NORMALIZATION: &str = "instanceNormalization";
    /// `kLayerNormalization`.
    pub const LAYER_NORMALIZATION: &str = "layerNormalization";
    /// `kLeakyRelu`.
    pub const LEAKY_RELU: &str = "leakyRelu";
    /// `kLinear`.
    pub const LINEAR: &str = "linear";
    /// `kLstm`.
    pub const LSTM: &str = "lstm";
    /// `kLstmCell`.
    pub const LSTM_CELL: &str = "lstmCell";
    /// `kMatmul`.
    pub const MATMUL: &str = "matmul";
    /// `kPad`.
    pub const PAD: &str = "pad";
    /// `kPrelu`.
    pub const PRELU: &str = "prelu";
    /// `kQuantizeLinear`.
    pub const QUANTIZE_LINEAR: &str = "quantizeLinear";
    /// `kRelu`.
    pub const RELU: &str = "relu";
    /// `kResample2d`.
    pub const RESAMPLE2D: &str = "resample2d";
    /// `kReshape`.
    pub const RESHAPE: &str = "reshape";
    /// `kReverse`.
    pub const REVERSE: &str = "reverse";
    /// `kScatterElements`.
    pub const SCATTER_ELEMENTS: &str = "scatterElements";
    /// `kScatterND`.
    pub const SCATTER_ND: &str = "scatterND";
    /// `kSigmoid`.
    pub const SIGMOID: &str = "sigmoid";
    /// `kSlice`.
    pub const SLICE: &str = "slice";
    /// `kSoftmax`.
    pub const SOFTMAX: &str = "softmax";
    /// `kSoftplus`.
    pub const SOFTPLUS: &str = "softplus";
    /// `kSoftsign`.
    pub const SOFTSIGN: &str = "softsign";
    /// `kSplit`.
    pub const SPLIT: &str = "split";
    /// `kTanh`.
    pub const TANH: &str = "tanh";
    /// `kTile`.
    pub const TILE: &str = "tile";
    /// `kTranspose`.
    pub const TRANSPOSE: &str = "transpose";
    /// `kTriangular`.
    pub const TRIANGULAR: &str = "triangular";
    /// `kWhere`.
    pub const WHERE: &str = "where";
    /// `kConv2d`.
    pub const CONV2D: &str = "conv2d";
    /// `kConvTranspose2d`.
    pub const CONV_TRANSPOSE2D: &str = "convTranspose2d";
    /// `kAdd`.
    pub const ADD: &str = "add";
    /// `kSub`.
    pub const SUB: &str = "sub";
    /// `kMul`.
    pub const MUL: &str = "mul";
    /// `kDiv`.
    pub const DIV: &str = "div";
    /// `kMax`.
    pub const MAX: &str = "max";
    /// `kMin`.
    pub const MIN: &str = "min";
    /// `kPow`.
    pub const POW: &str = "pow";
    /// `kEqual`.
    pub const EQUAL: &str = "equal";
    /// `kGreater`.
    pub const GREATER: &str = "greater";
    /// `kGreaterOrEqual`.
    pub const GREATER_OR_EQUAL: &str = "greaterOrEqual";
    /// `kLesser`.
    pub const LESSER: &str = "lesser";
    /// `kLesserOrEqual`.
    pub const LESSER_OR_EQUAL: &str = "lesserOrEqual";
    /// `kNotEqual`.
    pub const NOT_EQUAL: &str = "notEqual";
    /// `kLogicalAnd`.
    pub const LOGICAL_AND: &str = "logicalAnd";
    /// `kLogicalOr`.
    pub const LOGICAL_OR: &str = "logicalOr";
    /// `kLogicalXor`.
    pub const LOGICAL_XOR: &str = "logicalXor";
    /// `kAbs`.
    pub const ABS: &str = "abs";
    /// `kCeil`.
    pub const CEIL: &str = "ceil";
    /// `kCos`.
    pub const COS: &str = "cos";
    /// `kExp`.
    pub const EXP: &str = "exp";
    /// `kFloor`.
    pub const FLOOR: &str = "floor";
    /// `kLog`.
    pub const LOG: &str = "log";
    /// `kNeg`.
    pub const NEG: &str = "neg";
    /// `kRoundEven`.
    pub const ROUND_EVEN: &str = "roundEven";
    /// `kSign`.
    pub const SIGN: &str = "sign";
    /// `kSin`.
    pub const SIN: &str = "sin";
    /// `kTan`.
    pub const TAN: &str = "tan";
    /// `kIsNaN`.
    pub const IS_NAN: &str = "isNaN";
    /// `kIsInfinite`.
    pub const IS_INFINITE: &str = "isInfinite";
    /// `kLogicalNot`.
    pub const LOGICAL_NOT: &str = "logicalNot";
    /// `kIdentity`.
    pub const IDENTITY: &str = "identity";
    /// `kSqrt`.
    pub const SQRT: &str = "sqrt";
    /// `kErf`.
    pub const ERF: &str = "erf";
    /// `kReciprocal`.
    pub const RECIPROCAL: &str = "reciprocal";
    /// `kCast`.
    pub const CAST: &str = "cast";
    /// `kAveragePool2d`.
    pub const AVERAGE_POOL2D: &str = "averagePool2d";
    /// `kL2Pool2d`.
    pub const L2_POOL2D: &str = "l2Pool2d";
    /// `kMaxPool2d`.
    pub const MAX_POOL2D: &str = "maxPool2d";
    /// `kReduceL1`.
    pub const REDUCE_L1: &str = "reduceL1";
    /// `kReduceL2`.
    pub const REDUCE_L2: &str = "reduceL2";
    /// `kReduceLogSum`.
    pub const REDUCE_LOG_SUM: &str = "reduceLogSum";
    /// `kReduceLogSumExp`.
    pub const REDUCE_LOG_SUM_EXP: &str = "reduceLogSumExp";
    /// `kReduceMax`.
    pub const REDUCE_MAX: &str = "reduceMax";
    /// `kReduceMean`.
    pub const REDUCE_MEAN: &str = "reduceMean";
    /// `kReduceMin`.
    pub const REDUCE_MIN: &str = "reduceMin";
    /// `kReduceProduct`.
    pub const REDUCE_PRODUCT: &str = "reduceProduct";
    /// `kReduceSum`.
    pub const REDUCE_SUM: &str = "reduceSum";
    /// `kReduceSumSquare`.
    pub const REDUCE_SUM_SQUARE: &str = "reduceSumSquare";
}

/// The name that the input operands use, `kInputParam`.
const INPUT_PARAM: &str = "input";

/// `DataTypeToString`: the WebNN name of a data type.
pub fn data_type_to_string(data_type: OperandDataType) -> String {
    let name = match data_type {
        OperandDataType::Float32 => "float32",
        OperandDataType::Float16 => "float16",
        OperandDataType::Int32 => "int32",
        OperandDataType::Uint32 => "uint32",
        OperandDataType::Int8 => "int8",
        OperandDataType::Uint8 => "uint8",
        OperandDataType::Int64 => "int64",
        OperandDataType::Uint64 => "uint64",
        OperandDataType::Uint4 => "uint4",
        OperandDataType::Int4 => "int4",
    };
    name.to_string()
}

/// `SupportedDataTypesString`: ", must be one of [...]." The types are listed
/// in the order of the enum, as `base::EnumSet` iterates them.
fn supported_data_types_string(supported_types: SupportedDataTypes) -> String {
    let type_strings: Vec<String> = ALL_OPERAND_DATA_TYPES
        .iter()
        .copied()
        .filter(|data_type| supported_types.has(*data_type))
        .map(data_type_to_string)
        .collect();
    format!(", must be one of [{}].", type_strings.join(", "))
}

/// `SupportedRanksString`: ", must be in range [min, max]."
fn supported_ranks_string(supported_ranks: SupportedRanks) -> String {
    format!(
        ", must be in range [{}, {}].",
        supported_ranks.min, supported_ranks.max
    )
}

/// `NotSupportedTensorsError`. The caller has checked that the descriptor is
/// not supported, so one of the two checks must fail.
///
/// # Panics
///
/// Panics if the data type and the rank are both supported. This is the C++
/// `NOTREACHED()`.
fn not_supported_tensors_error(
    operand_kind: &str,
    operand_name: &str,
    descriptor: &OperandDescriptor,
    supported_tensors: SupportedTensors,
) -> String {
    let mut operand_str = format!(" for {operand_kind}");
    if !operand_name.is_empty() {
        operand_str.push_str(&format!(" named '{operand_name}'"));
    }

    if !supported_tensors.data_types.has(descriptor.data_type()) {
        return format!(
            "Unsupported data type {}{}{}",
            data_type_to_string(descriptor.data_type()),
            operand_str,
            supported_data_types_string(supported_tensors.data_types)
        );
    }

    if !supported_tensors.ranks.supports(descriptor.rank()) {
        return format!(
            "Unsupported rank {}{}{}",
            descriptor.rank(),
            operand_str,
            supported_ranks_string(supported_tensors.ranks)
        );
    }

    panic!("NOTREACHED: the descriptor is supported");
}

/// `NotSupportedArgumentTypeError`.
pub fn not_supported_argument_type_error(
    argument_name: &str,
    data_type: OperandDataType,
    supported_types: SupportedDataTypes,
) -> String {
    format!(
        "Unsupported data type {} for argument {}{}",
        data_type_to_string(data_type),
        argument_name,
        supported_data_types_string(supported_types)
    )
}

/// `NotSupportedArgumentError`.
///
/// # Panics
///
/// Panics if the data type and the rank are both supported. This is the C++
/// `NOTREACHED()`.
pub fn not_supported_argument_error(
    argument_name: &str,
    descriptor: &OperandDescriptor,
    supported_tensors: SupportedTensors,
) -> String {
    if !supported_tensors.data_types.has(descriptor.data_type()) {
        return not_supported_argument_type_error(
            argument_name,
            descriptor.data_type(),
            supported_tensors.data_types,
        );
    }

    if !supported_tensors.ranks.supports(descriptor.rank()) {
        return format!(
            "Unsupported rank {} for argument {}{}",
            descriptor.rank(),
            argument_name,
            supported_ranks_string(supported_tensors.ranks)
        );
    }

    panic!("NOTREACHED: the descriptor is supported");
}

/// `NotSupportedConstantError`.
///
/// # Panics
///
/// Panics if the descriptor is supported. See [`not_supported_argument_error`].
pub fn not_supported_constant_error(
    descriptor: &OperandDescriptor,
    supported_tensors: SupportedTensors,
) -> String {
    not_supported_tensors_error("constant", "", descriptor, supported_tensors)
}

/// `NotSupportedInputArgumentTypeError`.
pub fn not_supported_input_argument_type_error(
    data_type: OperandDataType,
    supported_types: SupportedDataTypes,
) -> String {
    not_supported_argument_type_error(INPUT_PARAM, data_type, supported_types)
}

/// `NotSupportedInputArgumentError`.
///
/// # Panics
///
/// Panics if the descriptor is supported. See [`not_supported_argument_error`].
pub fn not_supported_input_argument_error(
    descriptor: &OperandDescriptor,
    supported_tensors: SupportedTensors,
) -> String {
    not_supported_argument_error(INPUT_PARAM, descriptor, supported_tensors)
}

/// `NotSupportedInputError`.
///
/// # Panics
///
/// Panics if the descriptor is supported. See [`not_supported_argument_error`].
pub fn not_supported_input_error(
    input_name: &str,
    descriptor: &OperandDescriptor,
    supported_tensors: SupportedTensors,
) -> String {
    not_supported_tensors_error("input operand", input_name, descriptor, supported_tensors)
}

/// `NotSupportedOpOutputRankError`.
///
/// # Panics
///
/// Panics if `rank` is in `supported_ranks` (the C++ `CHECK`).
pub fn not_supported_op_output_rank_error(rank: u32, supported_ranks: SupportedRanks) -> String {
    assert!(
        !supported_ranks.supports(rank),
        "CHECK failed: the output rank is supported"
    );
    format!(
        "Unsupported rank {} for output{}",
        rank,
        supported_ranks_string(supported_ranks)
    )
}

/// `NotSupportedOpOutputTypeError`.
///
/// # Panics
///
/// Panics if `data_type` is in `supported_types` (the C++ `CHECK`).
pub fn not_supported_op_output_type_error(
    data_type: OperandDataType,
    supported_types: SupportedDataTypes,
) -> String {
    assert!(
        !supported_types.has(data_type),
        "CHECK failed: the output data type is supported"
    );
    format!(
        "Unsupported data type {} for output{}",
        data_type_to_string(data_type),
        supported_data_types_string(supported_types)
    )
}

/// `NotSupportedOutputError`.
///
/// # Panics
///
/// Panics if the descriptor is supported. See [`not_supported_argument_error`].
pub fn not_supported_output_error(
    output_name: &str,
    descriptor: &OperandDescriptor,
    supported_tensors: SupportedTensors,
) -> String {
    not_supported_tensors_error("output operand", output_name, descriptor, supported_tensors)
}

/// `NotSupportedMLTensorTypeError`.
pub fn not_supported_ml_tensor_type_error(
    data_type: OperandDataType,
    supported_types: SupportedDataTypes,
) -> String {
    format!(
        "Unsupported data type {} for MLTensor{}",
        data_type_to_string(data_type),
        supported_data_types_string(supported_types)
    )
}

/// `NotSupportedTensorSizeError`.
pub fn not_supported_tensor_size_error(byte_length: u64, size_limit: u64) -> String {
    format!("The tensor size {byte_length} exceeds the size limit {size_limit}")
}

/// `GetErrorLabelPrefix`: "[label] ", or "" for an empty label.
pub fn get_error_label_prefix(label: &str) -> String {
    if label.is_empty() {
        return String::new();
    }
    format!("[{label}] ")
}

/// `ErrorWithLabel`: the message with the label prefix.
pub fn error_with_label(label: &str, error_message: &str) -> String {
    format!("{}{}", get_error_label_prefix(label), error_message)
}

#[cfg(test)]
mod tests {
    use services_webnn_s2::supported_data_types::data_type_constraint;

    use super::*;

    #[test]
    fn data_type_names() {
        assert_eq!(data_type_to_string(OperandDataType::Float32), "float32");
        assert_eq!(data_type_to_string(OperandDataType::Float16), "float16");
        assert_eq!(data_type_to_string(OperandDataType::Uint4), "uint4");
        assert_eq!(data_type_to_string(OperandDataType::Int4), "int4");
    }

    #[test]
    fn op_names() {
        assert_eq!(ops::GATHER_ND, "gatherND");
        assert_eq!(ops::SCATTER_ND, "scatterND");
        assert_eq!(ops::IS_NAN, "isNaN");
        assert_eq!(ops::CONV_TRANSPOSE2D, "convTranspose2d");
    }

    #[test]
    fn supported_types_are_listed_in_enum_order() {
        let types =
            SupportedDataTypes::from_types(&[OperandDataType::Uint8, OperandDataType::Float32]);
        assert_eq!(
            supported_data_types_string(types),
            ", must be one of [float32, uint8]."
        );
    }

    #[test]
    fn supported_ranks_are_listed_as_a_range() {
        assert_eq!(
            supported_ranks_string(SupportedRanks { min: 1, max: 4 }),
            ", must be in range [1, 4]."
        );
    }

    #[test]
    fn op_output_type_error_message() {
        let message = not_supported_op_output_type_error(
            OperandDataType::Int64,
            data_type_constraint::K_FLOAT32,
        );
        assert_eq!(
            message,
            "Unsupported data type int64 for output, must be one of [float32]."
        );
    }

    #[test]
    fn op_output_rank_error_message() {
        let message = not_supported_op_output_rank_error(5, SupportedRanks::up_to(4));
        assert_eq!(
            message,
            "Unsupported rank 5 for output, must be in range [0, 4]."
        );
    }

    #[test]
    #[should_panic]
    fn op_output_rank_error_panics_when_supported() {
        let _ = not_supported_op_output_rank_error(2, SupportedRanks::up_to(4));
    }

    #[test]
    fn size_error_message() {
        assert_eq!(
            not_supported_tensor_size_error(10, 8),
            "The tensor size 10 exceeds the size limit 8"
        );
    }

    #[test]
    fn labels() {
        assert_eq!(get_error_label_prefix(""), "");
        assert_eq!(get_error_label_prefix("x"), "[x] ");
        assert_eq!(error_with_label("", "boom"), "boom");
        assert_eq!(error_with_label("gemm", "boom"), "[gemm] boom");
    }
}

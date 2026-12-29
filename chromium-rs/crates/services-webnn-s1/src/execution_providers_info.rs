// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/execution_providers_info.h`.

use chromium_mojom::services::webnn::public::mojom::webnn_device::Device;

use crate::package_version::PackageVersion;

/// Which devices an execution provider can compile offline for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfflineCompilationSupport {
    /// The supported device type.
    pub device_type: Device,
    /// Supported device IDs corresponding to the device type. An empty slice
    /// means all device IDs of `device_type` are supported.
    pub device_ids: &'static [u32],
}

pub mod internal {
    use super::OfflineCompilationSupport;
    use chromium_mojom::services::webnn::public::mojom::webnn_device::Device;

    pub const OPENVINO_OFFLINE_COMPILATION: &[OfflineCompilationSupport] =
        &[OfflineCompilationSupport {
            device_type: Device::kNpu,
            device_ids: &[
                0x643E, // Lunarlake
                0xB03E, // Pantherlake
                0xFD3E, // Wildcatlake
            ],
        }];

    pub const WEBGPU_OFFLINE_COMPILATION: &[OfflineCompilationSupport] =
        &[OfflineCompilationSupport {
            device_type: Device::kGpu,
            device_ids: &[],
        }];

    // The TensorRT-RTX EP only enumerates NVIDIA GPUs, so every GPU device it
    // exposes is supported. An empty `device_ids` slice means all device IDs
    // for this device type qualify.
    pub const NV_TENSORRT_RTX_OFFLINE_COMPILATION: &[OfflineCompilationSupport] =
        &[OfflineCompilationSupport {
            device_type: Device::kGpu,
            device_ids: &[],
        }];
}

pub const CPU_EXECUTION_PROVIDER: &str = "CPUExecutionProvider";
pub const DML_EXECUTION_PROVIDER: &str = "DmlExecutionProvider";
pub const MIGRAPHX_EXECUTION_PROVIDER: &str = "MIGraphXExecutionProvider";
pub const NV_TENSORRT_RTX_EXECUTION_PROVIDER: &str = "NvTensorRTRTXExecutionProvider";
pub const OPENVINO_EXECUTION_PROVIDER: &str = "OpenVINOExecutionProvider";
pub const QNN_EXECUTION_PROVIDER: &str = "QNNExecutionProvider";
pub const VITISAI_EXECUTION_PROVIDER: &str = "VitisAIExecutionProvider";
pub const WEBGPU_EXECUTION_PROVIDER: &str = "WebGpuExecutionProvider";

/// Workarounds that an execution provider needs in the graph builder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EpWorkarounds {
    /// By default ONNX Resize op supports any axes, but some EPs may only
    /// support NCHW layout. `ContextProperties.resample_2d_axes` will be
    /// updated to respect this limit.
    pub resample2d_limit_to_nchw: bool,
    /// By default ONNX Gather/GatherElements/GatherND/ScatterElements/ScatterND
    /// ops support negative indices, but some EPs do not support them. When
    /// set, the graph builder shifts negative indices to their equivalent
    /// non-negative value.
    pub gather_scatter_indices_require_nonnegative: bool,
    /// Some EPs mishandle a depthwise ConvTranspose with a depth multiplier
    /// greater than 1. When set, the graph builder rejects such a ConvTranspose
    /// with a NotSupportedError.
    pub conv_transpose2d_depthwise_multiplier_unsupported: bool,
    /// ONNX ConvTranspose `pads` may be larger than the effective filter
    /// extent. Some EPs mishandle such pads. When set, the graph builder
    /// rejects such a ConvTranspose with a NotSupportedError.
    pub conv_transpose2d_padding_beyond_filter_extent_unsupported: bool,
    /// The maximum supported effective (dilated) kernel size of a 1-D conv2d or
    /// convTranspose2d kernel, or `None` if unlimited. When set, the graph
    /// builder rejects such a conv2d or convTranspose2d whose effective kernel
    /// size exceeds it with a NotSupportedError.
    pub conv2d_max_single_channel_1d_kernel_size: Option<u32>,
    /// The OpenVINO NPU compiler mishandles an ONNX Not node whose input is
    /// computed only from constants. When set, the graph builder rejects a
    /// logicalNot or notEqual whose inputs are all computed only from
    /// constants. This is a conservative workaround.
    pub logical_not_constant_input_unsupported: bool,
    /// The OpenVINO NPU compiler does not correctly handle some conv2d, pool2d,
    /// reduce and pow operations whose inputs are computed only from constants.
    /// When set, the graph builder rejects such an operation with a broadcast
    /// base.
    pub constant_only_ops_unsupported: bool,
    /// Whether the EP may report the NPU driver version in legacy concatenated
    /// format (e.g., "1004404") instead of 4-part dot-separated format. This is
    /// a per-EP reporting format statement queried directly by
    /// IsNpuDriverVersionBlocked(), so it is intentionally not merged in
    /// `|=`.
    pub npu_concatenated_driver_version: bool,
}

impl std::ops::BitOrAssign for EpWorkarounds {
    /// Merges `other` into `self`. The minimum of two kernel size limits is
    /// kept. `npu_concatenated_driver_version` is not merged.
    fn bitor_assign(&mut self, other: Self) {
        self.resample2d_limit_to_nchw |= other.resample2d_limit_to_nchw;
        self.gather_scatter_indices_require_nonnegative |=
            other.gather_scatter_indices_require_nonnegative;
        self.conv_transpose2d_depthwise_multiplier_unsupported |=
            other.conv_transpose2d_depthwise_multiplier_unsupported;
        self.conv_transpose2d_padding_beyond_filter_extent_unsupported |=
            other.conv_transpose2d_padding_beyond_filter_extent_unsupported;
        if let Some(other_size) = other.conv2d_max_single_channel_1d_kernel_size {
            self.conv2d_max_single_channel_1d_kernel_size = Some(
                self.conv2d_max_single_channel_1d_kernel_size
                    .map_or(other_size, |size| size.min(other_size)),
            );
        }
        self.logical_not_constant_input_unsupported |= other.logical_not_constant_input_unsupported;
        self.constant_only_ops_unsupported |= other.constant_only_ops_unsupported;
    }
}

/// The format of the model produced by compiling a graph for an EP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompiledModelFormat {
    /// Not declared. A check in `KNOWN_EPS` requires every enabled EP to
    /// declare one of the others.
    #[default]
    None,
    /// The compiled result is wrapped in a single EPContext node. The GPU
    /// process validates that it is just a wrapper carrying at most one node,
    /// which must be an EPContext node.
    EpContext,
    /// The compiled result is an ordinary ONNX model, which is loaded as
    /// produced.
    FullGraph,
}

/// A key and value passed to the execution provider session configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionConfigEntry {
    pub key: &'static str,
    pub value: &'static str,
}

/// Static information about one execution provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EpInfo {
    pub min_package_version: PackageVersion,
    /// The vendor id of the hardware device used by the execution provider.
    pub vendor_id: u32,
    /// Whether the execution provider is enabled. Disabled execution providers
    /// can be enabled all at once via the `--webnn-ort-ignore-ep-blocklist`
    /// command line switch.
    pub enabled: bool,
    pub workarounds: EpWorkarounds,
    pub config_entries: &'static [SessionConfigEntry],
    /// The minimum driver versions required by the NPU device for this EP to
    /// work. Empty means no version check is needed.
    pub min_npu_driver_version: &'static str,
    /// Optional session config key for dumping models. Empty means the EP uses
    /// the default `SetOptimizedModelFilePath` approach.
    pub model_dump_config_key: &'static str,
    /// Environment config key naming the architecture this EP must compile
    /// for. Empty for an EP that resolves the target from the hardware it runs
    /// on.
    pub target_architecture_env_config_key: &'static str,
    /// Key whose value is the PCI device id, written as a hexadecimal string.
    pub hardware_device_id_env_config_key: &'static str,
    /// The format of the model produced by compiling a graph for this EP.
    pub compiled_model_format: CompiledModelFormat,
    /// The information of offline compilation support.
    pub offline_compilation_support: &'static [OfflineCompilationSupport],
}

const EP_INFO_DEFAULT: EpInfo = EpInfo {
    min_package_version: PackageVersion {
        major: 0,
        minor: 0,
        build: 0,
        revision: 0,
    },
    vendor_id: 0,
    enabled: false,
    workarounds: EpWorkarounds {
        resample2d_limit_to_nchw: false,
        gather_scatter_indices_require_nonnegative: false,
        conv_transpose2d_depthwise_multiplier_unsupported: false,
        conv_transpose2d_padding_beyond_filter_extent_unsupported: false,
        conv2d_max_single_channel_1d_kernel_size: None,
        logical_not_constant_input_unsupported: false,
        constant_only_ops_unsupported: false,
        npu_concatenated_driver_version: false,
    },
    config_entries: &[],
    min_npu_driver_version: "",
    model_dump_config_key: "",
    target_architecture_env_config_key: "",
    hardware_device_id_env_config_key: "",
    compiled_model_format: CompiledModelFormat::None,
    offline_compilation_support: &[],
};

const OPENVINO_LOAD_CONFIG_KEY: &str = "ep.openvinoexecutionprovider.load_config";
const OPENVINO_LOAD_CONFIG_VALUE: &str = r#"{
                            "GPU": {
                                "EXECUTION_MODE_HINT": "ACCURACY",
                                "INFERENCE_PRECISION_HINT": "dynamic"
                            },
                            "NPU": {
                                "EXECUTION_MODE_HINT": "ACCURACY",
                                "NPU_USE_NPUW": "NO",
                                "NPU_ALLOW_BYTECODE": "NO",
                                "NPU_COMPILER_DYNAMIC_QUANTIZATION": "YES"
                            }
                        }"#;

pub const KNOWN_EPS: &[(&str, EpInfo)] = &[
    // AMD
    (
        MIGRAPHX_EXECUTION_PROVIDER,
        EpInfo {
            min_package_version: PackageVersion {
                major: 1,
                minor: 8,
                build: 53,
                revision: 0,
            },
            vendor_id: 0x1002,
            enabled: false,
            ..EP_INFO_DEFAULT
        },
    ),
    // NVidia
    (
        NV_TENSORRT_RTX_EXECUTION_PROVIDER,
        EpInfo {
            min_package_version: PackageVersion {
                major: 0,
                minor: 0,
                build: 26,
                revision: 0,
            },
            vendor_id: 0x10de,
            // Kept disabled until the EP can compile inside the
            // Win32k-locked-down Compiler process. `min_package_version` must
            // be raised to the first package that does before enabling.
            enabled: false,
            target_architecture_env_config_key: "nv_target_sm",
            hardware_device_id_env_config_key: "nv_hardware_device_id",
            offline_compilation_support: internal::NV_TENSORRT_RTX_OFFLINE_COMPILATION,
            ..EP_INFO_DEFAULT
        },
    ),
    // Intel
    (
        OPENVINO_EXECUTION_PROVIDER,
        EpInfo {
            min_package_version: PackageVersion {
                major: 2,
                minor: 1080,
                build: 97,
                revision: 0,
            },
            vendor_id: 0x8086,
            enabled: true,
            workarounds: EpWorkarounds {
                resample2d_limit_to_nchw: true,
                gather_scatter_indices_require_nonnegative: true,
                conv_transpose2d_depthwise_multiplier_unsupported: true,
                conv_transpose2d_padding_beyond_filter_extent_unsupported: true,
                // The smallest maximum kernel size across Intel NPU
                // generations.
                conv2d_max_single_channel_1d_kernel_size: Some(11),
                logical_not_constant_input_unsupported: true,
                constant_only_ops_unsupported: true,
                // The OpenVINO EP currently reports NPU driver versions in
                // legacy concatenated format (e.g., "1004404").
                npu_concatenated_driver_version: true,
            },
            config_entries: &[SessionConfigEntry {
                key: OPENVINO_LOAD_CONFIG_KEY,
                value: OPENVINO_LOAD_CONFIG_VALUE,
            }],
            min_npu_driver_version: "32.0.100.4404",
            model_dump_config_key: "ep.openvinoexecutionprovider.dump_subgraphs",
            compiled_model_format: CompiledModelFormat::EpContext,
            offline_compilation_support: internal::OPENVINO_OFFLINE_COMPILATION,
            ..EP_INFO_DEFAULT
        },
    ),
    (
        QNN_EXECUTION_PROVIDER,
        EpInfo {
            min_package_version: PackageVersion {
                major: 2,
                minor: 2420,
                build: 40,
                revision: 0,
            },
            vendor_id: 0x4d4f4351,
            enabled: false,
            ..EP_INFO_DEFAULT
        },
    ),
    (
        VITISAI_EXECUTION_PROVIDER,
        EpInfo {
            min_package_version: PackageVersion {
                major: 1,
                minor: 8,
                build: 57,
                revision: 0,
            },
            vendor_id: 0x1022,
            enabled: false,
            ..EP_INFO_DEFAULT
        },
    ),
    (
        WEBGPU_EXECUTION_PROVIDER,
        EpInfo {
            min_package_version: PackageVersion {
                major: 0,
                minor: 6,
                build: 0,
                revision: 0,
            },
            vendor_id: 0,
            enabled: true,
            config_entries: &[
                SessionConfigEntry {
                    key: "ep.webgpuexecutionprovider.enableInt64",
                    value: "1",
                },
                SessionConfigEntry {
                    key: "ep.webgpuexecutionprovider.enableRobustness",
                    value: "1",
                },
            ],
            compiled_model_format: CompiledModelFormat::FullGraph,
            offline_compilation_support: internal::WEBGPU_OFFLINE_COMPILATION,
            ..EP_INFO_DEFAULT
        },
    ),
];

/// Returns the entry for `ep_name` in [`KNOWN_EPS`].
fn known_ep(ep_name: &str) -> Option<&'static EpInfo> {
    KNOWN_EPS
        .iter()
        .find(|(name, _)| *name == ep_name)
        .map(|(_, info)| info)
}

/// Returns the compiled model format of `ep_name`, or
/// [`CompiledModelFormat::None`] if the EP is not known.
pub fn ep_compiled_model_format(ep_name: &str) -> CompiledModelFormat {
    known_ep(ep_name).map_or(CompiledModelFormat::None, |info| info.compiled_model_format)
}

/// Returns the workarounds of `ep_name`, or no workarounds if the EP is not
/// known.
pub fn get_ep_workarounds_for_ep(ep_name: &str) -> EpWorkarounds {
    known_ep(ep_name).map_or(EpWorkarounds::default(), |info| info.workarounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_enabled_ep_declares_a_format() {
        for (name, info) in KNOWN_EPS {
            assert!(
                !info.enabled || info.compiled_model_format != CompiledModelFormat::None,
                "{name} is enabled without a compiled model format"
            );
        }
    }

    #[test]
    fn workarounds_merge_keeps_the_smaller_kernel_limit() {
        let mut merged = EpWorkarounds::default();
        merged |= EpWorkarounds {
            conv2d_max_single_channel_1d_kernel_size: Some(20),
            npu_concatenated_driver_version: true,
            ..EpWorkarounds::default()
        };
        merged |= EpWorkarounds {
            conv2d_max_single_channel_1d_kernel_size: Some(11),
            ..EpWorkarounds::default()
        };
        assert_eq!(merged.conv2d_max_single_channel_1d_kernel_size, Some(11));
        // Not merged by `|=`.
        assert!(!merged.npu_concatenated_driver_version);
        merged |= EpWorkarounds::default();
        assert_eq!(merged.conv2d_max_single_channel_1d_kernel_size, Some(11));
    }

    #[test]
    fn unknown_ep_has_no_format_or_workarounds() {
        assert_eq!(
            ep_compiled_model_format("NoSuchExecutionProvider"),
            CompiledModelFormat::None
        );
        assert_eq!(
            get_ep_workarounds_for_ep("NoSuchExecutionProvider"),
            EpWorkarounds::default()
        );
        assert_eq!(
            ep_compiled_model_format(OPENVINO_EXECUTION_PROVIDER),
            CompiledModelFormat::EpContext
        );
    }
}

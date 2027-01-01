// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/diagnostics_ui/backend/common/routine_properties.h` and `.cc`.
//!
//! The table has one entry for each [`RoutineType`], in the order of the enum. The
//! test checks that, as the C++ static assert does.

use crate::mojom_enums::{DiagnosticRoutineEnum, RoutineType};

/// `ash::diagnostics::RoutineProperties`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoutineProperties {
    /// `type`.
    pub routine_type: RoutineType,
    /// The name of the result histogram, without its prefix.
    pub metric_name: &'static str,
    /// The time the routine is expected to take, in seconds.
    pub duration_seconds: u32,
    /// The routine of cros_healthd that runs it. Not used by
    /// `GoogleServicesConnectivity`.
    pub healthd_type: DiagnosticRoutineEnum,
}

/// `kRoutineProperties`.
pub const ROUTINE_PROPERTIES: &[RoutineProperties] = &[
    RoutineProperties {
        routine_type: RoutineType::kBatteryCharge,
        metric_name: "BatteryChargeResult",
        duration_seconds: 30,
        healthd_type: DiagnosticRoutineEnum::kBatteryCharge,
    },
    RoutineProperties {
        routine_type: RoutineType::kBatteryDischarge,
        metric_name: "BatteryDischargeResult",
        duration_seconds: 30,
        healthd_type: DiagnosticRoutineEnum::kBatteryDischarge,
    },
    RoutineProperties {
        routine_type: RoutineType::kCpuCache,
        metric_name: "CpuCacheResult",
        duration_seconds: 60,
        healthd_type: DiagnosticRoutineEnum::kCpuCache,
    },
    RoutineProperties {
        routine_type: RoutineType::kCpuStress,
        metric_name: "CpuStressResult",
        duration_seconds: 60,
        healthd_type: DiagnosticRoutineEnum::kCpuStress,
    },
    RoutineProperties {
        routine_type: RoutineType::kCpuFloatingPoint,
        metric_name: "CpuFloatingPointResult",
        duration_seconds: 60,
        healthd_type: DiagnosticRoutineEnum::kFloatingPointAccuracy,
    },
    RoutineProperties {
        routine_type: RoutineType::kCpuPrime,
        metric_name: "CpuPrimeResult",
        duration_seconds: 60,
        healthd_type: DiagnosticRoutineEnum::kPrimeSearch,
    },
    RoutineProperties {
        routine_type: RoutineType::kMemory,
        metric_name: "MemoryResult",
        duration_seconds: 1000,
        healthd_type: DiagnosticRoutineEnum::kMemory,
    },
    RoutineProperties {
        routine_type: RoutineType::kLanConnectivity,
        metric_name: "LanConnectivityResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kLanConnectivity,
    },
    RoutineProperties {
        routine_type: RoutineType::kSignalStrength,
        metric_name: "SignalStrengthResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kSignalStrength,
    },
    RoutineProperties {
        routine_type: RoutineType::kGatewayCanBePinged,
        metric_name: "GatewayCanBePingedResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kGatewayCanBePinged,
    },
    RoutineProperties {
        routine_type: RoutineType::kHasSecureWiFiConnection,
        metric_name: "HasSecureWiFiConnectionResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kHasSecureWiFiConnection,
    },
    RoutineProperties {
        routine_type: RoutineType::kDnsResolverPresent,
        metric_name: "DnsResolverPresentResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kDnsResolverPresent,
    },
    RoutineProperties {
        routine_type: RoutineType::kDnsLatency,
        metric_name: "DnsLatencyResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kDnsLatency,
    },
    RoutineProperties {
        routine_type: RoutineType::kDnsResolution,
        metric_name: "DnsResolutionResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kDnsResolution,
    },
    RoutineProperties {
        routine_type: RoutineType::kCaptivePortal,
        metric_name: "CaptivePortalResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kCaptivePortal,
    },
    RoutineProperties {
        routine_type: RoutineType::kHttpFirewall,
        metric_name: "HttpFirewallResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kHttpFirewall,
    },
    RoutineProperties {
        routine_type: RoutineType::kHttpsFirewall,
        metric_name: "HttpsFirewallResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kHttpsFirewall,
    },
    RoutineProperties {
        routine_type: RoutineType::kHttpsLatency,
        metric_name: "HttpsLatencyResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kHttpsLatency,
    },
    RoutineProperties {
        routine_type: RoutineType::kArcHttp,
        metric_name: "ArcHttpResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kArcHttp,
    },
    RoutineProperties {
        routine_type: RoutineType::kArcPing,
        metric_name: "ArcPingResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kArcPing,
    },
    RoutineProperties {
        routine_type: RoutineType::kArcDnsResolution,
        metric_name: "ArcDnsResolutionResult",
        duration_seconds: 1,
        healthd_type: DiagnosticRoutineEnum::kArcDnsResolution,
    },
    // GoogleServicesConnectivity bypasses cros_healthd (uses
    // SystemRoutineControllerDelegate). healthd_type is kUnknown (unused)
    // and duration_seconds is 0 (no cros_healthd polling).
    RoutineProperties {
        routine_type: RoutineType::kGoogleServicesConnectivity,
        metric_name: "GoogleServicesConnectivityResult",
        duration_seconds: 0,
        healthd_type: DiagnosticRoutineEnum::kUnknown,
    },
];

/// `kRoutinePropertiesLength`.
pub const ROUTINE_PROPERTIES_LENGTH: usize = ROUTINE_PROPERTIES.len();

const _: () =
    assert!(ROUTINE_PROPERTIES_LENGTH == RoutineType::kGoogleServicesConnectivity as usize + 1);

/// `GetRoutineMetricName`.
pub fn get_routine_metric_name(routine_type: RoutineType) -> String {
    get_routine_properties(routine_type).metric_name.to_owned()
}

/// `GetExpectedRoutineDurationInSeconds`.
pub fn get_expected_routine_duration_in_seconds(routine_type: RoutineType) -> u32 {
    get_routine_properties(routine_type).duration_seconds
}

/// `GetRoutineProperties`. The entry of `routine_type`, which is in
/// [`ROUTINE_PROPERTIES`] for every value of the enum.
pub fn get_routine_properties(routine_type: RoutineType) -> &'static RoutineProperties {
    ROUTINE_PROPERTIES
        .iter()
        .find(|properties| properties.routine_type == routine_type)
        .unwrap_or_else(|| unreachable!("every RoutineType has an entry in ROUTINE_PROPERTIES"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routine_properties_list_up_to_date() {
        assert_eq!(
            ROUTINE_PROPERTIES_LENGTH,
            RoutineType::kGoogleServicesConnectivity as usize + 1
        );
        for (i, properties) in ROUTINE_PROPERTIES.iter().enumerate() {
            assert_eq!(i, properties.routine_type as usize);
        }
    }
}

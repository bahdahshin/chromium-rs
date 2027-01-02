// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/nearby/public/mojom/nearby_connections_mojom_traits.{h,cc}`:
//! the enum traits between `nearby::connections::mojom::LogSeverity` and
//! `nearby::api::LogMessage::Severity`.
//!
//! The mojom enum is `chromium_mojom`'s `LogSeverity`. The Nearby `Severity` is
//! the stand-in of `chrome_services_s3`, which has the values of the Nearby
//! header in the same order.
//!
//! Every value maps to a value of the other side, so the C++ `NOTREACHED`
//! branches are not needed.

use chrome_services_s3::sharing::nearby::platform::log_message::Severity;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::LogSeverity;

/// `EnumTraits::ToMojom`.
pub fn severity_to_mojom(input: Severity) -> LogSeverity {
    match input {
        Severity::Verbose => LogSeverity::kVerbose,
        Severity::Info => LogSeverity::kInfo,
        Severity::Warning => LogSeverity::kWarning,
        Severity::Error => LogSeverity::kError,
        Severity::Fatal => LogSeverity::kFatal,
    }
}

/// `EnumTraits::FromMojom`.
pub fn severity_from_mojom(input: LogSeverity) -> Severity {
    match input {
        LogSeverity::kVerbose => Severity::Verbose,
        LogSeverity::kInfo => Severity::Info,
        LogSeverity::kWarning => Severity::Warning,
        LogSeverity::kError => Severity::Error,
        LogSeverity::kFatal => Severity::Fatal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_severity_round_trips() {
        for severity in [
            Severity::Verbose,
            Severity::Info,
            Severity::Warning,
            Severity::Error,
            Severity::Fatal,
        ] {
            assert_eq!(severity, severity_from_mojom(severity_to_mojom(severity)));
        }
    }

    #[test]
    fn the_mojom_values_are_those_of_the_mojom_file() {
        // `nearby_connections_types.mojom`: kVerbose = -1, kInfo = 0, kWarning = 1,
        // kError = 2, kFatal = 3.
        assert_eq!(-1, LogSeverity::kVerbose as i32);
        assert_eq!(0, LogSeverity::kInfo as i32);
        assert_eq!(1, LogSeverity::kWarning as i32);
        assert_eq!(2, LogSeverity::kError as i32);
        assert_eq!(3, LogSeverity::kFatal as i32);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/cups_printer_status.h` and `.cc`.

use std::collections::BTreeSet;

use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use printing_s1::cups_printer_status_reason_ash::{
    CupsPrinterStatusReason as Reason, CupsPrinterStatusSeverity as Severity,
};

/// `chromeos::PrinterAuthenticationInfo`. Empty strings if not set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterAuthenticationInfo {
    /// URI of OAuth2 Authorization Server.
    pub oauth_server: String,
    /// OAuth2 scope.
    pub oauth_scope: String,
}

/// `CupsPrinterStatus::CupsPrinterStatusReason`: a reason and a severity. The
/// derived order compares the reason first, then the severity, as the C++
/// `operator<` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CupsPrinterStatusReason {
    reason: Reason,
    severity: Severity,
}

impl CupsPrinterStatusReason {
    /// Creates a reason with its severity.
    pub fn new(reason: Reason, severity: Severity) -> Self {
        Self { reason, severity }
    }

    /// `GetReason()`.
    pub fn get_reason(&self) -> Reason {
        self.reason
    }

    /// `GetSeverity()`.
    pub fn get_severity(&self) -> Severity {
        self.severity
    }
}

/// `chromeos::CupsPrinterStatus`.
#[derive(Clone, Debug, Default)]
pub struct CupsPrinterStatus {
    printer_id: String,
    status_reasons: BTreeSet<CupsPrinterStatusReason>,
    auth_info: PrinterAuthenticationInfo,
    timestamp: Time,
}

/// `CupsPrinterStatus::operator==`: two statuses are equal when their reasons
/// and authentication info are equal. The printer id and the timestamp are not
/// compared.
impl PartialEq for CupsPrinterStatus {
    fn eq(&self, other: &Self) -> bool {
        self.status_reasons == other.status_reasons && self.auth_info == other.auth_info
    }
}

impl Eq for CupsPrinterStatus {}

/// `base::Time::InMillisecondsFSinceUnixEpochIgnoringNull()`: null gives 0.
fn in_milliseconds_since_unix_epoch_ignoring_null(time: Time) -> f64 {
    if time.is_null() {
        return 0.0;
    }
    (time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0
}

impl CupsPrinterStatus {
    /// Creates an empty status for `printer_id`. `now` is the timestamp, which
    /// the C++ takes from `base::Time::Now()`.
    pub fn new(printer_id: &str, now: Time) -> Self {
        Self {
            printer_id: printer_id.to_string(),
            status_reasons: BTreeSet::new(),
            auth_info: PrinterAuthenticationInfo::default(),
            timestamp: now,
        }
    }

    /// `GetPrinterId()`.
    pub fn get_printer_id(&self) -> &str {
        &self.printer_id
    }

    /// `GetStatusReasons()`. The reasons are in sorted order.
    pub fn get_status_reasons(&self) -> &BTreeSet<CupsPrinterStatusReason> {
        &self.status_reasons
    }

    /// `GetAuthenticationInfo()`.
    pub fn get_authentication_info(&self) -> &PrinterAuthenticationInfo {
        &self.auth_info
    }

    /// `GetTimestamp()`.
    pub fn get_timestamp(&self) -> Time {
        self.timestamp
    }

    /// `AddStatusReason()`. A reason with the same severity that is already
    /// there is not added again.
    pub fn add_status_reason(&mut self, reason: Reason, severity: Severity) {
        self.status_reasons
            .insert(CupsPrinterStatusReason::new(reason, severity));
    }

    /// `SetAuthenticationInfo()`.
    pub fn set_authentication_info(&mut self, auth_info: PrinterAuthenticationInfo) {
        self.auth_info = auth_info;
    }

    /// `ConvertToValue()`: keys `printerId`, `timestamp` (milliseconds since
    /// the Unix epoch) and `statusReasons`, a list of `reason` and `severity`
    /// numbers.
    pub fn convert_to_value(&self) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "printerId".to_string(),
            Value::String(self.printer_id.clone()),
        );
        dict.insert(
            "timestamp".to_string(),
            Value::Double(in_milliseconds_since_unix_epoch_ignoring_null(
                self.timestamp,
            )),
        );
        let mut status_reasons = List::new();
        for reason in &self.status_reasons {
            let mut status_reason = Dict::new();
            status_reason.insert("reason".to_string(), Value::Int(reason.get_reason() as i32));
            status_reason.insert(
                "severity".to_string(),
                Value::Int(reason.get_severity() as i32),
            );
            status_reasons.push(Value::Dict(status_reason));
        }
        dict.insert("statusReasons".to_string(), Value::List(status_reasons));
        dict
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    type Reason = printing_s1::cups_printer_status_reason_ash::CupsPrinterStatusReason;
    type Severity = printing_s1::cups_printer_status_reason_ash::CupsPrinterStatusSeverity;

    /// The time of the tests, which the C++ tests get from a mock clock.
    fn test_now() -> Time {
        Time::from_time_t(1_700_000_000) + TimeDelta::from_millis(250)
    }

    #[test]
    fn create_cups_printer_status() {
        let status = CupsPrinterStatus::new("id", test_now());
        assert_eq!(status.get_printer_id(), "id");
        assert_eq!(status.get_timestamp(), test_now());
    }

    #[test]
    fn add_status_reasons() {
        let mut status = CupsPrinterStatus::new("id", test_now());
        status.add_status_reason(Reason::NoError, Severity::Report);
        status.add_status_reason(Reason::DoorOpen, Severity::Warning);
        assert_eq!(status.get_status_reasons().len(), 2);
        assert_eq!(status.get_printer_id(), "id");
        assert_eq!(status.get_timestamp(), test_now());
        // The set is sorted by reason, so DoorOpen (2) comes before NoError (5).
        let reasons: Vec<CupsPrinterStatusReason> =
            status.get_status_reasons().iter().copied().collect();
        assert_eq!(
            reasons,
            vec![
                CupsPrinterStatusReason::new(Reason::DoorOpen, Severity::Warning),
                CupsPrinterStatusReason::new(Reason::NoError, Severity::Report),
            ]
        );
    }

    #[test]
    fn same_reason_different_severity() {
        let mut status = CupsPrinterStatus::new("id", test_now());
        status.add_status_reason(Reason::DeviceError, Severity::Report);
        status.add_status_reason(Reason::DeviceError, Severity::Warning);
        assert_eq!(status.get_status_reasons().len(), 2);
        assert_eq!(status.get_printer_id(), "id");
        assert_eq!(status.get_timestamp(), test_now());
        let reasons: Vec<CupsPrinterStatusReason> =
            status.get_status_reasons().iter().copied().collect();
        assert_eq!(
            reasons,
            vec![
                CupsPrinterStatusReason::new(Reason::DeviceError, Severity::Report),
                CupsPrinterStatusReason::new(Reason::DeviceError, Severity::Warning),
            ]
        );
    }

    #[test]
    fn same_reason_same_severity() {
        let mut status = CupsPrinterStatus::new("id", test_now());
        status.add_status_reason(Reason::Paused, Severity::Error);
        status.add_status_reason(Reason::Paused, Severity::Error);
        assert_eq!(status.get_status_reasons().len(), 1);
        assert_eq!(status.get_printer_id(), "id");
        assert_eq!(status.get_timestamp(), test_now());
        let reasons: Vec<CupsPrinterStatusReason> =
            status.get_status_reasons().iter().copied().collect();
        assert_eq!(
            reasons,
            vec![CupsPrinterStatusReason::new(
                Reason::Paused,
                Severity::Error
            )]
        );
    }

    #[test]
    fn authentication_info_is_kept() {
        let mut status = CupsPrinterStatus::new("id", test_now());
        assert_eq!(
            status.get_authentication_info(),
            &PrinterAuthenticationInfo::default()
        );
        let info = PrinterAuthenticationInfo {
            oauth_server: "https://auth.example/".to_string(),
            oauth_scope: "print".to_string(),
        };
        status.set_authentication_info(info.clone());
        assert_eq!(status.get_authentication_info(), &info);
    }

    #[test]
    fn convert_to_value() {
        let mut status = CupsPrinterStatus::new("printerId", test_now());
        status.add_status_reason(Reason::DeviceError, Severity::Report);
        status.add_status_reason(Reason::Paused, Severity::Warning);
        let dict = status.convert_to_value();
        assert_eq!(
            dict.get("printerId"),
            Some(&Value::String("printerId".to_string()))
        );
        assert_eq!(
            dict.get("timestamp"),
            Some(&Value::Double(1_700_000_000_250.0))
        );
        let Some(Value::List(reasons)) = dict.get("statusReasons") else {
            panic!("statusReasons is a list");
        };
        assert_eq!(reasons.len(), 2);
        let expected_first = [
            ("reason", Reason::DeviceError as i32),
            ("severity", Severity::Report as i32),
        ];
        let expected_second = [
            ("reason", Reason::Paused as i32),
            ("severity", Severity::Warning as i32),
        ];
        for (value, expected) in reasons.iter().zip([expected_first, expected_second]) {
            let Value::Dict(entry) = value else {
                panic!("each reason is a dictionary");
            };
            for (key, number) in expected {
                assert_eq!(entry.get(key), Some(&Value::Int(number)));
            }
        }
    }

    #[test]
    fn equality_compares_reasons_and_authentication_only() {
        // The printer id and the timestamp are not compared, as in C++.
        let mut first = CupsPrinterStatus::new("a", test_now());
        let mut second = CupsPrinterStatus::new("b", test_now() + TimeDelta::from_millis(1));
        assert_eq!(first, second);
        first.add_status_reason(Reason::Paused, Severity::Error);
        assert_ne!(first, second);
        second.add_status_reason(Reason::Paused, Severity::Error);
        assert_eq!(first, second);
        second.set_authentication_info(PrinterAuthenticationInfo {
            oauth_server: "https://auth.example/".to_string(),
            oauth_scope: "print".to_string(),
        });
        assert_ne!(first, second);
    }

    #[test]
    fn convert_to_value_of_null_time_is_zero() {
        let status = CupsPrinterStatus::default();
        assert_eq!(
            status.convert_to_value().get("timestamp"),
            Some(&Value::Double(0.0))
        );
    }
}

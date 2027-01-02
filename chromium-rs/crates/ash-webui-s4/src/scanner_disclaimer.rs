// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/scanner/scanner_disclaimer.h` and `.cc`.

use components_prefs_s2::pref_service::PrefService;

/// `prefs::kScannerConsentDisclaimerAccepted` from `ash/constants/ash_pref_names.h`.
const SCANNER_CONSENT_DISCLAIMER_ACCEPTED: &str =
    "ash.capture_mode.sunfish_consent_disclaimer_accepted";
/// `prefs::kScannerEntryPointDisclaimerAckSmartActionsButton`.
const SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SMART_ACTIONS_BUTTON: &str =
    "ash.scanner.entry_point_disclaimer_ack.smart_actions_button";
/// `prefs::kScannerEntryPointDisclaimerAckSunfishSession`.
const SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SUNFISH_SESSION: &str =
    "ash.scanner.entry_point_disclaimer_ack.sunfish_session";

/// `ash::ScannerDisclaimerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScannerDisclaimerType {
    /// No disclaimer should be shown.
    None,
    /// The reminder disclaimer should be shown.
    Reminder,
    /// The full non-reminder disclaimer should be shown.
    Full,
}

/// `ash::ScannerEntryPoint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScannerEntryPoint {
    /// The smart actions button from a `BehaviorType::kDefault` capture mode
    /// session.
    SmartActionsButton,
    /// The start of a `BehaviorType::kSunfish` capture mode session.
    SunfishSession,
}

/// `AckPrefForEntryPoint()`: the pref that records the acknowledgement of an
/// entry point.
fn ack_pref_for_entry_point(entry_point: ScannerEntryPoint) -> &'static str {
    match entry_point {
        ScannerEntryPoint::SmartActionsButton => {
            SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SMART_ACTIONS_BUTTON
        }
        ScannerEntryPoint::SunfishSession => SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SUNFISH_SESSION,
    }
}

/// `GetScannerDisclaimerType()`: the full disclaimer until it is accepted, then
/// the reminder until the entry point is acknowledged, then none.
pub fn get_scanner_disclaimer_type(
    prefs: &PrefService,
    entry_point: ScannerEntryPoint,
) -> ScannerDisclaimerType {
    if !prefs.get_boolean(SCANNER_CONSENT_DISCLAIMER_ACCEPTED) {
        return ScannerDisclaimerType::Full;
    }
    if !prefs.get_boolean(ack_pref_for_entry_point(entry_point)) {
        return ScannerDisclaimerType::Reminder;
    }
    ScannerDisclaimerType::None
}

/// `SetScannerDisclaimerAcked()`: accepts the disclaimer and acknowledges
/// `entry_point`.
pub fn set_scanner_disclaimer_acked(prefs: &PrefService, entry_point: ScannerEntryPoint) {
    prefs.set_boolean(SCANNER_CONSENT_DISCLAIMER_ACCEPTED, true);
    prefs.set_boolean(ack_pref_for_entry_point(entry_point), true);
}

/// `SetAllScannerDisclaimersUnackedForTest()`: clears the acceptance and both
/// acknowledgements.
pub fn set_all_scanner_disclaimers_unacked_for_test(prefs: &PrefService) {
    prefs.set_boolean(SCANNER_CONSENT_DISCLAIMER_ACCEPTED, false);
    prefs.set_boolean(
        ack_pref_for_entry_point(ScannerEntryPoint::SmartActionsButton),
        false,
    );
    prefs.set_boolean(
        ack_pref_for_entry_point(ScannerEntryPoint::SunfishSession),
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pref_store::make_prefs_with;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use std::rc::Rc;

    /// `RegisterPrefs()`: three boolean prefs, each false by default.
    fn make_prefs() -> Rc<PrefService> {
        make_prefs_with(|registry| {
            for name in [
                SCANNER_CONSENT_DISCLAIMER_ACCEPTED,
                SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SMART_ACTIONS_BUTTON,
                SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SUNFISH_SESSION,
            ] {
                registry.register_preference(
                    name,
                    Value::Bool(false),
                    0,
                    RegisteredPrefType::Other,
                );
            }
        })
    }

    #[test]
    fn initial_values() {
        let prefs = make_prefs();
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SmartActionsButton),
            ScannerDisclaimerType::Full
        );
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::Full
        );
    }

    #[test]
    fn after_smart_actions_button_acknowledge() {
        let prefs = make_prefs();
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SmartActionsButton);
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SmartActionsButton),
            ScannerDisclaimerType::None
        );
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::Reminder
        );
    }

    #[test]
    fn after_sunfish_session_acknowledge() {
        let prefs = make_prefs();
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SunfishSession);
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SmartActionsButton),
            ScannerDisclaimerType::Reminder
        );
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::None
        );
    }

    #[test]
    fn after_smart_actions_button_then_sunfish_session_acknowledge() {
        let prefs = make_prefs();
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SmartActionsButton);
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SunfishSession);
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SmartActionsButton),
            ScannerDisclaimerType::None
        );
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::None
        );
    }

    #[test]
    fn after_sunfish_session_then_smart_actions_button_acknowledge() {
        let prefs = make_prefs();
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SunfishSession);
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SmartActionsButton);
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SmartActionsButton),
            ScannerDisclaimerType::None
        );
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::None
        );
    }

    #[test]
    fn acknowledge_is_idempotent() {
        let prefs = make_prefs();
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SmartActionsButton);
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SmartActionsButton);
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SmartActionsButton),
            ScannerDisclaimerType::None
        );
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::Reminder
        );
    }

    #[test]
    fn unacked_for_test_restores_full_disclaimer() {
        // Not in the C++ tests: checks `SetAllScannerDisclaimersUnackedForTest`.
        let prefs = make_prefs();
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SmartActionsButton);
        set_scanner_disclaimer_acked(&prefs, ScannerEntryPoint::SunfishSession);
        set_all_scanner_disclaimers_unacked_for_test(&prefs);
        assert_eq!(
            get_scanner_disclaimer_type(&prefs, ScannerEntryPoint::SunfishSession),
            ScannerDisclaimerType::Full
        );
    }
}

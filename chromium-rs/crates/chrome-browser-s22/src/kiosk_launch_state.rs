// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_launch_state.{h,cc}`.

use components_crash_s1::crash_key::CrashKeyString;

/// `kKioskLaunchStateCrashKey`: the name of the crash key.
pub const KIOSK_LAUNCH_STATE_CRASH_KEY: &str = "kiosk-launch-state";

/// The steps of a kiosk app launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KioskLaunchState {
    AttemptToLaunch,
    StartLaunch,
    LauncherStarted,
    LaunchFailed,
    AppWindowCreated,
    AppLaunchTimedOut,
}

/// `KioskLaunchStateToString`: the name of a launch step.
pub fn kiosk_launch_state_to_string(state: KioskLaunchState) -> &'static str {
    match state {
        KioskLaunchState::AttemptToLaunch => "attempt-to-launch",
        KioskLaunchState::StartLaunch => "start-launch",
        KioskLaunchState::LauncherStarted => "launcher-started",
        KioskLaunchState::LaunchFailed => "launch-failed",
        KioskLaunchState::AppWindowCreated => "app-window-created",
        KioskLaunchState::AppLaunchTimedOut => "app-launch-timed-out",
    }
}

/// The crash key that holds the launch step. It is the C++ function-local
/// `static` key, with a 32 byte limit.
static KIOSK_LAUNCH_STATE_KEY: CrashKeyString<32> =
    CrashKeyString::new(KIOSK_LAUNCH_STATE_CRASH_KEY);

/// `SetKioskLaunchStateCrashKey`: sets the crash key to the launch step.
pub fn set_kiosk_launch_state_crash_key(state: KioskLaunchState) {
    set_crash_key(&KIOSK_LAUNCH_STATE_KEY, state);
}

fn set_crash_key(key: &CrashKeyString<32>, state: KioskLaunchState) {
    key.set(kiosk_launch_state_to_string(state).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_names_each_state() {
        assert_eq!(
            kiosk_launch_state_to_string(KioskLaunchState::AttemptToLaunch),
            "attempt-to-launch"
        );
        assert_eq!(
            kiosk_launch_state_to_string(KioskLaunchState::StartLaunch),
            "start-launch"
        );
        assert_eq!(
            kiosk_launch_state_to_string(KioskLaunchState::LauncherStarted),
            "launcher-started"
        );
        assert_eq!(
            kiosk_launch_state_to_string(KioskLaunchState::LaunchFailed),
            "launch-failed"
        );
        assert_eq!(
            kiosk_launch_state_to_string(KioskLaunchState::AppWindowCreated),
            "app-window-created"
        );
        assert_eq!(
            kiosk_launch_state_to_string(KioskLaunchState::AppLaunchTimedOut),
            "app-launch-timed-out"
        );
    }

    #[test]
    fn crash_key_name_is_kiosk_launch_state() {
        assert_eq!(KIOSK_LAUNCH_STATE_CRASH_KEY, "kiosk-launch-state");
    }

    #[test]
    fn setting_the_crash_key_sets_it() {
        let key: CrashKeyString<32> = CrashKeyString::new(KIOSK_LAUNCH_STATE_CRASH_KEY);
        assert!(!key.is_set());
        set_crash_key(&key, KioskLaunchState::LaunchFailed);
        assert!(key.is_set());
    }
}

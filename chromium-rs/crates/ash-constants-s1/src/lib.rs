// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Feature flags and command-line switches of ChromeOS Ash.
//!
//! This crate ports the C++ files of `ash/constants`:
//!
//! - `ash_features.h` and `ash_features.cc`: [`ash_features`]
//! - `ash_switches.h` and `ash_switches.cc`: [`ash_switches`]
//!
//! The C++ reads the global feature list and the global command line. Here
//! both are passed in as arguments.
//!
//! ## Not ported
//!
//! - `ash_features.h` declares these features, but `ash_features.cc` does not
//!   define them, so their defaults are not known here: `kActiveSessionAuth`,
//!   `kBluetoothWbsDogfood`, `kBocaAudioForKiosk`, `kChromeboxUsbPassthroughLimit`,
//!   `kCrasSplitAlsaUsbInternal`, `kCrostiniDiskResizing`,
//!   `kDiacriticsUseReplaceSurroundingText`, `kEnableFilesAppCopyImage`,
//!   `kImeOptionsInSettings`, `kImeStylusHandwriting`, `kImeSystemEmojiPicker`,
//!   `kLauncherItemColorSync`, `kProjectorShowShortPseudoTranscript`,
//!   `kSuspendStateMachine` and `kUseLoginShelfWidget`. They are not defined
//!   here, and no function here reads them.
//! - `ash_features.h` declares these functions, but `ash_features.cc` does not
//!   define them, so they are not ported: `AreCaptureModeDemoToolsEnabled`,
//!   `AreImprovedScreenCaptureSettingsEnabled`, `IsAdjustSplitViewForVKEnabled`,
//!   `IsArcInputOverlayAlphaV2Enabled`, `IsBatteryChargeLimitAvailable`,
//!   `IsBocaCourseWorkMaterialApiEnabled`, `IsDeepLinkingEnabled`,
//!   `IsEapDefaultCasWithoutSubjectVerificationAllowed`,
//!   `IsEnrollmentNudgingForTestingEnabled`, `IsFastInkHostLowPriorityHintEnabled`,
//!   `IsFastPairHandshakeRefactorEnabled`, `IsFastPairSoftwareScanningEnabled`,
//!   `IsGameDashboardEnabled`, `IsHostnameSettingEnabled`,
//!   `IsInputNoiseCancellationUiEnabled`, `IsNotificationExperimentalShortTimeoutsEnabled`,
//!   `IsOobeRemoveShutdownButtonEnabled`, `IsPciguardUiEnabled`,
//!   `IsPickerUpdateEnabled`, `IsProjectorEnabled`,
//!   `IsSamlNotificationOnPasswordChangeSuccessEnabled`, `IsSimLockPolicyEnabled`,
//!   `IsStoreOwnerKeyInPrivateSlotEnabled`, `IsSunfishLensWebCopyTextEnabled`,
//!   `IsSunfishLensWebEnabled`, `IsSuspendStateMachineEnabled`,
//!   `ShouldMigrateOwnerKeyToPrivateSlot` and `ShouldOnlyShowNewShortcutApp`.
//! - `ash_switches.h` declares `IsScannerUpdateSecretKeyMatched` and
//!   `SetIgnoreScannerUpdateSecretKeyForTest`, but `ash_switches.cc` does not
//!   define them. They are not ported.
//!
//! ## Tests not ported
//!
//! - The C++ has no unit tests for these two files. The tests in this crate
//!   were written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The feature functions take a `FeatureList`, and the switch functions take
//!   a `CommandLine`. The C++ reads the global ones.
//! - `GOOGLE_CHROME_BRANDING` is taken as off, which is the open-source Chromium
//!   build. The branded code paths return the C++ result for an unbranded build.
//! - `base::TimeDeltaFromString` is not in chromium-base, so it is written in
//!   `ash_features` as `time_delta_from_string`.
//! - Integer and floating-point feature parameters, and the value of
//!   `--ash-contextual-nudges-interval`, follow `base::StringToInt` and
//!   `base::StringToDouble`, including which spellings they reject. A rejected
//!   value gives the default.

pub mod ash_features;
pub mod ash_switches;

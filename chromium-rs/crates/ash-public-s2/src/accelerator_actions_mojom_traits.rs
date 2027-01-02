// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/public/mojom/accelerator_actions_mojom_traits.h` and `.cc`.
//!
//! `EnumTraits` converts between `AcceleratorAction` and the mojom enum. Both ways
//! are one-to-one, so no value is refused.

use ash_public_s1::accelerator_actions::AcceleratorAction;

use crate::mojom_enums::AcceleratorAction as MojomAcceleratorAction;

/// `mojo::EnumTraits<ash::mojom::AcceleratorAction, ash::AcceleratorAction>`.
pub struct EnumTraits;

impl EnumTraits {
    /// `ToMojom`.
    pub fn to_mojom(accelerator_action: AcceleratorAction) -> MojomAcceleratorAction {
        match accelerator_action {
            AcceleratorAction::AccessibilityAction => MojomAcceleratorAction::kAccessibilityAction,
            AcceleratorAction::BrightnessDown => MojomAcceleratorAction::kBrightnessDown,
            AcceleratorAction::BrightnessUp => MojomAcceleratorAction::kBrightnessUp,
            AcceleratorAction::CycleBackwardMru => MojomAcceleratorAction::kCycleBackwardMru,
            AcceleratorAction::CycleForwardMru => MojomAcceleratorAction::kCycleForwardMru,
            AcceleratorAction::CycleSameAppWindowsBackward => {
                MojomAcceleratorAction::kCycleSameAppWindowsBackward
            }
            AcceleratorAction::CycleSameAppWindowsForward => {
                MojomAcceleratorAction::kCycleSameAppWindowsForward
            }
            AcceleratorAction::DesksActivateDeskLeft => {
                MojomAcceleratorAction::kDesksActivateDeskLeft
            }
            AcceleratorAction::DesksActivateDeskRight => {
                MojomAcceleratorAction::kDesksActivateDeskRight
            }
            AcceleratorAction::DesksMoveActiveItemLeft => {
                MojomAcceleratorAction::kDesksMoveActiveItemLeft
            }
            AcceleratorAction::DesksMoveActiveItemRight => {
                MojomAcceleratorAction::kDesksMoveActiveItemRight
            }
            AcceleratorAction::DesksNewDesk => MojomAcceleratorAction::kDesksNewDesk,
            AcceleratorAction::DesksRemoveCurrentDesk => {
                MojomAcceleratorAction::kDesksRemoveCurrentDesk
            }
            AcceleratorAction::DesksActivate0 => MojomAcceleratorAction::kDesksActivate0,
            AcceleratorAction::DesksActivate1 => MojomAcceleratorAction::kDesksActivate1,
            AcceleratorAction::DesksActivate2 => MojomAcceleratorAction::kDesksActivate2,
            AcceleratorAction::DesksActivate3 => MojomAcceleratorAction::kDesksActivate3,
            AcceleratorAction::DesksActivate4 => MojomAcceleratorAction::kDesksActivate4,
            AcceleratorAction::DesksActivate5 => MojomAcceleratorAction::kDesksActivate5,
            AcceleratorAction::DesksActivate6 => MojomAcceleratorAction::kDesksActivate6,
            AcceleratorAction::DesksActivate7 => MojomAcceleratorAction::kDesksActivate7,
            AcceleratorAction::DesksToggleAssignToAllDesks => {
                MojomAcceleratorAction::kDesksToggleAssignToAllDesks
            }
            AcceleratorAction::DisableCapsLock => MojomAcceleratorAction::kDisableCapsLock,
            AcceleratorAction::EnableSelectToSpeak => MojomAcceleratorAction::kEnableSelectToSpeak,
            AcceleratorAction::EnableOrToggleDictation => {
                MojomAcceleratorAction::kEnableOrToggleDictation
            }
            AcceleratorAction::Exit => MojomAcceleratorAction::kExit,
            AcceleratorAction::FocusCameraPreview => MojomAcceleratorAction::kFocusCameraPreview,
            AcceleratorAction::FocusNextPane => MojomAcceleratorAction::kFocusNextPane,
            AcceleratorAction::FocusPreviousPane => MojomAcceleratorAction::kFocusPreviousPane,
            AcceleratorAction::FocusShelf => MojomAcceleratorAction::kFocusShelf,
            AcceleratorAction::FocusPip => MojomAcceleratorAction::kFocusPip,
            AcceleratorAction::KeyboardBacklightToggle => {
                MojomAcceleratorAction::kKeyboardBacklightToggle
            }
            AcceleratorAction::KeyboardBrightnessDown => {
                MojomAcceleratorAction::kKeyboardBrightnessDown
            }
            AcceleratorAction::KeyboardBrightnessUp => {
                MojomAcceleratorAction::kKeyboardBrightnessUp
            }
            AcceleratorAction::LaunchApp0 => MojomAcceleratorAction::kLaunchApp0,
            AcceleratorAction::LaunchApp1 => MojomAcceleratorAction::kLaunchApp1,
            AcceleratorAction::LaunchApp2 => MojomAcceleratorAction::kLaunchApp2,
            AcceleratorAction::LaunchApp3 => MojomAcceleratorAction::kLaunchApp3,
            AcceleratorAction::LaunchApp4 => MojomAcceleratorAction::kLaunchApp4,
            AcceleratorAction::LaunchApp5 => MojomAcceleratorAction::kLaunchApp5,
            AcceleratorAction::LaunchApp6 => MojomAcceleratorAction::kLaunchApp6,
            AcceleratorAction::LaunchApp7 => MojomAcceleratorAction::kLaunchApp7,
            AcceleratorAction::LaunchLastApp => MojomAcceleratorAction::kLaunchLastApp,
            AcceleratorAction::LockPressed => MojomAcceleratorAction::kLockPressed,
            AcceleratorAction::LockReleased => MojomAcceleratorAction::kLockReleased,
            AcceleratorAction::LockScreen => MojomAcceleratorAction::kLockScreen,
            AcceleratorAction::MagnifierZoomIn => MojomAcceleratorAction::kMagnifierZoomIn,
            AcceleratorAction::MagnifierZoomOut => MojomAcceleratorAction::kMagnifierZoomOut,
            AcceleratorAction::MediaFastForward => MojomAcceleratorAction::kMediaFastForward,
            AcceleratorAction::MediaNextTrack => MojomAcceleratorAction::kMediaNextTrack,
            AcceleratorAction::MediaPause => MojomAcceleratorAction::kMediaPause,
            AcceleratorAction::MediaPlay => MojomAcceleratorAction::kMediaPlay,
            AcceleratorAction::MediaPlayPause => MojomAcceleratorAction::kMediaPlayPause,
            AcceleratorAction::MediaPrevTrack => MojomAcceleratorAction::kMediaPrevTrack,
            AcceleratorAction::MediaRewind => MojomAcceleratorAction::kMediaRewind,
            AcceleratorAction::MediaStop => MojomAcceleratorAction::kMediaStop,
            AcceleratorAction::MicrophoneMuteToggle => {
                MojomAcceleratorAction::kMicrophoneMuteToggle
            }
            AcceleratorAction::MoveActiveWindowBetweenDisplays => {
                MojomAcceleratorAction::kMoveActiveWindowBetweenDisplays
            }
            AcceleratorAction::NewIncognitoWindow => MojomAcceleratorAction::kNewIncognitoWindow,
            AcceleratorAction::NewTab => MojomAcceleratorAction::kNewTab,
            AcceleratorAction::NewWindow => MojomAcceleratorAction::kNewWindow,
            AcceleratorAction::OpenCalculator => MojomAcceleratorAction::kOpenCalculator,
            AcceleratorAction::OpenCrosh => MojomAcceleratorAction::kOpenCrosh,
            AcceleratorAction::OpenDiagnostics => MojomAcceleratorAction::kOpenDiagnostics,
            AcceleratorAction::OpenFeedbackPage => MojomAcceleratorAction::kOpenFeedbackPage,
            AcceleratorAction::OpenFileManager => MojomAcceleratorAction::kOpenFileManager,
            AcceleratorAction::OpenGetHelp => MojomAcceleratorAction::kOpenGetHelp,
            AcceleratorAction::PasteClipboardHistoryPlainText => {
                MojomAcceleratorAction::kPasteClipboardHistoryPlainText
            }
            AcceleratorAction::PowerPressed => MojomAcceleratorAction::kPowerPressed,
            AcceleratorAction::PowerReleased => MojomAcceleratorAction::kPowerReleased,
            AcceleratorAction::PrintUiHierarchies => MojomAcceleratorAction::kPrintUiHierarchies,
            AcceleratorAction::PrivacyScreenToggle => MojomAcceleratorAction::kPrivacyScreenToggle,
            AcceleratorAction::RestoreTab => MojomAcceleratorAction::kRestoreTab,
            AcceleratorAction::RotateScreen => MojomAcceleratorAction::kRotateScreen,
            AcceleratorAction::RotateWindow => MojomAcceleratorAction::kRotateWindow,
            AcceleratorAction::ScaleUiDown => MojomAcceleratorAction::kScaleUiDown,
            AcceleratorAction::ScaleUiReset => MojomAcceleratorAction::kScaleUiReset,
            AcceleratorAction::ScaleUiUp => MojomAcceleratorAction::kScaleUiUp,
            AcceleratorAction::ShowEmojiPicker => MojomAcceleratorAction::kShowEmojiPicker,
            AcceleratorAction::ToggleImeMenuBubble => MojomAcceleratorAction::kToggleImeMenuBubble,
            AcceleratorAction::ToggleQuickInsert => MojomAcceleratorAction::kToggleQuickInsert,
            AcceleratorAction::ShowShortcutViewer => MojomAcceleratorAction::kShowShortcutViewer,
            AcceleratorAction::ToggleStylusTools => MojomAcceleratorAction::kToggleStylusTools,
            AcceleratorAction::ShowTaskManager => MojomAcceleratorAction::kShowTaskManager,
            AcceleratorAction::StartAssistant => MojomAcceleratorAction::kStartAssistant,
            AcceleratorAction::StopScreenRecording => MojomAcceleratorAction::kStopScreenRecording,
            AcceleratorAction::Suspend => MojomAcceleratorAction::kSuspend,
            AcceleratorAction::SwapPrimaryDisplay => MojomAcceleratorAction::kSwapPrimaryDisplay,
            AcceleratorAction::SwitchIme => MojomAcceleratorAction::kSwitchIme,
            AcceleratorAction::SwitchToLastUsedIme => MojomAcceleratorAction::kSwitchToLastUsedIme,
            AcceleratorAction::SwitchToNextIme => MojomAcceleratorAction::kSwitchToNextIme,
            AcceleratorAction::SwitchToNextUser => MojomAcceleratorAction::kSwitchToNextUser,
            AcceleratorAction::SwitchToPreviousUser => {
                MojomAcceleratorAction::kSwitchToPreviousUser
            }
            AcceleratorAction::TakePartialScreenshot => {
                MojomAcceleratorAction::kTakePartialScreenshot
            }
            AcceleratorAction::TakeScreenshot => MojomAcceleratorAction::kTakeScreenshot,
            AcceleratorAction::TakeWindowScreenshot => {
                MojomAcceleratorAction::kTakeWindowScreenshot
            }
            AcceleratorAction::TilingWindowResizeDown => {
                MojomAcceleratorAction::kTilingWindowResizeDown
            }
            AcceleratorAction::TilingWindowResizeLeft => {
                MojomAcceleratorAction::kTilingWindowResizeLeft
            }
            AcceleratorAction::TilingWindowResizeRight => {
                MojomAcceleratorAction::kTilingWindowResizeRight
            }
            AcceleratorAction::TilingWindowResizeUp => {
                MojomAcceleratorAction::kTilingWindowResizeUp
            }
            AcceleratorAction::ToggleAppList => MojomAcceleratorAction::kToggleAppList,
            AcceleratorAction::ToggleCalendar => MojomAcceleratorAction::kToggleCalendar,
            AcceleratorAction::ToggleCapsLock => MojomAcceleratorAction::kToggleCapsLock,
            AcceleratorAction::ToggleClipboardHistory => {
                MojomAcceleratorAction::kToggleClipboardHistory
            }
            AcceleratorAction::ToggleDockedMagnifier => {
                MojomAcceleratorAction::kToggleDockedMagnifier
            }
            AcceleratorAction::ToggleFloating => MojomAcceleratorAction::kToggleFloating,
            AcceleratorAction::ToggleFullscreen => MojomAcceleratorAction::kToggleFullscreen,
            AcceleratorAction::ToggleFullscreenMagnifier => {
                MojomAcceleratorAction::kToggleFullscreenMagnifier
            }
            AcceleratorAction::ToggleGameDashboard => MojomAcceleratorAction::kToggleGameDashboard,
            AcceleratorAction::ToggleHighContrast => MojomAcceleratorAction::kToggleHighContrast,
            AcceleratorAction::ToggleMaximized => MojomAcceleratorAction::kToggleMaximized,
            AcceleratorAction::ToggleMessageCenterBubble => {
                MojomAcceleratorAction::kToggleMessageCenterBubble
            }
            AcceleratorAction::ToggleMirrorMode => MojomAcceleratorAction::kToggleMirrorMode,
            AcceleratorAction::ToggleMouseKeys => MojomAcceleratorAction::kToggleMouseKeys,
            AcceleratorAction::ToggleMultitaskMenu => MojomAcceleratorAction::kToggleMultitaskMenu,
            AcceleratorAction::ToggleOverview => MojomAcceleratorAction::kToggleOverview,
            AcceleratorAction::ToggleProjectorMarker => {
                MojomAcceleratorAction::kToggleProjectorMarker
            }
            AcceleratorAction::ToggleResizeLockMenu => {
                MojomAcceleratorAction::kToggleResizeLockMenu
            }
            AcceleratorAction::ToggleSnapGroup => MojomAcceleratorAction::kToggleSnapGroup,
            AcceleratorAction::ToggleSnapGroupWindowsMinimizeAndRestore => {
                MojomAcceleratorAction::kToggleSnapGroupWindowsMinimizeAndRestore
            }
            AcceleratorAction::ToggleSpokenFeedback => {
                MojomAcceleratorAction::kToggleSpokenFeedback
            }
            AcceleratorAction::ToggleSystemTrayBubble => {
                MojomAcceleratorAction::kToggleSystemTrayBubble
            }
            AcceleratorAction::ToggleWifi => MojomAcceleratorAction::kToggleWifi,
            AcceleratorAction::TouchHudClear => MojomAcceleratorAction::kTouchHudClear,
            AcceleratorAction::TouchHudModeChange => MojomAcceleratorAction::kTouchHudModeChange,
            AcceleratorAction::TouchFingerprintSensor1 => {
                MojomAcceleratorAction::kTouchFingerprintSensor1
            }
            AcceleratorAction::TouchFingerprintSensor2 => {
                MojomAcceleratorAction::kTouchFingerprintSensor2
            }
            AcceleratorAction::TouchFingerprintSensor3 => {
                MojomAcceleratorAction::kTouchFingerprintSensor3
            }
            AcceleratorAction::Unpin => MojomAcceleratorAction::kUnpin,
            AcceleratorAction::VolumeDown => MojomAcceleratorAction::kVolumeDown,
            AcceleratorAction::VolumeMute => MojomAcceleratorAction::kVolumeMute,
            AcceleratorAction::VolumeMuteToggle => MojomAcceleratorAction::kVolumeMuteToggle,
            AcceleratorAction::VolumeUp => MojomAcceleratorAction::kVolumeUp,
            AcceleratorAction::WindowCycleSnapLeft => MojomAcceleratorAction::kWindowCycleSnapLeft,
            AcceleratorAction::WindowCycleSnapRight => {
                MojomAcceleratorAction::kWindowCycleSnapRight
            }
            AcceleratorAction::WindowMinimize => MojomAcceleratorAction::kWindowMinimize,
            AcceleratorAction::MinimizeTopWindowOnBack => {
                MojomAcceleratorAction::kMinimizeTopWindowOnBack
            }
            AcceleratorAction::ResizePipWindow => MojomAcceleratorAction::kResizePipWindow,
            AcceleratorAction::ToggleGeminiApp => MojomAcceleratorAction::kToggleGeminiApp,
            AcceleratorAction::ToggleDoNotDisturb => MojomAcceleratorAction::kToggleDoNotDisturb,
            AcceleratorAction::ToggleCameraAllowed => MojomAcceleratorAction::kToggleCameraAllowed,
            AcceleratorAction::StartSunfishSession => MojomAcceleratorAction::kStartSunfishSession,
            AcceleratorAction::DebugClearUseKMeansPref => {
                MojomAcceleratorAction::kDebugClearUseKMeansPref
            }
            AcceleratorAction::DebugKeyboardBacklightToggle => {
                MojomAcceleratorAction::kDebugKeyboardBacklightToggle
            }
            AcceleratorAction::DebugMicrophoneMuteToggle => {
                MojomAcceleratorAction::kDebugMicrophoneMuteToggle
            }
            AcceleratorAction::DebugPrintLayerHierarchy => {
                MojomAcceleratorAction::kDebugPrintLayerHierarchy
            }
            AcceleratorAction::DebugPrintViewHierarchy => {
                MojomAcceleratorAction::kDebugPrintViewHierarchy
            }
            AcceleratorAction::DebugPrintWindowHierarchy => {
                MojomAcceleratorAction::kDebugPrintWindowHierarchy
            }
            AcceleratorAction::DebugShowInformedRestore => {
                MojomAcceleratorAction::kDebugShowInformedRestore
            }
            AcceleratorAction::DebugShowToast => MojomAcceleratorAction::kDebugShowToast,
            AcceleratorAction::DebugShowSystemNudge => {
                MojomAcceleratorAction::kDebugShowSystemNudge
            }
            AcceleratorAction::DebugShowTestWindow => MojomAcceleratorAction::kDebugShowTestWindow,
            AcceleratorAction::DebugStartSunfishSession => {
                MojomAcceleratorAction::kDebugStartSunfishSession
            }
            AcceleratorAction::DebugSystemUiStyleViewer => {
                MojomAcceleratorAction::kDebugSystemUiStyleViewer
            }
            AcceleratorAction::DebugToggleDarkMode => MojomAcceleratorAction::kDebugToggleDarkMode,
            AcceleratorAction::DebugToggleDynamicColor => {
                MojomAcceleratorAction::kDebugToggleDynamicColor
            }
            AcceleratorAction::DebugToggleFocusModeState => {
                MojomAcceleratorAction::kDebugToggleFocusModeState
            }
            AcceleratorAction::DebugTogglePowerButtonMenu => {
                MojomAcceleratorAction::kDebugTogglePowerButtonMenu
            }
            AcceleratorAction::DebugToggleShowDebugBorders => {
                MojomAcceleratorAction::kDebugToggleShowDebugBorders
            }
            AcceleratorAction::DebugToggleShowFpsCounter => {
                MojomAcceleratorAction::kDebugToggleShowFpsCounter
            }
            AcceleratorAction::DebugToggleShowPaintRects => {
                MojomAcceleratorAction::kDebugToggleShowPaintRects
            }
            AcceleratorAction::DebugToggleTouchPad => MojomAcceleratorAction::kDebugToggleTouchPad,
            AcceleratorAction::DebugToggleTouchScreen => {
                MojomAcceleratorAction::kDebugToggleTouchScreen
            }
            AcceleratorAction::DebugToggleTabletMode => {
                MojomAcceleratorAction::kDebugToggleTabletMode
            }
            AcceleratorAction::DebugToggleVideoConferenceCameraTrayIcon => {
                MojomAcceleratorAction::kDebugToggleVideoConferenceCameraTrayIcon
            }
            AcceleratorAction::DebugToggleWallpaperMode => {
                MojomAcceleratorAction::kDebugToggleWallpaperMode
            }
            AcceleratorAction::DebugTriggerCrash => MojomAcceleratorAction::kDebugTriggerCrash,
            AcceleratorAction::DebugToggleHudDisplay => {
                MojomAcceleratorAction::kDebugToggleHudDisplay
            }
            AcceleratorAction::DebugToggleVirtualTrackpad => {
                MojomAcceleratorAction::kDebugToggleVirtualTrackpad
            }
            AcceleratorAction::DevAddRemoveDisplay => MojomAcceleratorAction::kDevAddRemoveDisplay,
            AcceleratorAction::DevToggleAppList => MojomAcceleratorAction::kDevToggleAppList,
            AcceleratorAction::DevToggleUnifiedDesktop => {
                MojomAcceleratorAction::kDevToggleUnifiedDesktop
            }
        }
    }

    /// `FromMojom`.
    pub fn from_mojom(input: MojomAcceleratorAction) -> AcceleratorAction {
        match input {
            MojomAcceleratorAction::kAccessibilityAction => AcceleratorAction::AccessibilityAction,
            MojomAcceleratorAction::kBrightnessDown => AcceleratorAction::BrightnessDown,
            MojomAcceleratorAction::kBrightnessUp => AcceleratorAction::BrightnessUp,
            MojomAcceleratorAction::kCycleBackwardMru => AcceleratorAction::CycleBackwardMru,
            MojomAcceleratorAction::kCycleForwardMru => AcceleratorAction::CycleForwardMru,
            MojomAcceleratorAction::kCycleSameAppWindowsBackward => {
                AcceleratorAction::CycleSameAppWindowsBackward
            }
            MojomAcceleratorAction::kCycleSameAppWindowsForward => {
                AcceleratorAction::CycleSameAppWindowsForward
            }
            MojomAcceleratorAction::kDesksActivateDeskLeft => {
                AcceleratorAction::DesksActivateDeskLeft
            }
            MojomAcceleratorAction::kDesksActivateDeskRight => {
                AcceleratorAction::DesksActivateDeskRight
            }
            MojomAcceleratorAction::kDesksMoveActiveItemLeft => {
                AcceleratorAction::DesksMoveActiveItemLeft
            }
            MojomAcceleratorAction::kDesksMoveActiveItemRight => {
                AcceleratorAction::DesksMoveActiveItemRight
            }
            MojomAcceleratorAction::kDesksNewDesk => AcceleratorAction::DesksNewDesk,
            MojomAcceleratorAction::kDesksRemoveCurrentDesk => {
                AcceleratorAction::DesksRemoveCurrentDesk
            }
            MojomAcceleratorAction::kDesksActivate0 => AcceleratorAction::DesksActivate0,
            MojomAcceleratorAction::kDesksActivate1 => AcceleratorAction::DesksActivate1,
            MojomAcceleratorAction::kDesksActivate2 => AcceleratorAction::DesksActivate2,
            MojomAcceleratorAction::kDesksActivate3 => AcceleratorAction::DesksActivate3,
            MojomAcceleratorAction::kDesksActivate4 => AcceleratorAction::DesksActivate4,
            MojomAcceleratorAction::kDesksActivate5 => AcceleratorAction::DesksActivate5,
            MojomAcceleratorAction::kDesksActivate6 => AcceleratorAction::DesksActivate6,
            MojomAcceleratorAction::kDesksActivate7 => AcceleratorAction::DesksActivate7,
            MojomAcceleratorAction::kDesksToggleAssignToAllDesks => {
                AcceleratorAction::DesksToggleAssignToAllDesks
            }
            MojomAcceleratorAction::kDisableCapsLock => AcceleratorAction::DisableCapsLock,
            MojomAcceleratorAction::kEnableSelectToSpeak => AcceleratorAction::EnableSelectToSpeak,
            MojomAcceleratorAction::kEnableOrToggleDictation => {
                AcceleratorAction::EnableOrToggleDictation
            }
            MojomAcceleratorAction::kExit => AcceleratorAction::Exit,
            MojomAcceleratorAction::kFocusCameraPreview => AcceleratorAction::FocusCameraPreview,
            MojomAcceleratorAction::kFocusNextPane => AcceleratorAction::FocusNextPane,
            MojomAcceleratorAction::kFocusPreviousPane => AcceleratorAction::FocusPreviousPane,
            MojomAcceleratorAction::kFocusShelf => AcceleratorAction::FocusShelf,
            MojomAcceleratorAction::kFocusPip => AcceleratorAction::FocusPip,
            MojomAcceleratorAction::kKeyboardBacklightToggle => {
                AcceleratorAction::KeyboardBacklightToggle
            }
            MojomAcceleratorAction::kKeyboardBrightnessDown => {
                AcceleratorAction::KeyboardBrightnessDown
            }
            MojomAcceleratorAction::kKeyboardBrightnessUp => {
                AcceleratorAction::KeyboardBrightnessUp
            }
            MojomAcceleratorAction::kLaunchApp0 => AcceleratorAction::LaunchApp0,
            MojomAcceleratorAction::kLaunchApp1 => AcceleratorAction::LaunchApp1,
            MojomAcceleratorAction::kLaunchApp2 => AcceleratorAction::LaunchApp2,
            MojomAcceleratorAction::kLaunchApp3 => AcceleratorAction::LaunchApp3,
            MojomAcceleratorAction::kLaunchApp4 => AcceleratorAction::LaunchApp4,
            MojomAcceleratorAction::kLaunchApp5 => AcceleratorAction::LaunchApp5,
            MojomAcceleratorAction::kLaunchApp6 => AcceleratorAction::LaunchApp6,
            MojomAcceleratorAction::kLaunchApp7 => AcceleratorAction::LaunchApp7,
            MojomAcceleratorAction::kLaunchLastApp => AcceleratorAction::LaunchLastApp,
            MojomAcceleratorAction::kLockPressed => AcceleratorAction::LockPressed,
            MojomAcceleratorAction::kLockReleased => AcceleratorAction::LockReleased,
            MojomAcceleratorAction::kLockScreen => AcceleratorAction::LockScreen,
            MojomAcceleratorAction::kMagnifierZoomIn => AcceleratorAction::MagnifierZoomIn,
            MojomAcceleratorAction::kMagnifierZoomOut => AcceleratorAction::MagnifierZoomOut,
            MojomAcceleratorAction::kMediaFastForward => AcceleratorAction::MediaFastForward,
            MojomAcceleratorAction::kMediaNextTrack => AcceleratorAction::MediaNextTrack,
            MojomAcceleratorAction::kMediaPause => AcceleratorAction::MediaPause,
            MojomAcceleratorAction::kMediaPlay => AcceleratorAction::MediaPlay,
            MojomAcceleratorAction::kMediaPlayPause => AcceleratorAction::MediaPlayPause,
            MojomAcceleratorAction::kMediaPrevTrack => AcceleratorAction::MediaPrevTrack,
            MojomAcceleratorAction::kMediaRewind => AcceleratorAction::MediaRewind,
            MojomAcceleratorAction::kMediaStop => AcceleratorAction::MediaStop,
            MojomAcceleratorAction::kMicrophoneMuteToggle => {
                AcceleratorAction::MicrophoneMuteToggle
            }
            MojomAcceleratorAction::kMoveActiveWindowBetweenDisplays => {
                AcceleratorAction::MoveActiveWindowBetweenDisplays
            }
            MojomAcceleratorAction::kNewIncognitoWindow => AcceleratorAction::NewIncognitoWindow,
            MojomAcceleratorAction::kNewTab => AcceleratorAction::NewTab,
            MojomAcceleratorAction::kNewWindow => AcceleratorAction::NewWindow,
            MojomAcceleratorAction::kOpenCalculator => AcceleratorAction::OpenCalculator,
            MojomAcceleratorAction::kOpenCrosh => AcceleratorAction::OpenCrosh,
            MojomAcceleratorAction::kOpenDiagnostics => AcceleratorAction::OpenDiagnostics,
            MojomAcceleratorAction::kOpenFeedbackPage => AcceleratorAction::OpenFeedbackPage,
            MojomAcceleratorAction::kOpenFileManager => AcceleratorAction::OpenFileManager,
            MojomAcceleratorAction::kOpenGetHelp => AcceleratorAction::OpenGetHelp,
            MojomAcceleratorAction::kPasteClipboardHistoryPlainText => {
                AcceleratorAction::PasteClipboardHistoryPlainText
            }
            MojomAcceleratorAction::kPowerPressed => AcceleratorAction::PowerPressed,
            MojomAcceleratorAction::kPowerReleased => AcceleratorAction::PowerReleased,
            MojomAcceleratorAction::kPrintUiHierarchies => AcceleratorAction::PrintUiHierarchies,
            MojomAcceleratorAction::kPrivacyScreenToggle => AcceleratorAction::PrivacyScreenToggle,
            MojomAcceleratorAction::kRestoreTab => AcceleratorAction::RestoreTab,
            MojomAcceleratorAction::kRotateScreen => AcceleratorAction::RotateScreen,
            MojomAcceleratorAction::kRotateWindow => AcceleratorAction::RotateWindow,
            MojomAcceleratorAction::kScaleUiDown => AcceleratorAction::ScaleUiDown,
            MojomAcceleratorAction::kScaleUiReset => AcceleratorAction::ScaleUiReset,
            MojomAcceleratorAction::kScaleUiUp => AcceleratorAction::ScaleUiUp,
            MojomAcceleratorAction::kShowEmojiPicker => AcceleratorAction::ShowEmojiPicker,
            MojomAcceleratorAction::kToggleImeMenuBubble => AcceleratorAction::ToggleImeMenuBubble,
            MojomAcceleratorAction::kToggleQuickInsert => AcceleratorAction::ToggleQuickInsert,
            MojomAcceleratorAction::kShowShortcutViewer => AcceleratorAction::ShowShortcutViewer,
            MojomAcceleratorAction::kToggleStylusTools => AcceleratorAction::ToggleStylusTools,
            MojomAcceleratorAction::kShowTaskManager => AcceleratorAction::ShowTaskManager,
            MojomAcceleratorAction::kStartAssistant => AcceleratorAction::StartAssistant,
            MojomAcceleratorAction::kStopScreenRecording => AcceleratorAction::StopScreenRecording,
            MojomAcceleratorAction::kSuspend => AcceleratorAction::Suspend,
            MojomAcceleratorAction::kSwapPrimaryDisplay => AcceleratorAction::SwapPrimaryDisplay,
            MojomAcceleratorAction::kSwitchIme => AcceleratorAction::SwitchIme,
            MojomAcceleratorAction::kSwitchToLastUsedIme => AcceleratorAction::SwitchToLastUsedIme,
            MojomAcceleratorAction::kSwitchToNextIme => AcceleratorAction::SwitchToNextIme,
            MojomAcceleratorAction::kSwitchToNextUser => AcceleratorAction::SwitchToNextUser,
            MojomAcceleratorAction::kSwitchToPreviousUser => {
                AcceleratorAction::SwitchToPreviousUser
            }
            MojomAcceleratorAction::kTakePartialScreenshot => {
                AcceleratorAction::TakePartialScreenshot
            }
            MojomAcceleratorAction::kTakeScreenshot => AcceleratorAction::TakeScreenshot,
            MojomAcceleratorAction::kTakeWindowScreenshot => {
                AcceleratorAction::TakeWindowScreenshot
            }
            MojomAcceleratorAction::kTilingWindowResizeDown => {
                AcceleratorAction::TilingWindowResizeDown
            }
            MojomAcceleratorAction::kTilingWindowResizeLeft => {
                AcceleratorAction::TilingWindowResizeLeft
            }
            MojomAcceleratorAction::kTilingWindowResizeRight => {
                AcceleratorAction::TilingWindowResizeRight
            }
            MojomAcceleratorAction::kTilingWindowResizeUp => {
                AcceleratorAction::TilingWindowResizeUp
            }
            MojomAcceleratorAction::kToggleAppList => AcceleratorAction::ToggleAppList,
            MojomAcceleratorAction::kToggleCalendar => AcceleratorAction::ToggleCalendar,
            MojomAcceleratorAction::kToggleCapsLock => AcceleratorAction::ToggleCapsLock,
            MojomAcceleratorAction::kToggleClipboardHistory => {
                AcceleratorAction::ToggleClipboardHistory
            }
            MojomAcceleratorAction::kToggleDockedMagnifier => {
                AcceleratorAction::ToggleDockedMagnifier
            }
            MojomAcceleratorAction::kToggleFloating => AcceleratorAction::ToggleFloating,
            MojomAcceleratorAction::kToggleFullscreen => AcceleratorAction::ToggleFullscreen,
            MojomAcceleratorAction::kToggleFullscreenMagnifier => {
                AcceleratorAction::ToggleFullscreenMagnifier
            }
            MojomAcceleratorAction::kToggleGameDashboard => AcceleratorAction::ToggleGameDashboard,
            MojomAcceleratorAction::kToggleHighContrast => AcceleratorAction::ToggleHighContrast,
            MojomAcceleratorAction::kToggleMaximized => AcceleratorAction::ToggleMaximized,
            MojomAcceleratorAction::kToggleMessageCenterBubble => {
                AcceleratorAction::ToggleMessageCenterBubble
            }
            MojomAcceleratorAction::kToggleMirrorMode => AcceleratorAction::ToggleMirrorMode,
            MojomAcceleratorAction::kToggleMouseKeys => AcceleratorAction::ToggleMouseKeys,
            MojomAcceleratorAction::kToggleMultitaskMenu => AcceleratorAction::ToggleMultitaskMenu,
            MojomAcceleratorAction::kToggleOverview => AcceleratorAction::ToggleOverview,
            MojomAcceleratorAction::kToggleProjectorMarker => {
                AcceleratorAction::ToggleProjectorMarker
            }
            MojomAcceleratorAction::kToggleResizeLockMenu => {
                AcceleratorAction::ToggleResizeLockMenu
            }
            MojomAcceleratorAction::kToggleSnapGroup => AcceleratorAction::ToggleSnapGroup,
            MojomAcceleratorAction::kToggleSnapGroupWindowsMinimizeAndRestore => {
                AcceleratorAction::ToggleSnapGroupWindowsMinimizeAndRestore
            }
            MojomAcceleratorAction::kToggleSpokenFeedback => {
                AcceleratorAction::ToggleSpokenFeedback
            }
            MojomAcceleratorAction::kToggleSystemTrayBubble => {
                AcceleratorAction::ToggleSystemTrayBubble
            }
            MojomAcceleratorAction::kToggleWifi => AcceleratorAction::ToggleWifi,
            MojomAcceleratorAction::kTouchHudClear => AcceleratorAction::TouchHudClear,
            MojomAcceleratorAction::kTouchHudModeChange => AcceleratorAction::TouchHudModeChange,
            MojomAcceleratorAction::kTouchFingerprintSensor1 => {
                AcceleratorAction::TouchFingerprintSensor1
            }
            MojomAcceleratorAction::kTouchFingerprintSensor2 => {
                AcceleratorAction::TouchFingerprintSensor2
            }
            MojomAcceleratorAction::kTouchFingerprintSensor3 => {
                AcceleratorAction::TouchFingerprintSensor3
            }
            MojomAcceleratorAction::kUnpin => AcceleratorAction::Unpin,
            MojomAcceleratorAction::kVolumeDown => AcceleratorAction::VolumeDown,
            MojomAcceleratorAction::kVolumeMute => AcceleratorAction::VolumeMute,
            MojomAcceleratorAction::kVolumeMuteToggle => AcceleratorAction::VolumeMuteToggle,
            MojomAcceleratorAction::kVolumeUp => AcceleratorAction::VolumeUp,
            MojomAcceleratorAction::kWindowCycleSnapLeft => AcceleratorAction::WindowCycleSnapLeft,
            MojomAcceleratorAction::kWindowCycleSnapRight => {
                AcceleratorAction::WindowCycleSnapRight
            }
            MojomAcceleratorAction::kWindowMinimize => AcceleratorAction::WindowMinimize,
            MojomAcceleratorAction::kMinimizeTopWindowOnBack => {
                AcceleratorAction::MinimizeTopWindowOnBack
            }
            MojomAcceleratorAction::kResizePipWindow => AcceleratorAction::ResizePipWindow,
            MojomAcceleratorAction::kToggleGeminiApp => AcceleratorAction::ToggleGeminiApp,
            MojomAcceleratorAction::kToggleDoNotDisturb => AcceleratorAction::ToggleDoNotDisturb,
            MojomAcceleratorAction::kToggleCameraAllowed => AcceleratorAction::ToggleCameraAllowed,
            MojomAcceleratorAction::kStartSunfishSession => AcceleratorAction::StartSunfishSession,
            MojomAcceleratorAction::kDebugClearUseKMeansPref => {
                AcceleratorAction::DebugClearUseKMeansPref
            }
            MojomAcceleratorAction::kDebugKeyboardBacklightToggle => {
                AcceleratorAction::DebugKeyboardBacklightToggle
            }
            MojomAcceleratorAction::kDebugMicrophoneMuteToggle => {
                AcceleratorAction::DebugMicrophoneMuteToggle
            }
            MojomAcceleratorAction::kDebugPrintLayerHierarchy => {
                AcceleratorAction::DebugPrintLayerHierarchy
            }
            MojomAcceleratorAction::kDebugPrintViewHierarchy => {
                AcceleratorAction::DebugPrintViewHierarchy
            }
            MojomAcceleratorAction::kDebugPrintWindowHierarchy => {
                AcceleratorAction::DebugPrintWindowHierarchy
            }
            MojomAcceleratorAction::kDebugShowInformedRestore => {
                AcceleratorAction::DebugShowInformedRestore
            }
            MojomAcceleratorAction::kDebugShowToast => AcceleratorAction::DebugShowToast,
            MojomAcceleratorAction::kDebugShowSystemNudge => {
                AcceleratorAction::DebugShowSystemNudge
            }
            MojomAcceleratorAction::kDebugShowTestWindow => AcceleratorAction::DebugShowTestWindow,
            MojomAcceleratorAction::kDebugStartSunfishSession => {
                AcceleratorAction::DebugStartSunfishSession
            }
            MojomAcceleratorAction::kDebugSystemUiStyleViewer => {
                AcceleratorAction::DebugSystemUiStyleViewer
            }
            MojomAcceleratorAction::kDebugToggleDarkMode => AcceleratorAction::DebugToggleDarkMode,
            MojomAcceleratorAction::kDebugToggleDynamicColor => {
                AcceleratorAction::DebugToggleDynamicColor
            }
            MojomAcceleratorAction::kDebugToggleFocusModeState => {
                AcceleratorAction::DebugToggleFocusModeState
            }
            MojomAcceleratorAction::kDebugTogglePowerButtonMenu => {
                AcceleratorAction::DebugTogglePowerButtonMenu
            }
            MojomAcceleratorAction::kDebugToggleShowDebugBorders => {
                AcceleratorAction::DebugToggleShowDebugBorders
            }
            MojomAcceleratorAction::kDebugToggleShowFpsCounter => {
                AcceleratorAction::DebugToggleShowFpsCounter
            }
            MojomAcceleratorAction::kDebugToggleShowPaintRects => {
                AcceleratorAction::DebugToggleShowPaintRects
            }
            MojomAcceleratorAction::kDebugToggleTouchPad => AcceleratorAction::DebugToggleTouchPad,
            MojomAcceleratorAction::kDebugToggleTouchScreen => {
                AcceleratorAction::DebugToggleTouchScreen
            }
            MojomAcceleratorAction::kDebugToggleTabletMode => {
                AcceleratorAction::DebugToggleTabletMode
            }
            MojomAcceleratorAction::kDebugToggleVideoConferenceCameraTrayIcon => {
                AcceleratorAction::DebugToggleVideoConferenceCameraTrayIcon
            }
            MojomAcceleratorAction::kDebugToggleWallpaperMode => {
                AcceleratorAction::DebugToggleWallpaperMode
            }
            MojomAcceleratorAction::kDebugTriggerCrash => AcceleratorAction::DebugTriggerCrash,
            MojomAcceleratorAction::kDebugToggleHudDisplay => {
                AcceleratorAction::DebugToggleHudDisplay
            }
            MojomAcceleratorAction::kDebugToggleVirtualTrackpad => {
                AcceleratorAction::DebugToggleVirtualTrackpad
            }
            MojomAcceleratorAction::kDevAddRemoveDisplay => AcceleratorAction::DevAddRemoveDisplay,
            MojomAcceleratorAction::kDevToggleAppList => AcceleratorAction::DevToggleAppList,
            MojomAcceleratorAction::kDevToggleUnifiedDesktop => {
                AcceleratorAction::DevToggleUnifiedDesktop
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks both directions for the pairs of `SerializeAndDeserialize`.
    #[test]
    fn serialize_and_deserialize() {
        let enums = [
            (
                MojomAcceleratorAction::kBrightnessDown,
                AcceleratorAction::BrightnessDown,
            ),
            (
                MojomAcceleratorAction::kCycleBackwardMru,
                AcceleratorAction::CycleBackwardMru,
            ),
            (
                MojomAcceleratorAction::kDesksActivateDeskLeft,
                AcceleratorAction::DesksActivateDeskLeft,
            ),
            (
                MojomAcceleratorAction::kDesksToggleAssignToAllDesks,
                AcceleratorAction::DesksToggleAssignToAllDesks,
            ),
            (MojomAcceleratorAction::kExit, AcceleratorAction::Exit),
            (
                MojomAcceleratorAction::kFocusCameraPreview,
                AcceleratorAction::FocusCameraPreview,
            ),
            (
                MojomAcceleratorAction::kFocusNextPane,
                AcceleratorAction::FocusNextPane,
            ),
            (
                MojomAcceleratorAction::kKeyboardBrightnessUp,
                AcceleratorAction::KeyboardBrightnessUp,
            ),
            (
                MojomAcceleratorAction::kLaunchApp0,
                AcceleratorAction::LaunchApp0,
            ),
            (
                MojomAcceleratorAction::kPrivacyScreenToggle,
                AcceleratorAction::PrivacyScreenToggle,
            ),
        ];
        for (mojom, action) in enums {
            assert_eq!(mojom, EnumTraits::to_mojom(action));
        }
        for (mojom, action) in enums {
            assert_eq!(action, EnumTraits::from_mojom(mojom));
        }
    }

    /// Every action maps to a mojom value and back to itself.
    #[test]
    fn all_actions_round_trip() {
        for action in ash_public_s1::accelerator_actions::get_accelerator_actions_for_test() {
            assert_eq!(action, EnumTraits::from_mojom(EnumTraits::to_mojom(action)));
        }
    }
}

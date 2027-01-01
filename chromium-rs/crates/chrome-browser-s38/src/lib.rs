// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of `chrome/browser/ttc/core` (the pointer tracker
//! and the speech monitor with the deictic word detector), and of these files of
//! `chrome/browser/ui`: `actions/actions_util`, `animation/browser_animation_types.h`,
//! `autofill/next_idle_barrier`, `autofill/email_verifier/email_verification_popup_view.h`,
//! `autofill/payments/credit_card_scanner_view`, `browser_active_state_manager`,
//! `browser_window/public/desktop_browser_window_capabilities.h`,
//! `call_to_action/call_to_action_lock`, `download/download_bubble_info`,
//! `find_bar/find_bar_platform_helper`, `lens/lens_overlay_proto_converter` and
//! `passwords/password_change_ui_delegate.h`.
//!
//! Files covered, with their tests:
//!
//! - `chrome/browser/ttc/core/pointer_tracker.{h,cc}`, `pointer_tracker_unittest.cc`
//! - `chrome/browser/ttc/core/speech/deictic_word_detector.{h,cc}`,
//!   `deictic_word_detector_unittest.cc`
//! - `chrome/browser/ttc/core/speech/session_speech_monitor.{h,cc}`,
//!   `session_speech_monitor_unittest.cc`
//! - `chrome/browser/ui/actions/actions_util.{h,cc}`
//! - `chrome/browser/ui/animation/browser_animation_types.h`
//! - `chrome/browser/ui/autofill/email_verifier/email_verification_popup_view.h`
//! - `chrome/browser/ui/autofill/next_idle_barrier.{h,cc}`
//! - `chrome/browser/ui/autofill/payments/credit_card_scanner_view.{h,cc}`
//! - `chrome/browser/ui/browser_active_state_manager/browser_active_state_manager.{h,cc}`,
//!   `browser_active_state_manager_unittest.cc`
//! - `chrome/browser/ui/browser_window/public/desktop_browser_window_capabilities.h`
//! - `chrome/browser/ui/call_to_action/call_to_action_lock.{h,cc}`
//! - `chrome/browser/ui/download/download_bubble_info.{h,cc}`,
//!   `download_bubble_info_unittest.cc`
//! - `chrome/browser/ui/find_bar/find_bar_platform_helper.{h,cc}`
//! - `chrome/browser/ui/lens/lens_overlay_proto_converter.{h,cc}`,
//!   `lens_overlay_proto_converter_unittest.cc`
//! - `chrome/browser/ui/passwords/password_change_ui_delegate.h`
//!
//! ## State
//!
//! This crate has not been accepted, because one function is not ported, and
//! some of its files and tests have not been compared with the C++.
//!
//! ## Not ported
//!
//! - `BrowserActiveStateManager::From` (both overloads). The C++ looks the manager
//!   up in the user data of the window. The Rust manager is generic over the
//!   window type and is not stored in the window host.
//! - `EmailVerificationPopupView::Show`. Its definition is in the views code.
//! - The Android branch of `CreditCardScannerView`. The Linux side is ported:
//!   `can_show()` is false and `create()` returns `None`.
//! - `DesktopBrowserWindowCapabilities`: the trait has the methods of the header.
//!   Its `From` functions and its implementations depend on the browser window
//!   types, which are not in this crate.
//! - The `CHECK(!IsInObserverList())` of `DownloadBubbleInfoChangeObserver`.
//! - `FindBarPlatformHelper` on macOS. `create()` returns `None`, as the C++ does
//!   on the other platforms.
//! - The class that the lens converter writes for is not in this tree. The lens
//!   server protos and mojom types are hand-written stand-ins in
//!   `lens_overlay_proto_converter`.
//!
//! ## Tests not ported
//!
//! - `BrowserActiveStateManagerTest.FromReturnsInstance`: it tests
//!   `BrowserActiveStateManager::From`, which is not ported.
//!
//! ## Differences from the C++
//!
//! - Ownership is `Rc` and `Weak`. A callback that holds a `Weak` to its owner
//!   does nothing once the owner is dropped, as a `WeakPtr` does.
//! - Callback lists are `CallbackList` of `chromium_base::observers`. The
//!   callbacks are called after the `RefCell` borrows of the caller are released.
//! - `SessionSpeechMonitor` takes the speech source (`SpeechSource`) and the
//!   conversation as traits. The conversation is the `Conversation` trait here,
//!   because the conversation class is not in this tree. The clock and the
//!   histograms are in `SessionSpeechMonitorConfig`.
//! - `DeicticWordDetector` works on `&str`, not on UTF-16.
//! - `UiThreadRuntime` (in `next_idle_barrier`) stands in for the UI thread: the
//!   idle callbacks, the delayed task and the check that the caller is on the UI
//!   thread.
//! - `BrowserAnimationCallback` is generic over the controller type, because the
//!   animation controller is not in this tree. The `DECLARE_` and `DEFINE_` macros
//!   are `browser_animation_group!`, `browser_animation_motion!` and
//!   `browser_animation_sequence!`.
//! - `BrowserActiveStateManager` borrows its window, takes the clock and the
//!   histograms in its constructor, and records user actions through the
//!   `UserActionRecorder` trait.
//! - `DownloadBubbleInfo` holds its observers weakly, as `ObserverList` does.
//!   Dropped observers are not called, and the destructor check is not made.
//! - `CallToActionLock::from_host` takes the user data host instead of the window.
//! - `GetCleanText` takes and returns UTF-16 as `Vec<u16>`. The accelerator is
//!   removed with `ui_gfx_s9::text_utils::remove_accelerator`.
//! - The lens converter keeps the C++ mapping from proto to mojom enums by name.
//!   The box coordinate type has its own mapping, `proto_to_mojo_box_coordinate_type`,
//!   where the C++ converts the integer value. Its `NOTREACHED()` defaults are not
//!   needed, since a Rust `match` on the enums is exhaustive. The word type of the
//!   lens text is not copied, as the C++ converter does not copy it.

pub mod actions_util;
pub mod browser_active_state_manager;
pub mod browser_animation_types;
pub mod call_to_action_lock;
pub mod credit_card_scanner_view;
pub mod desktop_browser_window_capabilities;
pub mod download_bubble_info;
pub mod email_verification_popup_view;
pub mod find_bar_platform_helper;
pub mod lens_overlay_proto_converter;
pub mod next_idle_barrier;
pub mod password_change_ui_delegate;
pub mod pointer_tracker;
pub mod speech;

#[cfg(test)]
mod browser_active_state_manager_tests;
#[cfg(test)]
mod download_bubble_info_tests;
#[cfg(test)]
mod lens_overlay_proto_converter_tests;
#[cfg(test)]
mod pointer_tracker_tests;

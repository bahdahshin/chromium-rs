// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `ash/public/cpp` in this slice.
//!
//! Files: `ash/public/cpp/image_downloader`, `ambient/ambient_client`,
//! `app_menu_constants`, `child_accounts/parent_access_controller`,
//! `clipboard_history_controller`, `default_user_image`,
//! `fwupd_download_client`, `graduation/graduation_manager`,
//! `holding_space/holding_space_constants`, `holding_space/holding_space_file`,
//! `holding_space/holding_space_prefs`, `holding_space/holding_space_progress`,
//! `lobster/lobster_enums`, `lobster/lobster_feedback_preview`,
//! `lobster/lobster_image_candidate`, `lobster/lobster_metrics_state_enums`,
//! `locale_update_controller`, `login/local_authentication_request_controller`,
//! `login_screen_model`, `message_center/arc_notifications_host_initializer`,
//! `message_center_ash`, `projector/projector_controller`,
//! `projector/projector_session`, `projector/speech_recognition_availability`,
//! `saved_desk_delegate`, `schedule_enums`, `system/toast_manager`,
//! `system_tray`.
//!
//! Each C++ interface that other code reaches through a static `Get()` is a
//! trait, with a `get()` function that returns the registered instance. The
//! C++ constructor and destructor of such an interface are `register()` and
//! `unregister()`: the implementation calls them with its `Rc`. The slot is
//! per thread.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `SystemTray::Get()` is declared in `system_tray.h` but defined in a file
//!   outside this slice, so it is not here.
//! - `operator<<(std::ostream&, AuthenticationStage)` is declared in
//!   `login_screen_model.h`, but its definition is outside this slice.
//! - The inline `ProjectorSession::is_active()` is a trait method that
//!   returns the `active()` member of the implementation.
//!
//! ## Tests not ported
//!
//! None. The seven `TEST_F` of `holding_space_progress_unittest.cc` are in
//! `holding_space_progress.rs`.
//!
//! ## Differences from the C++
//!
//! - Types of other slices that this slice only passes on are stand-ins in
//!   `stand_ins`: marker traits with no methods.
//! - Types that the interfaces of `login_screen_model`, `saved_desk_delegate`
//!   and `system_tray` take from other slices are associated types of the
//!   trait. Those traits have no `Get()`, so they need no concrete type.
//! - `base::FilePath` is `std::path::PathBuf`, and `base::SafeBaseName` is a
//!   `&str`. `base::i18n::LanguageTag` is its tag as a `String`.
//! - `base::TickClock` is taken as a `chromium_base::time::Clock`, which has
//!   both the wall clock and the tick clock.
//! - `ui::mojom::MenuSourceType` and `NewScreencastPrecondition` are copied
//!   from their `.mojom` files in the source tree, since no crate has them.
//! - `base::expected<T, std::string>` is `Result<T, String>`.
//! - `u16string` texts are `String`.
//! - Binary data in `std::string` (image bytes) is `Vec<u8>`.
//! - `std::string_view` is `&str`.
//! - Enums with repeated or sentinel values use `const` items in their `impl`
//!   block, or in the module, with the C++ names in Rust case.
//! - DCHECK is `debug_assert!`. CHECK is `assert!`.
//! - Arithmetic in `HoldingSpaceProgress` wraps on overflow.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

/// Makes the process-wide slot of an interface: the C++ static `Get()`, and
/// what the constructor and destructor of the class do. `$check` is
/// `assert` for C++ CHECK and `debug_assert` for DCHECK.
macro_rules! interface_singleton {
    ($trait_name:ident, $slot:ident, $check:ident) => {
        thread_local! {
            static $slot: std::cell::RefCell<Option<std::rc::Weak<dyn $trait_name>>> =
                const { std::cell::RefCell::new(None) };
        }

        /// `Get()`: the registered instance, or `None` when there is none, or
        /// it has been dropped.
        pub fn get() -> Option<std::rc::Rc<dyn $trait_name>> {
            $slot.with(|slot| slot.borrow().as_ref().and_then(std::rc::Weak::upgrade))
        }

        /// The C++ constructor: makes `instance` the one that `get()` returns.
        pub fn register(instance: &std::rc::Rc<dyn $trait_name>) {
            $slot.with(|slot| {
                let mut slot = slot.borrow_mut();
                $check!(!slot.as_ref().is_some_and(|w| w.strong_count() > 0));
                *slot = Some(std::rc::Rc::downgrade(instance));
            });
        }

        /// The C++ destructor: clears `get()`, which must return `instance`.
        pub fn unregister(instance: &std::rc::Rc<dyn $trait_name>) {
            $slot.with(|slot| {
                let mut slot = slot.borrow_mut();
                $check!(slot
                    .as_ref()
                    .is_some_and(|w| std::ptr::addr_eq(w.as_ptr(), std::rc::Rc::as_ptr(instance))));
                *slot = None;
            });
        }
    };
}

pub mod stand_ins;

pub mod ambient_client;
pub mod app_menu_constants;
pub mod arc_notifications_host_initializer;
pub mod clipboard_history_controller;
pub mod default_user_image;
pub mod fwupd_download_client;
pub mod graduation_manager;
pub mod holding_space_constants;
pub mod holding_space_file;
pub mod holding_space_prefs;
pub mod holding_space_progress;
pub mod image_downloader;
pub mod lobster_enums;
pub mod lobster_feedback_preview;
pub mod lobster_image_candidate;
pub mod lobster_metrics_state_enums;
pub mod local_authentication_request_controller;
pub mod locale_update_controller;
pub mod login_screen_model;
pub mod message_center_ash;
pub mod parent_access_controller;
pub mod projector_controller;
pub mod projector_session;
pub mod saved_desk_delegate;
pub mod schedule_enums;
pub mod speech_recognition_availability;
pub mod system_tray;
pub mod toast_manager;

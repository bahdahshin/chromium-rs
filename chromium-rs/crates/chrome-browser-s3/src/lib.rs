// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser/ash` and
//! `chrome/browser/devtools` that are mostly types and constants.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `chrome/browser/ash/child_accounts/time_limits/app_types.h` and `.cc`:
//!   [`app_types`].
//! - `chrome/browser/ash/child_accounts/time_limits/app_time_policy_helpers.h`
//!   and `.cc`: [`app_time_policy_helpers`].
//! - `chrome/browser/ash/crostini/crostini_simple_types.h` and `.cc`:
//!   [`crostini_simple_types`].
//! - `chrome/browser/ash/guest_os/guest_id.h` and `.cc`: [`guest_id`].
//! - `chrome/browser/ash/input_method/autocorrect_enums.h`:
//!   [`autocorrect_enums`].
//! - `chrome/browser/ash/input_method/input_method_settings_consts.h`:
//!   [`input_method_settings_consts`].
//! - `chrome/browser/ash/login/configuration_keys.h` and `.cc`:
//!   [`configuration_keys`].
//! - `chrome/browser/ash/login/oobe_screen.h` and `.cc`: [`oobe_screen`].
//! - `chrome/browser/devtools/visual_logging.h` and `.cc`: [`visual_logging`].
//!
//! ## Not ported
//!
//! Nothing in these files is left out.
//!
//! ## Tests not ported
//!
//! All the tests of `app_types_unittest.cc` and `guest_id_unittest.cc` are
//! ported. The `EXPECT_CHECK_DEATH` checks are `#[should_panic]` tests, and
//! the `GTEST_SKIP` of `UpdateActiveTime` does not apply, since the Rust always
//! checks. The other files have no unit tests in the source tree.
//!
//! ## Differences from the C++
//!
//! - Names are in Rust style. Enum values are `CamelCase`, and `kMaxValue` is
//!   `MAX_VALUE`. Constants lose their `k` and are `SCREAMING_SNAKE_CASE`, so
//!   `kFooBar` is `FOO_BAR`.
//!   `AppActivity::ActiveTime` is [`app_types::ActiveTime`].
//! - `NOTREACHED()` and `CHECK()` in the C++ are `assert!` with a `# Panics`
//!   note, except where the text says otherwise. A `NOTREACHED()` that the C++
//!   reaches on data from the policy or the prefs returns `None` instead, and
//!   the caller returns `None` too.
//! - `base::Time::Now()` and `base::TimeTicks::Now()` are read from the
//!   system clock.
//! - `ScreenSummary` is created with [`oobe_screen::ScreenSummary::new`]. Its
//!   flags are false where the C++ leaves them uninitialized.
//! - The VM type of `vm_tools::apps::VmType` has no numbers and names in the
//!   tree. [`guest_id::VmTypeNumbers`] is the trait the caller supplies, and
//!   the functions that need them take it as a type parameter. The test fake
//!   has its own numbers. The C++ test uses `VmType::BAGUETTE`, which is not a
//!   variant of [`chrome_browser_s2::guest_os_types::VmType`], so the Rust test
//!   uses `Bruschetta` for it.
//! - The C++ `GetDict()` on a value that is not a dictionary ends the process.
//!   The Rust treats such an entry as not matching, and skips it.
//! - `GetContainerPrefValue()` returns a copy of the value, not a pointer.
//! - `MergeContainerPref()` merges dictionaries under the same key recursively,
//!   as `base::Value::Dict::Merge` does.
//! - `ResetTimeFromDict()` computes hours times 60 plus minutes in 64 bits. The
//!   C++ computes it in `int`.
//! - `AppLimitsFromDict()` keeps the first entry for an app id, as
//!   `std::map::emplace` does.
//! - `ContainerInfo::homedir` is a `PathBuf`. The C++ `base::FilePath` is
//!   built from a `std::string`.
//! - The C++ logs with `DLOG`, `LOG` and `LOG(WARNING)`. The Rust does not log.

pub mod app_time_policy_helpers;
pub mod app_types;
pub mod autocorrect_enums;
pub mod configuration_keys;
pub mod crostini_simple_types;
pub mod guest_id;
pub mod input_method_settings_consts;
pub mod oobe_screen;
pub mod visual_logging;

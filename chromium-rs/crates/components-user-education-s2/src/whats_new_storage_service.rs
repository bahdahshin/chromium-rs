// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/webui/whats_new_storage_service.h`.

use chromium_base::value::{Dict, List};
use std::collections::BTreeSet;

/// `whats_new::WhatsNewStorageService`: supplies the What's New registry with
/// a store. It keeps the order in which modules were enabled and the
/// milestone in which an edition was shown to the user.
///
/// The mutating methods take `&mut self`, because the registry owns the
/// store.
pub trait WhatsNewStorageService {
    /// Read-only access to the ordered list of enabled module names.
    fn read_module_data(&self) -> &List;
    /// Read-only access to the used editions, by name.
    fn read_edition_data(&self) -> &Dict;
    /// The version that the version page was last used for, if any.
    fn read_version_data(&self) -> Option<i32>;

    /// The version this edition was used for. `None` if unused.
    fn get_used_version(&self, edition_name: &str) -> Option<i32>;

    /// The name of the edition used for the current version, if any.
    fn find_edition_for_current_version(&self) -> Option<&str>;

    /// The position of the module in the queue of enabled modules. `-1` if
    /// the module is not in the queue.
    fn get_module_queue_position(&self, module_name: &str) -> i32;

    /// Whether an edition has ever been used.
    fn is_used_edition(&self, edition_name: &str) -> bool;

    /// Whether a version page was shown for the current milestone.
    fn was_version_page_used_for_current_milestone(&self) -> bool;

    /// Adds a module to the ordered list of enabled modules.
    fn set_module_enabled(&mut self, module_name: &str);

    /// Sets the "used version" of an edition.
    fn set_edition_used(&mut self, edition_name: &str);

    /// Records that a version page was shown for this milestone.
    fn set_version_used(&mut self);

    /// Clears modules from the stored data.
    fn clear_modules(&mut self, modules_to_clear: BTreeSet<String>);

    /// Clears editions from the stored data.
    fn clear_editions(&mut self, editions_to_clear: BTreeSet<String>);

    /// Resets all stored data, for manual testing.
    fn reset(&mut self);
}

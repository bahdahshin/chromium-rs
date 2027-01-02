// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/location_bar_model.h` and its `.cc`.
//!
//! [`LocationBarModel`] is the interface through which the UI reads the URL and
//! the security state of the page. The models of one window form a stack: the
//! model that was made last is the one that a window returns. The C++ keeps the
//! stack as a linked list of raw pointers in the window's user-data host. Here
//! [`LocationBarModelSlot`] is that host slot, a list where the last live entry
//! is the top, and [`LocationBarModelRegistration`] is the link of one model.
//!
//! `ui::UnownedUserDataHost` cannot hold a trait object, so the slot stands in
//! for the user data of `LocationBarModel`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_mojom::components::omnibox::browser::omnibox::PageClassification;
use components_download_s2::security_state::SecurityLevel;
use net_ssl_s1::cert_status_flags::CertStatus;
use ui_base_s1::image_model::VectorIcon;
use url_s2::gurl::GURL;

/// `LocationBarModel`: the URL and the security state of the page in a window.
pub trait LocationBarModel {
    /// `GetFormattedFullURL()`.
    fn get_formatted_full_url(&self) -> Vec<u16>;
    /// `GetURLForDisplay()`.
    fn get_url_for_display(&self) -> Vec<u16>;
    /// `GetURL()`.
    fn get_url(&self) -> GURL;
    /// `IsContextualTasksPage()`.
    fn is_contextual_tasks_page(&self) -> bool;
    /// `GetContextualTasksInnerFrameURL()`.
    fn get_contextual_tasks_inner_frame_url(&self) -> GURL;
    /// `GetSecurityLevel()`.
    fn get_security_level(&self) -> SecurityLevel;
    /// `GetCertStatus()`.
    fn get_cert_status(&self) -> CertStatus;
    /// `GetPageClassification(is_prefetch)`. C++ has `is_prefetch` default to
    /// false, so callers that do not prefetch pass `false`.
    fn get_page_classification(&self, is_prefetch: bool) -> PageClassification;
    /// `GetOmniboxComposeboxPageClassification()`.
    fn get_omnibox_compose_box_page_classification(&self) -> PageClassification;
    /// `GetVectorIcon()`.
    fn get_vector_icon(&self) -> &VectorIcon;
    /// `GetSecureDisplayText()`.
    fn get_secure_display_text(&self) -> Vec<u16>;
    /// `GetSecureAccessibilityText()`.
    fn get_secure_accessibility_text(&self) -> Vec<u16>;
    /// `ShouldDisplayURL()`.
    fn should_display_url(&self) -> bool;
    /// `IsOfflinePage()`.
    fn is_offline_page(&self) -> bool;
    /// `ShouldPreventElision()`.
    fn should_prevent_elision(&self) -> bool;
}

/// The slot of a window for its `LocationBarModel` stack.
///
/// Entries are kept in the order in which the models were made. The last live
/// entry is the top, which is what [`LocationBarModelSlot::get`] returns.
#[derive(Default)]
pub struct LocationBarModelSlot {
    entries: RefCell<Vec<(u64, Weak<dyn LocationBarModel>)>>,
    next_id: Cell<u64>,
}

impl LocationBarModelSlot {
    /// `LocationBarModel::From(window)`: the top model of the window, if any.
    pub fn get(&self) -> Option<Rc<dyn LocationBarModel>> {
        self.entries
            .borrow()
            .iter()
            .rev()
            .find_map(|(_, model)| model.upgrade())
    }

    /// Makes the entry of `model` the top one. Returns its id.
    fn push(&self, model: Weak<dyn LocationBarModel>) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        self.entries.borrow_mut().push((id, model));
        id
    }

    /// Removes the entry with `id`. The entries before and after it keep their
    /// order, so the top is unchanged unless the entry was the top.
    fn remove(&self, id: u64) {
        self.entries
            .borrow_mut()
            .retain(|(entry_id, _)| *entry_id != id);
    }
}

/// `LocationBarModel::LocationBarModel(host)`: the link of a model in the stack
/// of its window. Dropping it removes the model from the stack, as the C++
/// destructor does.
pub struct LocationBarModelRegistration {
    slot: Option<Rc<LocationBarModelSlot>>,
    id: u64,
}

impl LocationBarModelRegistration {
    /// `LocationBarModel()`: a model that is not in any window's stack.
    pub fn detached() -> Self {
        Self { slot: None, id: 0 }
    }

    /// `LocationBarModel(host)`: puts `model` on the top of the stack of
    /// `slot`.
    pub fn attach(slot: &Rc<LocationBarModelSlot>, model: &Rc<dyn LocationBarModel>) -> Self {
        let id = slot.push(Rc::downgrade(model));
        Self {
            slot: Some(Rc::clone(slot)),
            id,
        }
    }
}

impl Drop for LocationBarModelRegistration {
    /// `~LocationBarModel()`.
    fn drop(&mut self) {
        if let Some(slot) = &self.slot {
            slot.remove(self.id);
        }
    }
}

/// A window that owns a stack of location bar models, as the
/// `GetUnownedUserDataHost()` of the C++ window does.
pub trait HasLocationBarModelSlot {
    /// The slot where the window keeps its models.
    fn location_bar_model_slot(&self) -> &Rc<LocationBarModelSlot>;
}

/// `LocationBarModel::From(window)`: the top model of `window`, if any.
pub fn from_window(window: &dyn HasLocationBarModelSlot) -> Option<Rc<dyn LocationBarModel>> {
    window.location_bar_model_slot().get()
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/global_media_controls/public/media_item_manager.h`: the
//! interface of the manager of the media items.
//!
//! The observer, producer and dialog delegate are traits here, because their
//! implementations are in other slices. The manager holds them as `Weak`
//! references where the C++ keeps raw pointers.

use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use components_download_s1::media_notification_item::MediaNotificationItem;

/// `global_media_controls::MediaItemManager`.
pub trait MediaItemManager {
    /// `global_media_controls::MediaItemManagerObserver`.
    type Observer: ?Sized;
    /// `global_media_controls::MediaItemProducer`.
    type ItemProducer: ?Sized;
    /// `global_media_controls::MediaDialogDelegate`.
    type DialogDelegate: ?Sized;

    fn add_observer(&mut self, observer: Weak<Self::Observer>);
    fn remove_observer(&mut self, observer: &Weak<Self::Observer>);
    fn add_item_producer(&mut self, producer: Weak<Self::ItemProducer>);
    fn remove_item_producer(&mut self, producer: &Weak<Self::ItemProducer>);
    fn show_item(&mut self, id: &str);
    fn hide_item(&mut self, id: &str);
    fn refresh_item(&mut self, id: &str);
    fn on_items_changed(&mut self);
    /// `nullptr` in C++ clears the delegate, as `None` does here.
    fn set_dialog_delegate(&mut self, delegate: Option<Weak<Self::DialogDelegate>>);
    fn set_dialog_delegate_for_id(
        &mut self,
        delegate: Option<Weak<Self::DialogDelegate>>,
        id: &str,
    );
    fn focus_dialog(&mut self);
    fn hide_dialog(&mut self);
    fn has_active_items(&self) -> bool;
    fn has_frozen_items(&self) -> bool;
    fn has_open_dialog(&self) -> bool;
    /// `std::list<std::string>` in C++, in the same order.
    fn get_active_item_ids(&self) -> Vec<String>;
}

/// `global_media_controls::MediaItemManagerObserver`. The methods take `&self`,
/// because observers are held shared.
pub trait MediaItemManagerObserver {
    /// `OnItemListChanged()`.
    fn on_item_list_changed(&self);
    /// `OnMediaDialogOpened()`.
    fn on_media_dialog_opened(&self);
    /// `OnMediaDialogClosed()`.
    fn on_media_dialog_closed(&self);
}

/// `global_media_controls::MediaItemProducer`. The methods take `&self`,
/// because the manager holds the producers shared; a producer that changes
/// state does so through its own interior mutability.
pub trait MediaItemProducer {
    /// `media_message_center::MediaNotificationItem`.
    type Item: MediaNotificationItem + ?Sized;
    /// `global_media_controls::MediaItemUI`.
    type ItemUi: ?Sized;

    /// `GetMediaItem()`. `None` is a null `WeakPtr`.
    fn get_media_item(&self, id: &str) -> Option<Weak<Self::Item>>;
    /// `GetActiveControllableItemIds()`, in the order of `std::set`.
    fn get_active_controllable_item_ids(&self) -> BTreeSet<String>;
    /// `HasFrozenItems()`.
    fn has_frozen_items(&self) -> bool;
    /// `OnItemShown()`. The C++ default does nothing.
    fn on_item_shown(&self, _id: &str, _item_ui: Option<Weak<Self::ItemUi>>) {}
    /// `OnDialogDisplayed()`. The C++ default does nothing.
    fn on_dialog_displayed(&self) {}
    /// `IsItemActivelyPlaying()`.
    fn is_item_actively_playing(&self, id: &str) -> bool;
}

/// `global_media_controls::MediaDialogDelegate`. The methods take `&self`,
/// because the manager holds the delegate shared.
pub trait MediaDialogDelegate {
    /// `media_message_center::MediaNotificationItem`.
    type Item: ?Sized;
    /// `global_media_controls::MediaItemUI`.
    type ItemUi: ?Sized;

    /// `ShowMediaItem()`. Returns the `MediaItemUI` added to the dialog, or
    /// `None` for a null pointer.
    fn show_media_item(&self, id: &str, item: Weak<Self::Item>) -> Option<Weak<Self::ItemUi>>;
    /// `HideMediaItem()`.
    fn hide_media_item(&self, id: &str);
    /// `RefreshMediaItem()`. `None` is a null `WeakPtr`.
    fn refresh_media_item(&self, id: &str, item: Option<Weak<Self::Item>>);
    /// `HideMediaDialog()`.
    fn hide_media_dialog(&self);
    /// `Focus()`.
    fn focus(&self);
}

/// `MediaItemManager::GetWeakPtr()`. The C++ method returns a `WeakPtr` of the
/// object, which exists only while the owner holds it. The owner holds the
/// manager in an `Rc`, so the `Weak` comes from that `Rc`.
pub fn get_weak_ptr<T: ?Sized>(manager: &Rc<T>) -> Weak<T> {
    Rc::downgrade(manager)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn weak_ptr_expires_with_the_owner() {
        let manager = Rc::new(5);
        let weak = get_weak_ptr(&manager);
        assert_eq!(weak.upgrade().as_deref(), Some(&5));
        drop(manager);
        assert!(weak.upgrade().is_none());
    }
}

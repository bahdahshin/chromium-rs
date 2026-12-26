// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_manager.h` and `.cc`.
//!
//! The C++ base class keeps the notifications in a map and calls its
//! observers. The map is in a `RefCell`, so that an observer can call
//! [`NotificationManager::get_notification`] while it is notified. The
//! implementation keeps the [`NotificationManagerState`], and the trait has the
//! two functions that subclasses override.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromeos_ash_s7::notification::Notification;
use chromium_base::observers::ObserverList;

/// `NotificationManager::Observer`.
pub trait Observer {
    fn on_notifications_added(&self, _notification_ids: &[i64]) {}
    fn on_notifications_updated(&self, _notification_ids: &[i64]) {}
    fn on_notifications_removed(&self, _notification_ids: &[i64]) {}
}

/// The state that every notification manager keeps.
#[derive(Default)]
pub struct NotificationManagerState {
    id_to_notification_map: RefCell<HashMap<i64, Notification>>,
    observer_list: ObserverList<dyn Observer>,
}

/// `ash::phonehub::NotificationManager`.
pub trait NotificationManager {
    fn state(&self) -> &NotificationManagerState;

    /// Dismisses the notification with `notification_id`. Does nothing if no
    /// notification has this ID.
    fn dismiss_notification(&self, notification_id: i64);

    /// Sends an inline reply for the notification with `notification_id`.
    /// Does nothing if no notification has this ID.
    fn send_inline_reply(&self, notification_id: i64, inline_reply_text: &str);

    /// Returns a copy of the notification with `notification_id`, or `None` if
    /// there is none. The C++ returns a pointer that the next update may
    /// delete, so a copy is returned here.
    fn get_notification(&self, notification_id: i64) -> Option<Notification> {
        self.state()
            .id_to_notification_map
            .borrow()
            .get(&notification_id)
            .cloned()
    }

    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.state().observer_list.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.state().observer_list.remove(observer);
    }

    /// `SetNotificationsInternal()`: adds the notifications that are new, and
    /// updates the others. Notifications are handled in the order of their
    /// timestamp and then their ID. Equal notifications are handled once.
    fn set_notifications_internal(&self, notifications: &[Notification]) {
        // `Notification::partial_cmp` is `operator<`, which orders by the
        // timestamp and then the ID.
        let mut sorted: Vec<&Notification> = notifications.iter().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        sorted.dedup_by(|a, b| (*a).partial_cmp(*b) == Some(std::cmp::Ordering::Equal));

        let mut added_ids = Vec::new();
        let mut updated_ids = Vec::new();
        for notification in sorted {
            let id = notification.id();
            let mut map = self.state().id_to_notification_map.borrow_mut();
            if let std::collections::hash_map::Entry::Vacant(entry) = map.entry(id) {
                entry.insert(notification.clone());
                added_ids.push(id);
            } else {
                map.insert(id, notification.clone());
                updated_ids.push(id);
            }
        }
        normalize_id_set(&mut added_ids);
        normalize_id_set(&mut updated_ids);
        if !added_ids.is_empty() {
            self.notify_notifications_added(&added_ids);
        }
        if !updated_ids.is_empty() {
            self.notify_notifications_updated(&updated_ids);
        }
    }

    /// `RemoveNotificationsInternal()`: removes the notifications with the
    /// given IDs. This does not send a request to the phone.
    fn remove_notifications_internal(&self, notification_ids: &[i64]) {
        if notification_ids.is_empty() {
            return;
        }
        let ids = normalized(notification_ids);
        {
            let mut map = self.state().id_to_notification_map.borrow_mut();
            for id in &ids {
                map.remove(id);
            }
        }
        self.notify_notifications_removed(&ids);
    }

    /// `ClearNotificationsInternal()`: removes every notification.
    fn clear_notifications_internal(&self) {
        let removed_ids: Vec<i64> = {
            let map = self.state().id_to_notification_map.borrow();
            let mut ids: Vec<i64> = map.keys().copied().collect();
            normalize_id_set(&mut ids);
            ids
        };
        if !removed_ids.is_empty() {
            self.state().id_to_notification_map.borrow_mut().clear();
            self.notify_notifications_removed(&removed_ids);
        }
    }

    /// `NotifyNotificationsAdded()`.
    fn notify_notifications_added(&self, notification_ids: &[i64]) {
        self.state()
            .observer_list
            .notify(|observer| observer.on_notifications_added(notification_ids));
    }

    /// `NotifyNotificationsUpdated()`.
    fn notify_notifications_updated(&self, notification_ids: &[i64]) {
        self.state()
            .observer_list
            .notify(|observer| observer.on_notifications_updated(notification_ids));
    }

    /// `NotifyNotificationsRemoved()`.
    fn notify_notifications_removed(&self, notification_ids: &[i64]) {
        self.state()
            .observer_list
            .notify(|observer| observer.on_notifications_removed(notification_ids));
    }
}

/// Sorts the IDs and removes the repeats, as a `base::flat_set` does.
fn normalize_id_set(ids: &mut Vec<i64>) {
    ids.sort_unstable();
    ids.dedup();
}

fn normalized(ids: &[i64]) -> Vec<i64> {
    let mut ids = ids.to_vec();
    normalize_id_set(&mut ids);
    ids
}

/// `GetIdStream()`: the text of the IDs, each followed by a space, in the
/// order of the set. The text is for a log line, which is left out here, but
/// the function itself is ported.
pub fn get_id_stream(notification_ids: &[i64]) -> String {
    normalized(notification_ids)
        .iter()
        .map(|id| format!("{id} "))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_id_stream_lists_sorted_unique_ids_with_spaces() {
        assert_eq!("", get_id_stream(&[]));
        assert_eq!("1 ", get_id_stream(&[1]));
        assert_eq!("1 2 5 ", get_id_stream(&[5, 2, 1, 2]));
    }
}

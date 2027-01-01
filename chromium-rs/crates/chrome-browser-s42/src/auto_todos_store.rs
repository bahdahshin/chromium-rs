// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/context_hub/auto_todos/auto_todos_store.h.
//!
//! The C++ class is an interface with pure virtual methods. Here it is the
//! trait [`AutoTodosStore`]. Each C++ `OnceCallback` is a `Box<dyn FnOnce>`.

use std::rc::Rc;

use chrome_browser_s24::auto_todo_entry::AutoTodoEntry;

/// `AutoTodosStore::Observer`. The C++ observer is a `base::CheckedObserver`.
/// The store holds observers weakly, as `base::ObserverList` does.
pub trait AutoTodosStoreObserver {
    /// `OnAutoTodosChanged(base::span<const AutoTodoEntry>)`.
    fn on_auto_todos_changed(&self, entries: &[AutoTodoEntry]);
}

/// `AutoTodosStore::OperationCallback`: `base::OnceCallback<void(bool success)>`.
pub type OperationCallback = Box<dyn FnOnce(bool)>;

/// `AutoTodosStore::GetAllItemsCallback`.
pub type GetAllItemsCallback = Box<dyn FnOnce(Vec<AutoTodoEntry>)>;

/// `AutoTodosStore`.
pub trait AutoTodosStore {
    /// `AddObserver(Observer*)`.
    fn add_observer(&mut self, observer: &Rc<dyn AutoTodosStoreObserver>);

    /// `RemoveObserver(Observer*)`.
    fn remove_observer(&mut self, observer: &Rc<dyn AutoTodosStoreObserver>);

    /// Adds or replaces a single item in the store.
    /// If `item.id` is empty, a unique ID is assigned.
    fn add_or_update_item(&mut self, item: AutoTodoEntry, callback: OperationCallback);

    /// Adds or replaces multiple items in the store.
    /// If `item.id` is empty, a unique ID is assigned.
    fn add_all_todos(&mut self, items: &[AutoTodoEntry], callback: OperationCallback);

    /// Deletes a single item by its ID.
    fn delete_item(&mut self, id: &str, callback: OperationCallback);

    /// Deletes a third-party item matching the given tab ID.
    fn delete_item_by_tab_id(&mut self, tab_id: i64, callback: OperationCallback);

    /// Clears all items from the store.
    fn clear(&mut self, callback: Box<dyn FnOnce()>);

    /// Clears all 1P items from the store.
    fn clear_first_party_todos(&mut self, callback: OperationCallback);

    /// Clears all 3P items from the store.
    fn clear_third_party_todos(&mut self, callback: OperationCallback);

    /// Deletes any expired items from the store based on TTL.
    fn delete_expired_entries(&mut self, callback: OperationCallback);

    /// Retrieves all items currently stored in the store.
    fn get_all_items(&self, callback: GetAllItemsCallback);
}

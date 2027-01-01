// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/feature_promo/impl/typed_data_collection.h`
//! and `typed_data_collection.cc`.
//!
//! [`OwnedTypedDataCollection`] owns typed data, one entry per identifier.
//! [`UnownedTypedDataCollection`] looks up data that another collection owns.
//!
//! ## Differences from the C++
//!
//! - Each entry is an `Rc<RefCell<dyn TypedDataBase>>`. Lookups therefore return
//!   [`Ref`] or [`RefMut`] guards, not references. An unowned collection keeps
//!   its entries alive. The C++ requires the owner to outlive the unowned
//!   collection, and that rule is not needed here. Data is destroyed when the
//!   last collection that holds it is dropped.
//! - The C++ overloads that take `UntypedIdentifier` or
//!   `TypedIdentifier<UntypedIdentifier, T>` are `contains` and `contains_typed`.
//!   `Insert` of a `unique_ptr` is [`OwnedTypedDataCollection::insert_data`]
//!   and `Insert` of a value is [`OwnedTypedDataCollection::insert`].
//! - `Unowned::Add(TypedData<T>&)` takes the `Rc` that owns the data, because a
//!   reference in Rust cannot share the data with the owner.
//! - The C++ `CHECK` calls are `assert!` and `panic!`, with a `# Panics` note.

use std::cell::{Ref, RefCell, RefMut};
use std::collections::BTreeMap;
use std::rc::Rc;

use ui_base_s3::typed_identifier::TypedIdentifier;

use crate::typed_data::{TypedData, TypedDataBase, UntypedIdentifier};

/// A shared, mutable entry of a collection.
pub(crate) type Entry = Rc<RefCell<dyn TypedDataBase>>;

/// One element of an [`OwnedTypedDataCollection`]. `identifier` is kept outside
/// the `RefCell`, so that a lookup never borrows an entry that is borrowed
/// mutably.
#[derive(Clone)]
struct OwnedEntry {
    identifier: UntypedIdentifier,
    data: Entry,
}

/// `TypedIdentifier` borrowed from the entry, as a mutable guard.
fn typed_mut<T: 'static>(
    entry: &Entry,
    id: TypedIdentifier<UntypedIdentifier, T>,
) -> RefMut<'_, T> {
    RefMut::map(entry.borrow_mut(), |data| data.as_typed_mut(id).get_mut())
}

/// `TypedIdentifier` borrowed from the entry, as a shared guard.
fn typed_ref<T: 'static>(entry: &Entry, id: TypedIdentifier<UntypedIdentifier, T>) -> Ref<'_, T> {
    Ref::map(entry.borrow(), |data| data.as_typed(id).get())
}

/// Class which owns typed data, with one element per `TypedIdentifier<T>`. The
/// data is stored at a stable address until it is freed.
///
/// Data is destroyed in the reverse order in which it was added.
///
/// Lookups are linear in the number of entries. For fast lookups, create an
/// [`UnownedTypedDataCollection`] from this collection.
#[derive(Default)]
pub struct OwnedTypedDataCollection {
    data: Vec<OwnedEntry>,
}

impl Drop for OwnedTypedDataCollection {
    /// `~OwnedTypedDataCollection()`: calls `free_all`, so that the data is
    /// destroyed in the reverse order in which it was added.
    fn drop(&mut self) {
        self.free_all();
    }
}

impl OwnedTypedDataCollection {
    /// `OwnedTypedDataCollection()`: an empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// `size()`.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// `FreeAll()`: frees all data, from the last added to the first.
    pub fn free_all(&mut self) {
        while let Some(entry) = self.data.pop() {
            drop(entry);
        }
    }

    /// `Append(OwnedTypedDataCollection other)`: moves the elements of `other` to
    /// the end of this collection.
    ///
    /// # Panics
    ///
    /// Panics if an identifier of `other` is already in this collection.
    pub fn append(&mut self, mut other: OwnedTypedDataCollection) {
        for entry in std::mem::take(&mut other.data) {
            assert!(
                !self.contains(entry.identifier),
                "Duplicate value in collection: {}",
                entry.identifier.get_name()
            );
            self.data.push(entry);
        }
    }

    /// `Contains(UntypedIdentifier)`: whether data with `id` is present.
    pub fn contains(&self, id: UntypedIdentifier) -> bool {
        self.lookup(id).is_some()
    }

    /// `Contains(TypedIdentifier<UntypedIdentifier, T>)`.
    pub fn contains_typed<T>(&self, id: TypedIdentifier<UntypedIdentifier, T>) -> bool {
        self.contains(id.identifier())
    }

    /// `Insert(std::unique_ptr<TypedData<T>>)`: puts `data` into the collection
    /// and returns the newly added value. The C++ takes ownership through the
    /// `unique_ptr`, and here the value is moved in.
    ///
    /// # Panics
    ///
    /// Panics if the identifier of `data` is already in the collection.
    pub fn insert_data<T: 'static>(&mut self, data: TypedData<T>) -> RefMut<'_, T> {
        let id = data.typed_identifier();
        assert!(
            !self.contains(id.identifier()),
            "Duplicate value in collection: {}",
            id.identifier().get_name()
        );
        let entry: Entry = Rc::new(RefCell::new(data));
        self.data.push(OwnedEntry {
            identifier: id.identifier(),
            data: entry,
        });
        self.last_mut(id)
    }

    /// `Insert(TypedData<T>)`: puts `data` into the collection and returns the
    /// newly added value.
    ///
    /// # Panics
    ///
    /// Panics if the identifier of `data` is already in the collection.
    pub fn insert<T: 'static>(&mut self, data: TypedData<T>) -> RefMut<'_, T> {
        self.insert_data(data)
    }

    /// `InsertOrAssign(id, value)`: sets the value of the existing data with `id`
    /// to `value`, or adds the data if it is not present. An existing
    /// `TypedData` is not replaced, so its destruction order does not change.
    pub fn insert_or_assign<T: 'static>(
        &mut self,
        id: TypedIdentifier<UntypedIdentifier, T>,
        value: T,
    ) -> RefMut<'_, T> {
        match self.position(id.identifier()) {
            Some(index) => {
                let mut typed = self.entry_mut(index, id);
                *typed = value;
                typed
            }
            None => self.emplace(id, value),
        }
    }

    /// `Emplace(id, args...)`: constructs new data with `id` and `value`, and
    /// returns it.
    ///
    /// # Panics
    ///
    /// Panics if `id` is already in the collection.
    pub fn emplace<T: 'static>(
        &mut self,
        id: TypedIdentifier<UntypedIdentifier, T>,
        value: T,
    ) -> RefMut<'_, T> {
        self.insert(TypedData::new(id, value))
    }

    /// `GetIfPresent(id)`: the value with `id`, or `None` if it is not found.
    pub fn get_if_present<T: 'static>(
        &self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> Option<Ref<'_, T>> {
        let entry = self.lookup(id.identifier())?;
        Some(typed_ref(&entry.data, id))
    }

    /// `GetIfPresent(id)` for mutable access to the value.
    pub fn get_if_present_mut<T: 'static>(
        &self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> Option<RefMut<'_, T>> {
        let entry = self.lookup(id.identifier())?;
        Some(typed_mut(&entry.data, id))
    }

    /// `operator[](id) const`: the value with `id`, which must be present.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not in the collection.
    pub fn index<T: 'static>(&self, id: TypedIdentifier<UntypedIdentifier, T>) -> Ref<'_, T> {
        match self.get_if_present(id) {
            Some(value) => value,
            None => panic!(
                "Expected collection to contain element {}",
                id.identifier().get_name()
            ),
        }
    }

    /// `operator[](id)`: the value with `id`, for mutable access. It must be
    /// present.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not in the collection.
    pub fn index_mut<T: 'static>(
        &self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> RefMut<'_, T> {
        match self.get_if_present_mut(id) {
            Some(value) => value,
            None => panic!(
                "Expected collection to contain element {}",
                id.identifier().get_name()
            ),
        }
    }

    /// `Lookup(id)`: the entry with `id`, or `None`.
    fn lookup(&self, id: UntypedIdentifier) -> Option<&OwnedEntry> {
        self.data.iter().find(|entry| entry.identifier == id)
    }

    /// The index of the entry with `id`, or `None`.
    fn position(&self, id: UntypedIdentifier) -> Option<usize> {
        self.data.iter().position(|entry| entry.identifier == id)
    }

    /// The value of the entry at `index`, for mutable access.
    fn entry_mut<T: 'static>(
        &self,
        index: usize,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> RefMut<'_, T> {
        match self.data.get(index) {
            Some(entry) => typed_mut(&entry.data, id),
            None => panic!("entry index out of range"),
        }
    }

    /// The value of the entry that was added last.
    fn last_mut<T: 'static>(&self, id: TypedIdentifier<UntypedIdentifier, T>) -> RefMut<'_, T> {
        match self.data.last() {
            Some(entry) => typed_mut(&entry.data, id),
            None => panic!("no entry was added"),
        }
    }
}

/// Provides a lookup for typed data that another object or scope owns.
///
/// Data is added from an [`OwnedTypedDataCollection`] with [`Self::add_from`] or
/// [`Self::add_all`], or with [`Self::add`].
#[derive(Default)]
pub struct UnownedTypedDataCollection {
    lookup: BTreeMap<UntypedIdentifier, Entry>,
}

impl UnownedTypedDataCollection {
    /// Test support: replaces the entry with `id` by `entry`, or removes it if
    /// `entry` is `None`. Returns the entry that was there before.
    #[cfg(test)]
    pub(crate) fn replace_entry_for_testing(
        &mut self,
        id: UntypedIdentifier,
        entry: Option<Entry>,
    ) -> Option<Entry> {
        let old = self.lookup.remove(&id);
        if let Some(entry) = entry {
            self.lookup.insert(id, entry);
        }
        old
    }

    /// `UnownedTypedDataCollection()`: an empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// `UnownedTypedDataCollection(OwnedTypedDataCollection& source)`: a lookup
    /// of all the data in `source`.
    ///
    /// # Panics
    ///
    /// Panics if two entries of `source` have the same identifier.
    pub fn from_owned(source: &OwnedTypedDataCollection) -> Self {
        let mut result = Self::new();
        result.add_all(source);
        result
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.lookup.is_empty()
    }

    /// `size()`.
    pub fn len(&self) -> usize {
        self.lookup.len()
    }

    /// `contains(UntypedIdentifier)`.
    pub fn contains(&self, id: UntypedIdentifier) -> bool {
        self.lookup.contains_key(&id)
    }

    /// `contains(TypedIdentifier<UntypedIdentifier, T>)`.
    pub fn contains_typed<T>(&self, id: TypedIdentifier<UntypedIdentifier, T>) -> bool {
        self.contains(id.identifier())
    }

    /// `ReleaseAllReferences()`: clears the lookup and releases its references.
    pub fn release_all_references(&mut self) {
        self.lookup.clear();
    }

    /// `Add(TypedData<T>& data)`: adds the entry `data`, which is owned by the
    /// caller in the `Rc`. Adding a reference that is already present is a no-op.
    ///
    /// # Panics
    ///
    /// Panics if another entry with the same identifier is present.
    pub fn add<T: 'static>(&mut self, data: &Rc<RefCell<TypedData<T>>>) {
        let entry: Entry = data.clone();
        let identifier = data.borrow().identifier();
        self.add_impl(identifier, entry);
    }

    /// `AddFrom(id, source)`: adds the entry with `id` from `source`.
    ///
    /// # Panics
    ///
    /// Panics if `source` does not contain `id`, or if another entry with the same
    /// identifier is present.
    pub fn add_from(&mut self, id: UntypedIdentifier, source: &OwnedTypedDataCollection) {
        match source.lookup(id) {
            Some(entry) => {
                let entry = entry.data.clone();
                self.add_impl(id, entry);
            }
            None => panic!("Did not find expected entry in source: {}", id.get_name()),
        }
    }

    /// `AddFrom(TypedIdentifier<UntypedIdentifier, T>, source)`.
    ///
    /// # Panics
    ///
    /// As [`Self::add_from`].
    pub fn add_from_typed<T>(
        &mut self,
        id: TypedIdentifier<UntypedIdentifier, T>,
        source: &OwnedTypedDataCollection,
    ) {
        self.add_from(id.identifier(), source);
    }

    /// `AddAll(source)`: adds all the entries of `source`.
    ///
    /// # Panics
    ///
    /// Panics if two entries have the same identifier.
    pub fn add_all(&mut self, source: &OwnedTypedDataCollection) {
        for entry in &source.data {
            self.add_impl(entry.identifier, entry.data.clone());
        }
    }

    /// `GetIfPresent(id)`: the value with `id`, or `None`.
    pub fn get_if_present<T: 'static>(
        &self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> Option<Ref<'_, T>> {
        let entry = self.lookup.get(&id.identifier())?;
        Some(typed_ref(entry, id))
    }

    /// `GetIfPresent(id)` for mutable access to the value.
    pub fn get_if_present_mut<T: 'static>(
        &self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> Option<RefMut<'_, T>> {
        let entry = self.lookup.get(&id.identifier())?;
        Some(typed_mut(entry, id))
    }

    /// `operator[](id) const`: the value with `id`, which must be present.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not in the lookup.
    pub fn index<T: 'static>(&self, id: TypedIdentifier<UntypedIdentifier, T>) -> Ref<'_, T> {
        match self.get_if_present(id) {
            Some(value) => value,
            None => panic!(
                "Expected collection to contain element {}",
                id.identifier().get_name()
            ),
        }
    }

    /// `operator[](id)`: the value with `id`, for mutable access. It must be
    /// present.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not in the lookup.
    pub fn index_mut<T: 'static>(
        &self,
        id: TypedIdentifier<UntypedIdentifier, T>,
    ) -> RefMut<'_, T> {
        match self.get_if_present_mut(id) {
            Some(value) => value,
            None => panic!(
                "Expected collection to contain element {}",
                id.identifier().get_name()
            ),
        }
    }

    /// `AddImpl(id, data)`: adds the entry. Adding the same entry again is a
    /// no-op.
    ///
    /// # Panics
    ///
    /// Panics if another entry with `id` is present.
    fn add_impl(&mut self, id: UntypedIdentifier, data: Entry) {
        match self.lookup.get(&id) {
            Some(existing) => assert!(
                Rc::ptr_eq(existing, &data),
                "Duplicate value in collection: {}",
                id.get_name()
            ),
            None => {
                self.lookup.insert(id, data);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Port of `test::ScopedTypedData` (`impl/scoped_typed_data.h`). The C++
    //! object restores the collection when it goes out of scope. This stand-in
    //! does that in [`ScopedTypedData::end`], because it cannot keep a borrow of
    //! the collection while the test uses it.

    use std::cell::{Ref, RefCell, RefMut};
    use std::rc::Rc;

    use ui_base_s3::typed_identifier::TypedIdentifier;

    use super::{Entry, UnownedTypedDataCollection};
    use crate::typed_data::{TypedData, UntypedIdentifier};

    /// Replaces the data with `id` in an [`UnownedTypedDataCollection`] until
    /// [`ScopedTypedData::end`] is called, then restores the original data if
    /// there was any.
    pub(crate) struct ScopedTypedData<T: 'static> {
        id: TypedIdentifier<UntypedIdentifier, T>,
        data: Rc<RefCell<TypedData<T>>>,
        old_value: Option<Entry>,
    }

    impl<T: 'static> ScopedTypedData<T> {
        /// `ScopedTypedData(collection, id, args...)`.
        pub(crate) fn new(
            collection: &mut UnownedTypedDataCollection,
            id: TypedIdentifier<UntypedIdentifier, T>,
            value: T,
        ) -> Self {
            let data = Rc::new(RefCell::new(TypedData::new(id, value)));
            let entry: Entry = data.clone();
            let old_value = collection.replace_entry_for_testing(id.identifier(), Some(entry));
            Self {
                id,
                data,
                old_value,
            }
        }

        /// `operator*() const`.
        pub(crate) fn get(&self) -> Ref<'_, T> {
            Ref::map(self.data.borrow(), |data| data.get())
        }

        /// `operator*()`.
        pub(crate) fn get_mut(&self) -> RefMut<'_, T> {
            RefMut::map(self.data.borrow_mut(), |data| data.get_mut())
        }

        /// The end of the scope: removes the data and restores the old data.
        pub(crate) fn end(self, collection: &mut UnownedTypedDataCollection) {
            collection.replace_entry_for_testing(self.id.identifier(), None);
            if let Some(old) = self.old_value {
                collection.replace_entry_for_testing(self.id.identifier(), Some(old));
            }
        }
    }
}

#[cfg(test)]
#[path = "typed_data_collection_unittest.rs"]
mod unittest;

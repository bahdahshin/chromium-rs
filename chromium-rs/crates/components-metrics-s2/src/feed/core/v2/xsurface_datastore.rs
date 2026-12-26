// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/xsurface_datastore.{h,cc}`.
//!
//! The XSurface datastore is a key-value store that can change the display of
//! UI elements. A slice holds some of its entries, and an aggregate reads
//! several slices as one.
//!
//! The C++ `base::ObserverList` holds raw pointers that the caller keeps
//! alive. Here the observers are `Rc`s that the list holds weakly, as
//! [`ObserverList`] does. `FindEntry` returns an owned copy of the value,
//! because a borrow could not outlive the `RefCell` that holds it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;

/// `feed::XsurfaceDatastoreDataWriter`: write access to a datastore.
pub trait XsurfaceDatastoreDataWriter {
    /// Adds or replaces the entry `key`.
    fn update_datastore_entry(&self, key: &str, value: &str);

    /// Removes the entry `key`, if there is one.
    fn remove_datastore_entry(&self, key: &str);
}

/// `XsurfaceDatastoreDataReader::Observer`: is told of changes to the entries
/// that a reader has.
pub trait XsurfaceDatastoreDataReaderObserver {
    /// An entry has been added or updated. `source` is the reader that has it.
    fn datastore_entry_updated(&self, source: &dyn XsurfaceDatastoreDataReader, key: &str);

    /// An entry has been removed. `source` is the reader that had it.
    fn datastore_entry_removed(&self, source: &dyn XsurfaceDatastoreDataReader, key: &str);
}

/// `feed::XsurfaceDatastoreDataReader`: read access to a datastore.
pub trait XsurfaceDatastoreDataReader {
    /// Begins observing. Entries that are there before this call are read with
    /// [`XsurfaceDatastoreDataReader::get_all_entries`].
    fn add_observer(&self, observer: &Rc<dyn XsurfaceDatastoreDataReaderObserver>);

    /// Stops observing.
    fn remove_observer(&self, observer: &Rc<dyn XsurfaceDatastoreDataReaderObserver>);

    /// Returns the value of the entry `key`, or `None` if there is none.
    fn find_entry(&self, key: &str) -> Option<String>;

    /// Returns all the stored entries, sorted by key.
    fn get_all_entries(&self) -> BTreeMap<String, String>;
}

/// `feed::XsurfaceDatastoreSlice`: a set of data exported to the datastore.
pub struct XsurfaceDatastoreSlice {
    observers: ObserverList<dyn XsurfaceDatastoreDataReaderObserver>,
    entries: RefCell<BTreeMap<String, String>>,
}

impl Default for XsurfaceDatastoreSlice {
    fn default() -> Self {
        Self {
            observers: ObserverList::default(),
            entries: RefCell::new(BTreeMap::new()),
        }
    }
}

impl XsurfaceDatastoreSlice {
    /// Creates an empty slice.
    pub fn new() -> Self {
        Self::default()
    }
}

impl XsurfaceDatastoreDataWriter for XsurfaceDatastoreSlice {
    fn update_datastore_entry(&self, key: &str, value: &str) {
        self.entries
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned());
        self.observers
            .notify(|observer| observer.datastore_entry_updated(self, key));
    }

    /// `RemoveDatastoreEntry`. Removing a key that does not exist changes
    /// nothing and notifies nobody. The C++ code logs a warning then, which is
    /// not ported.
    fn remove_datastore_entry(&self, key: &str) {
        // The borrow ends before the observers run.
        let removed = self.entries.borrow_mut().remove(key).is_some();
        if !removed {
            return;
        }
        self.observers
            .notify(|observer| observer.datastore_entry_removed(self, key));
    }
}

impl XsurfaceDatastoreDataReader for XsurfaceDatastoreSlice {
    fn add_observer(&self, observer: &Rc<dyn XsurfaceDatastoreDataReaderObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn XsurfaceDatastoreDataReaderObserver>) {
        self.observers.remove(observer);
    }

    fn find_entry(&self, key: &str) -> Option<String> {
        self.entries.borrow().get(key).cloned()
    }

    fn get_all_entries(&self) -> BTreeMap<String, String> {
        self.entries.borrow().clone()
    }
}

/// `feed::XsurfaceDatastoreAggregate`: reads several readers as one.
///
/// It assumes that each source has its own keys, so that no key is in two of
/// them. The sources are not owned: a source that has been dropped is skipped.
pub struct XsurfaceDatastoreAggregate {
    observers: ObserverList<dyn XsurfaceDatastoreDataReaderObserver>,
    sources: Vec<Weak<dyn XsurfaceDatastoreDataReader>>,
    /// The observer that the aggregate gives each source, which passes the
    /// source's events on to the observers of the aggregate.
    forwarder: Rc<Forwarder>,
}

/// Observes the sources of an aggregate on its behalf. It refers back to the
/// aggregate weakly, so that the two do not keep each other alive.
struct Forwarder {
    aggregate: Weak<XsurfaceDatastoreAggregate>,
}

impl XsurfaceDatastoreDataReaderObserver for Forwarder {
    fn datastore_entry_updated(&self, _source: &dyn XsurfaceDatastoreDataReader, key: &str) {
        if let Some(aggregate) = self.aggregate.upgrade() {
            aggregate
                .observers
                .notify(|observer| observer.datastore_entry_updated(&*aggregate, key));
        }
    }

    fn datastore_entry_removed(&self, _source: &dyn XsurfaceDatastoreDataReader, key: &str) {
        if let Some(aggregate) = self.aggregate.upgrade() {
            aggregate
                .observers
                .notify(|observer| observer.datastore_entry_removed(&*aggregate, key));
        }
    }
}

impl XsurfaceDatastoreAggregate {
    /// Creates an aggregate of `sources`, and observes each of them.
    pub fn new(sources: Vec<Weak<dyn XsurfaceDatastoreDataReader>>) -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            let forwarder = Rc::new(Forwarder {
                aggregate: weak.clone(),
            });
            let observer: Rc<dyn XsurfaceDatastoreDataReaderObserver> = forwarder.clone();
            for source in sources.iter().filter_map(Weak::upgrade) {
                source.add_observer(&observer);
            }
            XsurfaceDatastoreAggregate {
                observers: ObserverList::default(),
                sources,
                forwarder,
            }
        })
    }

    /// The sources that are still alive.
    fn live_sources(&self) -> impl Iterator<Item = Rc<dyn XsurfaceDatastoreDataReader>> + '_ {
        self.sources.iter().filter_map(Weak::upgrade)
    }

    fn observer(&self) -> Rc<dyn XsurfaceDatastoreDataReaderObserver> {
        self.forwarder.clone()
    }
}

impl Drop for XsurfaceDatastoreAggregate {
    fn drop(&mut self) {
        let observer = self.observer();
        for source in self.live_sources() {
            source.remove_observer(&observer);
        }
    }
}

impl XsurfaceDatastoreDataReader for XsurfaceDatastoreAggregate {
    fn add_observer(&self, observer: &Rc<dyn XsurfaceDatastoreDataReaderObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn XsurfaceDatastoreDataReaderObserver>) {
        self.observers.remove(observer);
    }

    fn find_entry(&self, key: &str) -> Option<String> {
        // Each key is in one source, so the first source with it is the one.
        self.live_sources()
            .find_map(|source| source.find_entry(key))
    }

    /// The entries of all sources. When two sources have the same key, the
    /// first one wins, as `std::map::insert` does.
    fn get_all_entries(&self) -> BTreeMap<String, String> {
        let mut result = BTreeMap::new();
        for source in self.live_sources() {
            for (key, value) in source.get_all_entries() {
                result.entry(key).or_insert(value);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The address of a reader, to tell sources apart as the C++ pointer does.
    fn address(source: &dyn XsurfaceDatastoreDataReader) -> usize {
        std::ptr::from_ref(source).cast::<()>() as usize
    }

    /// Records the events it is told of: (event, key, source address).
    #[derive(Default)]
    struct RecordingObserver {
        events: RefCell<Vec<(&'static str, String, usize)>>,
    }

    impl XsurfaceDatastoreDataReaderObserver for RecordingObserver {
        fn datastore_entry_updated(&self, source: &dyn XsurfaceDatastoreDataReader, key: &str) {
            self.events
                .borrow_mut()
                .push(("updated", key.to_owned(), address(source)));
        }

        fn datastore_entry_removed(&self, source: &dyn XsurfaceDatastoreDataReader, key: &str) {
            self.events
                .borrow_mut()
                .push(("removed", key.to_owned(), address(source)));
        }
    }

    fn as_source(slice: &Rc<XsurfaceDatastoreSlice>) -> Weak<dyn XsurfaceDatastoreDataReader> {
        let source: Rc<dyn XsurfaceDatastoreDataReader> = slice.clone();
        Rc::downgrade(&source)
    }

    #[test]
    fn update_datastore_entry_stores_data() {
        let data = XsurfaceDatastoreSlice::new();
        data.update_datastore_entry("a", "b");
        data.update_datastore_entry("c", "d");
        assert_eq!(Some("b".to_owned()), data.find_entry("a"));
        assert_eq!(
            BTreeMap::from([
                ("a".to_owned(), "b".to_owned()),
                ("c".to_owned(), "d".to_owned()),
            ]),
            data.get_all_entries()
        );
    }

    #[test]
    fn remove_datastore_entry_removes_data() {
        let data = XsurfaceDatastoreSlice::new();
        data.update_datastore_entry("a", "b");
        data.update_datastore_entry("c", "d");
        data.remove_datastore_entry("c");
        assert_eq!(None, data.find_entry("c"));
        assert_eq!(
            BTreeMap::from([("a".to_owned(), "b".to_owned())]),
            data.get_all_entries()
        );
    }

    #[test]
    fn remove_datastore_entry_non_existing_does_nothing() {
        let data = XsurfaceDatastoreSlice::new();
        data.remove_datastore_entry("x");
        assert!(data.get_all_entries().is_empty());
    }

    #[test]
    fn aggregate_empty_data_access() {
        let data = XsurfaceDatastoreAggregate::new(Vec::new());
        assert!(data.get_all_entries().is_empty());
        assert_eq!(None, data.find_entry("x"));
    }

    #[test]
    fn aggregate_two_slices_data_access() {
        let one = Rc::new(XsurfaceDatastoreSlice::new());
        one.update_datastore_entry("one/1", "1");
        let two = Rc::new(XsurfaceDatastoreSlice::new());
        two.update_datastore_entry("two/2", "2");
        two.update_datastore_entry("two/3", "3");
        let data = XsurfaceDatastoreAggregate::new(vec![as_source(&one), as_source(&two)]);

        assert_eq!(
            BTreeMap::from([
                ("one/1".to_owned(), "1".to_owned()),
                ("two/2".to_owned(), "2".to_owned()),
                ("two/3".to_owned(), "3".to_owned()),
            ]),
            data.get_all_entries()
        );
        assert_eq!(None, data.find_entry("x"));
        assert_eq!(Some("1".to_owned()), data.find_entry("one/1"));
        assert_eq!(Some("2".to_owned()), data.find_entry("two/2"));
    }

    #[test]
    fn aggregate_first_source_wins_for_a_repeated_key() {
        // The C++ std::map insert keeps the first value of a key.
        let one = Rc::new(XsurfaceDatastoreSlice::new());
        one.update_datastore_entry("k", "first");
        let two = Rc::new(XsurfaceDatastoreSlice::new());
        two.update_datastore_entry("k", "second");
        let data = XsurfaceDatastoreAggregate::new(vec![as_source(&one), as_source(&two)]);
        assert_eq!(Some("first".to_owned()), data.find_entry("k"));
        assert_eq!(
            BTreeMap::from([("k".to_owned(), "first".to_owned())]),
            data.get_all_entries()
        );
    }

    #[test]
    fn aggregate_two_slices_events_are_observed() {
        let one = Rc::new(XsurfaceDatastoreSlice::new());
        one.update_datastore_entry("one/pre-existing", "no-events");
        let two = Rc::new(XsurfaceDatastoreSlice::new());
        two.update_datastore_entry("two/pre-existing", "no-events");
        let data = XsurfaceDatastoreAggregate::new(vec![as_source(&one), as_source(&two)]);

        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn XsurfaceDatastoreDataReaderObserver> = observer.clone();
        data.add_observer(&observer_dyn);

        let aggregate = address(&*data);
        one.update_datastore_entry("one/1", "1");
        two.update_datastore_entry("one/1", "2");
        one.remove_datastore_entry("one/1");
        assert_eq!(
            vec![
                ("updated", "one/1".to_owned(), aggregate),
                ("updated", "one/1".to_owned(), aggregate),
                ("removed", "one/1".to_owned(), aggregate),
            ],
            *observer.events.borrow()
        );

        // Stop observing, ensure events are not sent.
        data.remove_observer(&observer_dyn);
        one.update_datastore_entry("one/1", "3");
        assert_eq!(3, observer.events.borrow().len());
    }

    #[test]
    fn dropping_the_aggregate_stops_its_observation_of_the_sources() {
        let one = Rc::new(XsurfaceDatastoreSlice::new());
        {
            let _data = XsurfaceDatastoreAggregate::new(vec![as_source(&one)]);
        }
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn XsurfaceDatastoreDataReaderObserver> = observer.clone();
        one.add_observer(&observer_dyn);
        one.update_datastore_entry("k", "v");
        assert_eq!(1, observer.events.borrow().len());
        assert_eq!(address(&*one), observer.events.borrow()[0].2);
    }
}

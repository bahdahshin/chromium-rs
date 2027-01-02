// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/ukm/singular_ukm_entry.h` and `.cc`: a UKM entry that can be
//! built several times, where only the last build is recorded.
//!
//! The C++ interface is a mojo pipe to the browser process. Here the receiver
//! is the object that [`create_singular_ukm_interface`] returns, and calls go
//! to it directly: `Submit` stores the entry at once, and the receiver records
//! the stored entry when it is dropped. The C++ records it once the pipe has
//! closed, on the receiver's sequence.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::thread::{self, ThreadId};

use chromium_mojom::services::metrics::public::mojom::ukm_interface::{
    SingularUkmInterface, UkmEntry,
};
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_recorder;

#[cfg(test)]
mod tests;

/// The entry type of a [`SingularUkmEntry`]: the C++ template parameter
/// `UkmEntry`, which derives from `UkmEntryBuilderBase`.
pub trait SingularEntry {
    /// `UkmEntry(source_id)`: an entry with no metrics.
    fn new_entry(source_id: SourceId) -> Self;

    /// `TakeEntry()` of `UkmEntryBuilderBase`: the entry, which is no longer
    /// available after this call.
    fn take_entry(&mut self) -> Option<Box<UkmEntry>>;
}

/// `MojoSingularUkmInterface`: the browser side of the interface. It keeps the
/// last submitted entry, and records it when it is dropped.
struct MojoSingularUkmInterface {
    /// The UkmEntry containing any submitted metrics.
    entry: RefCell<Option<UkmEntry>>,
}

impl SingularUkmInterface for MojoSingularUkmInterface {
    fn submit(&self, entry: UkmEntry) {
        *self.entry.borrow_mut() = Some(entry);
    }
}

impl Drop for MojoSingularUkmInterface {
    /// When the connection is lost the current UkmEntry is recorded, if there
    /// is a recorder.
    fn drop(&mut self) {
        let entry = self.entry.get_mut().take();
        if let (Some(entry), Some(recorder)) = (entry, ukm_recorder::get()) {
            recorder.add_entry(Box::new(entry));
        }
    }
}

/// `CreateSingularUkmInterface()`: the receiver of a new interface. The
/// returned object is the remote side, and dropping it ends the interface.
pub fn create_singular_ukm_interface() -> Box<dyn SingularUkmInterface> {
    Box::new(MojoSingularUkmInterface {
        entry: RefCell::new(None),
    })
}

/// `ukm::SingularUkmEntry<UkmEntry>`. Entries are built with
/// [`SingularUkmEntry::builder`]. The entry is recorded when this object is
/// dropped, and only the last built entry is recorded.
///
/// The object is used on the thread that created it: the C++ sequence checker
/// is a debug check here.
pub struct SingularUkmEntry<T: SingularEntry> {
    /// The SourceId to be used by new entries.
    source_id: SourceId,
    interface: Box<dyn SingularUkmInterface>,
    /// The thread that the sequence checker is bound to.
    owner: ThreadId,
    _entry: PhantomData<fn() -> T>,
}

impl<T: SingularEntry> SingularUkmEntry<T> {
    /// `SingularUkmEntry::Create(source_id)`.
    pub fn create(source_id: SourceId) -> Box<Self> {
        Box::new(Self {
            source_id,
            interface: create_singular_ukm_interface(),
            owner: thread::current().id(),
            _entry: PhantomData,
        })
    }

    /// `Builder()`: a new builder. Dropping it submits the entry it built.
    pub fn builder(&self) -> EntryBuilder<'_, T> {
        self.check_sequence();
        EntryBuilder {
            entry: T::new_entry(self.source_id),
            singular_ukm_entry: self,
        }
    }

    /// `DCHECK_CALLED_ON_VALID_SEQUENCE`.
    fn check_sequence(&self) {
        debug_assert_eq!(
            thread::current().id(),
            self.owner,
            "SingularUkmEntry is used on the sequence it was created on"
        );
    }
}

impl<T: SingularEntry> Drop for SingularUkmEntry<T> {
    fn drop(&mut self) {
        self.check_sequence();
    }
}

/// `SingularUkmEntry::EntryBuilder`. It gives access to the entry through
/// [`EntryBuilder::entry`], and submits the entry when it is dropped.
pub struct EntryBuilder<'a, T: SingularEntry> {
    /// The current entry being built.
    entry: T,
    singular_ukm_entry: &'a SingularUkmEntry<T>,
}

impl<T: SingularEntry> EntryBuilder<'_, T> {
    /// The underlying entry, as `operator->` gives it.
    pub fn entry(&mut self) -> &mut T {
        &mut self.entry
    }
}

impl<T: SingularEntry> Drop for EntryBuilder<'_, T> {
    fn drop(&mut self) {
        self.singular_ukm_entry.check_sequence();
        // The entry is taken only here, so it is always present.
        if let Some(entry) = self.entry.take_entry() {
            self.singular_ukm_entry.interface.submit(*entry);
        }
    }
}

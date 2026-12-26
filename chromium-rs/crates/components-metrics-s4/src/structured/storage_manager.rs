//! Port of `components/metrics/structured/storage_manager.{h,cc}`.
//!
//! The C++ `StorageManager` is an `EventStorage<StructuredEventProto>` whose
//! subclasses implement the storage. This slice has only its delegate part:
//! the [`StorageManager`] struct holds the delegate, and a subclass keeps one
//! and implements `EventStorage`.

use std::rc::{Rc, Weak};

use super::lib::event_buffer::FlushedKey;

/// `StorageManager::StorageDelegate`: an object that uses the Storage Manager
/// to store events.
pub trait StorageDelegate {
    /// Called when a buffer has been flushed to disk. Takes `&self`, since the
    /// delegate is held through a `Weak` and shared with its owner.
    fn on_flushed(&self, key: &FlushedKey);
}

/// `metrics::structured::StorageManager`, the delegate part.
#[derive(Default)]
pub struct StorageManager {
    /// The owner of `self`. The C++ holds a raw pointer, and this is a `Weak`
    /// so that the Storage Manager does not keep its owner alive.
    delegate: Option<Weak<dyn StorageDelegate>>,
}

impl StorageManager {
    /// `StorageManager()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `set_delegate`: should only be called by the owner of `self`.
    pub fn set_delegate(&mut self, delegate: &Rc<dyn StorageDelegate>) {
        self.delegate = Some(Rc::downgrade(delegate));
    }

    /// `unset_delegate`: removes the delegate if it is `delegate`.
    pub fn unset_delegate(&mut self, delegate: &Rc<dyn StorageDelegate>) {
        let is_current = self
            .delegate
            .as_ref()
            .is_some_and(|current| Weak::ptr_eq(current, &Rc::downgrade(delegate)));
        if is_current {
            self.delegate = None;
        }
    }

    /// `NotifyOnFlushed`: tells the delegate that a buffer was flushed. Does
    /// nothing if there is no live delegate.
    pub fn notify_on_flushed(&self, key: &FlushedKey) {
        if let Some(delegate) = self.delegate.as_ref().and_then(Weak::upgrade) {
            delegate.on_flushed(key);
        }
    }
}

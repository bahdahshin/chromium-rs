// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/storage_policy_observer.h` and `.cc`.
//!
//! The C++ class runs a `StoragePolicyObserverIOThread` on the IO thread, which
//! listens to the special storage policy there and posts `OnPolicyChanged` back
//! to the thread of the observer. Rust's observer list holds `Rc` values and
//! is not thread safe, so the policy observer runs on the task queue that it is
//! given. The posts that the C++ code makes between the two threads are posts
//! between two task queues of this thread: `io_task_runner` for the
//! registration and its removal, and `reply_task_runner` for the notification.
//! The reply carries a `Weak` reference to the observer, which makes the
//! notification a no-op when the observer is gone, as the `WeakPtr` does in C++.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::components::services::storage::public::mojom::storage_policy_update::StoragePolicyUpdate;
use chromium_mojom::url::mojom::origin::Origin as MojomOrigin;
use sql_s1::special_storage_policy::{SpecialStoragePolicy, SpecialStoragePolicyObserver};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `ApplyPolicyUpdatesCallback`: a `base::RepeatingCallback` that gets the
/// updates of a change in the policies of some origins.
pub type ApplyPolicyUpdatesCallback = Box<dyn Fn(Vec<StoragePolicyUpdate>)>;

/// `StoragePolicyObserver::OriginState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OriginState {
    /// Storage for this origin should be purged on shutdown.
    should_purge_on_shutdown: bool,
    /// The last value of `should_purge_on_shutdown` that was communicated.
    will_purge_on_shutdown: bool,
}

/// One entry of `origin_state_`: the origin's `GURL` and its state.
#[derive(Clone, Debug)]
struct Entry {
    origin: GURL,
    state: OriginState,
}

/// `StoragePolicyObserver`'s members that the IO thread's notification reaches.
///
/// The map is keyed by the spec of the origin's `GURL`, which is the order that
/// `GURL::operator<` gives in C++.
struct Core {
    origin_state: RefCell<BTreeMap<Vec<u8>, Entry>>,
    callback: ApplyPolicyUpdatesCallback,
    storage_policy: Option<Rc<dyn SpecialStoragePolicy>>,
}

impl Core {
    /// `ShouldPurgeOnShutdown`.
    fn should_purge_on_shutdown(&self, origin: &GURL) -> bool {
        let Some(storage_policy) = &self.storage_policy else {
            return false;
        };
        if !storage_policy.is_storage_session_only(origin) {
            return false;
        }
        if storage_policy.is_storage_protected(origin) {
            return false;
        }
        true
    }

    /// `AddPolicyUpdate`: updates the state of `entry`, and returns the update
    /// to send when the value changed.
    fn add_policy_update(&self, entry: &mut Entry) -> Option<StoragePolicyUpdate> {
        let state = &mut entry.state;
        state.should_purge_on_shutdown = self.should_purge_on_shutdown(&entry.origin);
        if state.should_purge_on_shutdown == state.will_purge_on_shutdown {
            return None;
        }
        state.will_purge_on_shutdown = state.should_purge_on_shutdown;
        Some(StoragePolicyUpdate {
            origin: mojom_origin(&Origin::create(&Url::default(), &entry.origin)),
            purge_on_shutdown: state.should_purge_on_shutdown,
        })
    }

    /// `OnPolicyChanged`: sends the updates of all the tracked origins.
    fn on_policy_changed(&self) {
        // The map is not borrowed while the callback runs, so the callback may
        // start or stop tracking origins.
        let policy_updates: Vec<StoragePolicyUpdate> = {
            let mut origin_state = self.origin_state.borrow_mut();
            origin_state
                .values_mut()
                .filter_map(|entry| self.add_policy_update(entry))
                .collect()
        };
        if policy_updates.is_empty() {
            return;
        }
        (self.callback)(policy_updates);
    }

    /// `StartTrackingOrigins`.
    fn start_tracking_origins(&self, origins: &[Origin]) {
        let mut added: Vec<Vec<u8>> = Vec::new();
        {
            let mut origin_state = self.origin_state.borrow_mut();
            for origin in origins {
                // If the origin exists, the insert fails, and its state is
                // unchanged.
                let origin_url = gurl_from_bytes(&origin.serialize());
                let key = origin_url.spec().to_vec();
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    origin_state.entry(key.clone())
                {
                    slot.insert(Entry {
                        origin: origin_url,
                        state: OriginState::default(),
                    });
                    added.push(key);
                }
            }
        }
        if added.is_empty() {
            return;
        }
        self.on_policy_changed_for_origins(&added);
    }

    /// `OnPolicyChangedForOrigins`: sends the updates of the origins with the
    /// given keys, in that order.
    fn on_policy_changed_for_origins(&self, keys: &[Vec<u8>]) {
        let policy_updates: Vec<StoragePolicyUpdate> = {
            let mut origin_state = self.origin_state.borrow_mut();
            let mut updates = Vec::new();
            for key in keys {
                if let Some(entry) = origin_state.get_mut(key) {
                    updates.extend(self.add_policy_update(entry));
                }
            }
            updates
        };
        if policy_updates.is_empty() {
            return;
        }
        (self.callback)(policy_updates);
    }

    /// `ShouldPurgeOnShutdownForTesting`.
    fn should_purge_on_shutdown_for_testing(&self, origin: &Origin) -> bool {
        let origin_url = gurl_from_bytes(&origin.serialize());
        self.should_purge_on_shutdown(&origin_url)
    }
}

/// `GURL(origin.Serialize())`.
fn gurl_from_bytes(bytes: &[u8]) -> GURL {
    GURL::from_bytes(&Url::default(), bytes)
}

/// The `url::Origin` as the mojom `url.mojom.Origin`. Scheme and host are ASCII
/// for the origins that the URL parser canonicalizes, so no byte is replaced.
///
/// `nonce_if_opaque` is left unset, also for an opaque origin. `url-s3` exposes
/// the nonce only through `get_nonce_for_testing`, and the C++ code does not
/// reach an opaque origin here, because `Serialize()` of one is not a valid URL.
fn mojom_origin(origin: &Origin) -> MojomOrigin {
    MojomOrigin {
        scheme: String::from_utf8_lossy(origin.scheme()).into_owned(),
        host: String::from_utf8_lossy(origin.host()).into_owned(),
        port: origin.port(),
        nonce_if_opaque: None,
    }
}

/// `StoragePolicyObserverIOThread`: the policy observer that forwards each
/// `OnPolicyChanged` of the special storage policy to the owner's thread.
struct IoThreadObserver {
    reply_task_runner: Rc<TaskQueue>,
    observer: Weak<Core>,
}

impl SpecialStoragePolicyObserver for IoThreadObserver {
    fn on_policy_changed(&self) {
        let observer = self.observer.clone();
        // The reply is dropped when the observer is gone, as the C++ WeakPtr
        // makes the bound method a no-op.
        let _ = self.reply_task_runner.post(move || {
            if let Some(core) = observer.upgrade() {
                core.on_policy_changed();
            }
        });
    }
}

/// `storage::StoragePolicyObserver`: tracks the origins whose storage is
/// session only, and reports the changes of their purge-on-shutdown state.
pub struct StoragePolicyObserver {
    core: Rc<Core>,
    /// `io_task_runner`: where the policy observer is registered and removed.
    io_task_runner: Rc<TaskQueue>,
    /// The policy observer that is registered with the storage policy. `None`
    /// when there is no storage policy.
    io_observer: Option<Rc<dyn SpecialStoragePolicyObserver>>,
}

impl StoragePolicyObserver {
    /// `StoragePolicyObserver(callback, io_task_runner, storage_policy)`.
    ///
    /// `reply_task_runner` is the queue of the observer's thread. It is the
    /// `SequencedTaskRunner::GetCurrentDefault()` of the C++ constructor, which
    /// has no equivalent in Rust.
    pub fn new(
        callback: ApplyPolicyUpdatesCallback,
        io_task_runner: Rc<TaskQueue>,
        reply_task_runner: Rc<TaskQueue>,
        storage_policy: Option<Rc<dyn SpecialStoragePolicy>>,
    ) -> Self {
        let core = Rc::new(Core {
            origin_state: RefCell::new(BTreeMap::new()),
            callback,
            storage_policy: storage_policy.clone(),
        });
        let mut observer = Self {
            core: Rc::clone(&core),
            io_task_runner,
            io_observer: None,
        };
        let Some(storage_policy) = storage_policy else {
            return observer;
        };
        // `SequenceBound<StoragePolicyObserverIOThread>` constructs the
        // observer on the IO task runner, which adds it to the policy.
        let io_observer: Rc<dyn SpecialStoragePolicyObserver> = Rc::new(IoThreadObserver {
            reply_task_runner,
            observer: Rc::downgrade(&core),
        });
        observer.io_observer = Some(Rc::clone(&io_observer));
        let _ = observer.io_task_runner.post(move || {
            storage_policy.add_observer(&io_observer);
        });
        observer
    }

    /// `StartTrackingOrigin`: the same as [`Self::start_tracking_origins`] with
    /// one origin.
    pub fn start_tracking_origin(&self, origin: &Origin) {
        self.start_tracking_origins(std::slice::from_ref(origin));
    }

    /// `StartTrackingOrigins`. Tracking an origin that is already tracked does
    /// nothing.
    pub fn start_tracking_origins(&self, origins: &[Origin]) {
        self.core.start_tracking_origins(origins);
    }

    /// `StopTrackingOrigin`. Stopping an origin that is not tracked does
    /// nothing.
    pub fn stop_tracking_origin(&self, origin: &Origin) {
        let origin_url = gurl_from_bytes(&origin.serialize());
        self.core
            .origin_state
            .borrow_mut()
            .remove(origin_url.spec());
    }

    /// `OnPolicyChanged`, called by the policy observer when the policy changed.
    pub fn on_policy_changed(&self) {
        self.core.on_policy_changed();
    }

    /// `ShouldPurgeOnShutdownForTesting`.
    pub fn should_purge_on_shutdown_for_testing(&self, origin: &Origin) -> bool {
        self.core.should_purge_on_shutdown_for_testing(origin)
    }
}

impl Drop for StoragePolicyObserver {
    /// The C++ destructor destroys the `SequenceBound` observer, which removes
    /// it from the policy on the IO thread. The removal is posted to the same
    /// queue as the registration, so it runs after it.
    fn drop(&mut self) {
        let Some(io_observer) = self.io_observer.take() else {
            return;
        };
        let Some(storage_policy) = self.core.storage_policy.clone() else {
            return;
        };
        let _ = self.io_task_runner.post(move || {
            storage_policy.remove_observer(&io_observer);
        });
    }
}

#[cfg(test)]
mod tests;

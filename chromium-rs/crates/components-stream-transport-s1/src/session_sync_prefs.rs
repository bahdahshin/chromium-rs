// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync_sessions/session_sync_prefs.{h,cc}`.
//!
//! Reads and writes the preferences of session sync: the flag of local data
//! that is out of sync, and the hidden foreign sessions of the per-device tab
//! visibility settings.
//!
//! The C++ class holds a raw `PrefService*`. Here the service is shared with
//! an `Rc`, which the pref change registrar needs too. The feature flag of
//! `IsDeviceTabVisibilityEnabled()` is read from a [`FeatureList`] that the
//! caller passes, because `chromium-base` has no global feature list.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::value::Value;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_sync_s1::base::features::DEVICE_TAB_VISIBILITY_SETTINGS;

/// `kLocalDataOutOfSync`.
const LOCAL_DATA_OUT_OF_SYNC: &str = "sync.local_data_out_of_sync";

/// `kDeviceTabVisibilityHiddenSessions`: a dictionary mapping the foreign
/// session tags of the devices whose tabs are hidden in this profile to `true`.
/// Sessions are visible by default, and are removed from the dictionary when
/// they are unhidden, or once session sync no longer tracks them.
const DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS: &str = "sync.device_tab_visibility_hidden_sessions";

/// `SessionVisibility`: the visibility state of a foreign session's tabs in
/// this profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionVisibility {
    Visible,
    Hidden,
}

/// `SessionSyncPrefs`.
pub struct SessionSyncPrefs {
    pref_service: Rc<PrefService>,
    /// Dropping the registrar stops the observation, so it is kept alive here.
    _pref_change_registrar: PrefChangeRegistrar,
    /// Set while the unknown hidden sessions are pruned, so that the pruning
    /// does not notify the subscribers.
    is_garbage_collecting: Rc<Cell<bool>>,
    session_visibility_changed_closure_list: Rc<CallbackList<()>>,
}

impl SessionSyncPrefs {
    /// `RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        registry.register_boolean_pref(LOCAL_DATA_OUT_OF_SYNC, false, NO_REGISTRATION_FLAGS);
        registry
            .register_dictionary_pref(DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS, NO_REGISTRATION_FLAGS);
    }

    /// `IsDeviceTabVisibilityEnabled`: whether the `DeviceTabVisibilitySettings`
    /// feature is enabled in `features`. Always false on Android and iOS.
    pub fn is_device_tab_visibility_enabled(features: &FeatureList) -> bool {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return false;
        }
        features.is_enabled(&DEVICE_TAB_VISIBILITY_SETTINGS)
    }

    /// The stateless `GetSessionVisibility` overload: the visibility of
    /// `session_tag` in `pref_service`, without a subscription to its changes.
    pub fn get_session_visibility_from_service(
        pref_service: &PrefService,
        session_tag: &str,
    ) -> SessionVisibility {
        if pref_service
            .get_dict(DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS)
            .contains_key(session_tag)
        {
            SessionVisibility::Hidden
        } else {
            SessionVisibility::Visible
        }
    }

    /// The constructor. The registrar observes the hidden sessions preference,
    /// and notifies the subscribers of [`Self::subscribe_to_session_visibility_changed`].
    pub fn new(pref_service: Rc<PrefService>) -> Self {
        let pref_change_registrar = PrefChangeRegistrar::default();
        pref_change_registrar.init(&pref_service);
        let is_garbage_collecting = Rc::new(Cell::new(false));
        let session_visibility_changed_closure_list = Rc::new(CallbackList::<()>::default());

        let observer_list = Rc::clone(&session_visibility_changed_closure_list);
        let garbage_collecting = Rc::clone(&is_garbage_collecting);
        pref_change_registrar.add(
            DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS,
            Rc::new(move |_path: &str| {
                if garbage_collecting.get() {
                    return;
                }
                observer_list.notify(&());
            }),
        );

        Self {
            pref_service,
            _pref_change_registrar: pref_change_registrar,
            is_garbage_collecting,
            session_visibility_changed_closure_list,
        }
    }

    /// `GetLocalDataOutOfSync`.
    ///
    /// Tracks whether the local representation of which sync nodes map to which
    /// tabs (of the current local session) is inconsistent. This happens when
    /// a foreign client deems the local session stale and deletes it. The
    /// local nodes are not re-created at once, which could lead to ping-pong
    /// sequences. They are re-created when another local navigation proves
    /// that the session is still relevant. The flag is stored across restarts,
    /// so that quick restarts do not wipe the local tab data.
    pub fn get_local_data_out_of_sync(&self) -> bool {
        self.pref_service.get_boolean(LOCAL_DATA_OUT_OF_SYNC)
    }

    /// `SetLocalDataOutOfSync`.
    pub fn set_local_data_out_of_sync(&self, local_data_out_of_sync: bool) {
        self.pref_service
            .set_boolean(LOCAL_DATA_OUT_OF_SYNC, local_data_out_of_sync);
    }

    /// `GetSessionVisibility`: the visibility of the foreign session `session_tag`.
    pub fn get_session_visibility(&self, session_tag: &str) -> SessionVisibility {
        Self::get_session_visibility_from_service(&self.pref_service, session_tag)
    }

    /// `SetSessionVisibility`. Only hidden sessions are stored. Unhiding a session
    /// removes its entry, so that the preference stays sparse. Setting the
    /// visibility that the session has already does nothing, and notifies no one.
    pub fn set_session_visibility(&self, session_tag: &str, visibility: SessionVisibility) {
        if self.get_session_visibility(session_tag) == visibility {
            return;
        }
        let mut update =
            ScopedDictPrefUpdate::new(&self.pref_service, DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS);
        update.get(|dict| match visibility {
            SessionVisibility::Hidden => {
                dict.insert(session_tag.to_owned(), Value::Bool(true));
            }
            SessionVisibility::Visible => {
                dict.remove(session_tag);
            }
        });
    }

    /// `GarbageCollectUnknownHiddenSessions`: removes the hidden session entries
    /// whose tags are not in `tracked_session_tags`. The subscribers are not
    /// notified, so that the caller can commit its own notification.
    pub fn garbage_collect_unknown_hidden_sessions(&self, tracked_session_tags: &BTreeSet<String>) {
        let unknown_tags: Vec<String> = self
            .pref_service
            .get_dict(DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS)
            .into_keys()
            .filter(|session_tag| !tracked_session_tags.contains(session_tag))
            .collect();
        if unknown_tags.is_empty() {
            return;
        }

        // The pruning suppresses the change notifications, as the C++
        // `base::AutoReset` does. The flag is cleared again on every path.
        self.is_garbage_collecting.set(true);
        let mut update =
            ScopedDictPrefUpdate::new(&self.pref_service, DEVICE_TAB_VISIBILITY_HIDDEN_SESSIONS);
        update.get(|dict| {
            for session_tag in &unknown_tags {
                dict.remove(session_tag);
            }
        });
        drop(update);
        self.is_garbage_collecting.set(false);
    }

    /// `SubscribeToSessionVisibilityChanged`: `cb` runs when the visibility
    /// preference changes, until the returned subscription is dropped.
    pub fn subscribe_to_session_visibility_changed(&self, cb: impl Fn() + 'static) -> Subscription {
        self.session_visibility_changed_closure_list
            .add(move |_: &()| cb())
    }
}

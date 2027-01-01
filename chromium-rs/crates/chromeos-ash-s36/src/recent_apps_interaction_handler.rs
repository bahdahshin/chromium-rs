// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/recent_apps_interaction_handler.{h,cc}`.
//!
//! `RecentAppsInteractionHandler` is an abstract class in C++. Here it is the
//! trait [`RecentAppsInteractionHandler`]: the methods that are pure virtual in
//! C++ are required methods, and the others are provided methods. The state
//! that the C++ class keeps (the observer lists, the UI state and the user
//! states) is [`RecentAppsInteractionHandlerBase`], which each implementation
//! holds and exposes through [`RecentAppsInteractionHandler::base`].

use std::rc::Rc;

use ash_public_s2::eche_connection_status_handler::EcheConnectionStatusHandler;
use chromeos_ash_s10::recent_app_click_observer::RecentAppClickObserver;
use chromeos_ash_s7::notification::AppMetadata;
use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use chromium_mojom::ash::webui::eche_app_ui::mojom::eche_app::AppStreamLaunchEntryPoint;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::App;

/// `RecentAppsInteractionHandler::Observer`: told when the recent apps view
/// needs a refresh, when the access state of the feature changes, or when the
/// recent apps list changes.
pub trait Observer {
    /// `OnRecentAppsUiStateUpdated()`.
    fn on_recent_apps_ui_state_updated(&self);
}

/// `RecentAppsInteractionHandler::RecentAppsUiState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RecentAppsUiState {
    /// The feature is either not supported, or supported but disabled by the
    /// user.
    #[default]
    Hidden,
    /// The feature is supported and enabled but no recent app has been added
    /// yet.
    PlaceholderView,
    /// A bootstrap connection with the phone is being attempted.
    Loading,
    /// The bootstrap connection has failed.
    ConnectionFailed,
    /// There is a recent app that can be displayed.
    ItemsVisible,
}

/// `RecentAppsInteractionHandler::UserState`: whether work apps and
/// notifications are on for one user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserState {
    pub user_id: i64,
    /// The state when the user turns work apps and notifications on or off.
    pub is_enabled: bool,
}

/// The data members of the C++ class.
pub struct RecentAppsInteractionHandlerBase {
    recent_app_click_observer_list: ObserverList<dyn RecentAppClickObserver>,
    observer_list: ObserverList<dyn Observer>,
    user_states: Vec<UserState>,
    /// `ui_state_`: the state of the recent apps UI.
    ui_state: RecentAppsUiState,
}

impl RecentAppsInteractionHandlerBase {
    /// The protected constructor of the C++ class.
    pub fn new() -> Self {
        Self {
            recent_app_click_observer_list: ObserverList::default(),
            observer_list: ObserverList::default(),
            user_states: Vec::new(),
            ui_state: RecentAppsUiState::Hidden,
        }
    }
}

impl Default for RecentAppsInteractionHandlerBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `RecentAppsInteractionHandler`: the API of the Phone Hub recent apps.
pub trait RecentAppsInteractionHandler {
    /// The state of the class.
    fn base(&self) -> &RecentAppsInteractionHandlerBase;

    /// The state of the class, mutable.
    fn base_mut(&mut self) -> &mut RecentAppsInteractionHandlerBase;

    /// `SetConnectionStatusHandler(handler)`. `None` is the null pointer of C++.
    fn set_connection_status_handler(
        &mut self,
        eche_connection_status_handler: Option<&EcheConnectionStatusHandler>,
    );

    /// `NotifyRecentAppClicked(app_metadata, entrypoint)`.
    fn notify_recent_app_clicked(
        &mut self,
        app_metadata: &AppMetadata,
        entrypoint: AppStreamLaunchEntryPoint,
    );

    /// `NotifyRecentAppAddedOrUpdated(app_metadata, last_accessed_timestamp)`.
    fn notify_recent_app_added_or_updated(
        &mut self,
        app_metadata: &AppMetadata,
        last_accessed_timestamp: Time,
    );

    /// `FetchRecentAppMetadataList()`.
    fn fetch_recent_app_metadata_list(&mut self) -> Vec<AppMetadata>;

    /// `SetStreamableApps(streamable_apps)`.
    fn set_streamable_apps(&mut self, streamable_apps: &[AppMetadata]);

    /// `RemoveStreamableApp(streamable_app)`.
    fn remove_streamable_app(&mut self, streamable_app: App);

    /// `AddRecentAppClickObserver(observer)`.
    fn add_recent_app_click_observer(&self, observer: &Rc<dyn RecentAppClickObserver>) {
        self.base().recent_app_click_observer_list.add(observer);
    }

    /// `RemoveRecentAppClickObserver(observer)`.
    fn remove_recent_app_click_observer(&self, observer: &Rc<dyn RecentAppClickObserver>) {
        self.base().recent_app_click_observer_list.remove(observer);
    }

    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.base().observer_list.add(observer);
    }

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.base().observer_list.remove(observer);
    }

    /// `ui_state()`.
    fn ui_state(&self) -> RecentAppsUiState {
        self.base().ui_state
    }

    /// `user_states()`.
    fn user_states(&self) -> Vec<UserState> {
        self.base().user_states.clone()
    }

    /// `set_user_states(user_states)`.
    fn set_user_states(&mut self, user_states: &[UserState]) {
        self.base_mut().user_states = user_states.to_vec();
    }

    /// `set_ui_state_for_testing(ui_state)`.
    fn set_ui_state_for_testing(&mut self, ui_state: RecentAppsUiState) {
        self.base_mut().ui_state = ui_state;
    }

    /// `NotifyRecentAppsViewUiStateUpdated()`: tells every observer.
    fn notify_recent_apps_view_ui_state_updated(&self) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_recent_apps_ui_state_updated());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// Counts the notifications it receives.
    #[derive(Default)]
    struct CountingObserver {
        count: Cell<usize>,
    }

    impl Observer for CountingObserver {
        fn on_recent_apps_ui_state_updated(&self) {
            self.count.set(self.count.get() + 1);
        }
    }

    /// An implementation for the tests. It records the calls that the
    /// required methods receive.
    #[derive(Default)]
    struct TestHandler {
        base: RecentAppsInteractionHandlerBase,
        connection_status_handler_set: RefCell<Vec<bool>>,
        removed_streamable_apps: RefCell<Vec<App>>,
    }

    impl RecentAppsInteractionHandler for TestHandler {
        fn base(&self) -> &RecentAppsInteractionHandlerBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut RecentAppsInteractionHandlerBase {
            &mut self.base
        }

        fn set_connection_status_handler(
            &mut self,
            eche_connection_status_handler: Option<&EcheConnectionStatusHandler>,
        ) {
            self.connection_status_handler_set
                .borrow_mut()
                .push(eche_connection_status_handler.is_some());
        }

        fn notify_recent_app_clicked(
            &mut self,
            _app_metadata: &AppMetadata,
            _entrypoint: AppStreamLaunchEntryPoint,
        ) {
        }

        fn notify_recent_app_added_or_updated(
            &mut self,
            _app_metadata: &AppMetadata,
            _last_accessed_timestamp: Time,
        ) {
        }

        fn fetch_recent_app_metadata_list(&mut self) -> Vec<AppMetadata> {
            Vec::new()
        }

        fn set_streamable_apps(&mut self, _streamable_apps: &[AppMetadata]) {}

        fn remove_streamable_app(&mut self, streamable_app: App) {
            self.removed_streamable_apps
                .borrow_mut()
                .push(streamable_app);
        }
    }

    #[test]
    fn ui_state_starts_hidden_and_can_be_set_for_testing() {
        let mut handler = TestHandler::default();
        assert_eq!(handler.ui_state(), RecentAppsUiState::Hidden);
        handler.set_ui_state_for_testing(RecentAppsUiState::ItemsVisible);
        assert_eq!(handler.ui_state(), RecentAppsUiState::ItemsVisible);
    }

    #[test]
    fn user_states_round_trip() {
        let mut handler = TestHandler::default();
        assert!(handler.user_states().is_empty());
        let states = [
            UserState {
                user_id: 1,
                is_enabled: true,
            },
            UserState {
                user_id: 2,
                is_enabled: false,
            },
        ];
        handler.set_user_states(&states);
        assert_eq!(handler.user_states(), states.to_vec());
    }

    #[test]
    fn observers_are_notified_until_removed() {
        let handler = TestHandler::default();
        let observer = Rc::new(CountingObserver::default());
        let as_observer: Rc<dyn Observer> = observer.clone();
        handler.add_observer(&as_observer);
        handler.notify_recent_apps_view_ui_state_updated();
        assert_eq!(observer.count.get(), 1);
        handler.remove_observer(&as_observer);
        handler.notify_recent_apps_view_ui_state_updated();
        assert_eq!(observer.count.get(), 1);
    }

    #[test]
    fn a_dropped_observer_is_not_notified() {
        let handler = TestHandler::default();
        let observer = Rc::new(CountingObserver::default());
        let as_observer: Rc<dyn Observer> = observer.clone();
        handler.add_observer(&as_observer);
        drop(as_observer);
        drop(observer);
        handler.notify_recent_apps_view_ui_state_updated();
    }

    #[test]
    fn required_methods_record_their_input() {
        let mut handler = TestHandler::default();
        handler.set_connection_status_handler(None);
        assert_eq!(*handler.connection_status_handler_set.borrow(), [false]);
        handler.remove_streamable_app(App::default());
        assert_eq!(handler.removed_streamable_apps.borrow().len(), 1);
    }

    #[test]
    fn default_state_is_hidden_with_no_users() {
        let base = RecentAppsInteractionHandlerBase::default();
        assert_eq!(base.ui_state, RecentAppsUiState::Hidden);
        assert!(base.user_states.is_empty());
        assert_eq!(RecentAppsUiState::default(), RecentAppsUiState::Hidden);
    }
}

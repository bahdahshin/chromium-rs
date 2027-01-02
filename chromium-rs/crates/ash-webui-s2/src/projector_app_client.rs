// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/projector_app/projector_app_client.{h,cc}`.
//!
//! `ProjectorAppClient` is an interface. The C++ constructor registers the
//! instance and the destructor clears it. Here the caller makes the client an
//! `Rc<dyn ProjectorAppClient>` and passes it to
//! [`ProjectorAppClientRegistration::new`].
//!
//! `projector::mojom::GetVideoResult` is not in `chromium-mojom`, so the
//! callback takes a marker trait object.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use ash_public_s3::projector_controller::NewScreencastPrecondition;
use ash_webui_s1::pending_screencast::PendingScreencastContainerSet;
use components_user_manager_s1::account_id::AccountId;

/// `projector::mojom::GetVideoResult`, whose mojom module is in another slice.
pub trait GetVideoResult {}

/// `ProjectorAppClient::OnGetVideoCallback`. The C++ result is a nullable
/// mojom pointer, so the argument is an `Option`.
pub type OnGetVideoCallback = Box<dyn FnOnce(Option<Box<dyn GetVideoResult>>)>;

/// `ProjectorAppClient::Observer`.
pub trait ProjectorAppClientObserver {
    /// Returns the account associated with this observer. Notifications from
    /// `ProjectorAppClient` are only delivered while this account is active.
    fn get_account_id(&self) -> &AccountId;

    /// Used to notify the Projector SWA app on whether it can start a new
    /// screencast session.
    fn on_new_screencast_precondition_changed(&self, precondition: &NewScreencastPrecondition);

    /// Observes the pending screencast state change events.
    fn on_screencasts_pending_status_changed(
        &self,
        pending_screencast_containers: &PendingScreencastContainerSet,
    );

    /// The progress of the SODA binary and language pack installation.
    fn on_soda_progress(&self, combined_progress: i32);

    /// An error occurred during installation.
    fn on_soda_error(&self);

    /// The installation of SODA and at least one language pack has finished.
    fn on_soda_installed(&self);
}

/// `ash::ProjectorAppClient`.
pub trait ProjectorAppClient {
    /// Adds an observer.
    fn add_observer(&self, observer: &Rc<dyn ProjectorAppClientObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn ProjectorAppClientObserver>);

    /// Returns true iff `account_id` belongs to the currently active ChromeOS
    /// user session.
    fn is_active_account(&self, account_id: &AccountId) -> bool;

    /// Used to notify the Projector SWA app on whether it can start a new
    /// screencast session.
    fn on_new_screencast_precondition_changed(&self, precondition: &NewScreencastPrecondition);

    /// Returns pending screencasts uploaded by `account_id` if `account_id` is
    /// the active user whose DriveFS is currently tracked, or an empty set
    /// otherwise.
    fn get_pending_screencasts(&self, account_id: &AccountId) -> &PendingScreencastContainerSet;

    /// Checks if the device is eligible to trigger the SODA installer.
    fn should_download_soda(&self) -> bool;

    /// Triggers the installation of the SODA binary and the language pack for
    /// Projector.
    fn install_soda(&self);

    /// Notifies the client of the SODA installation progress.
    fn on_soda_install_progress(&self, combined_progress: i32);

    /// Notifies the client that an error occurred during installation.
    fn on_soda_install_error(&self);

    /// Notifies the client that the installation of SODA and at least one
    /// language pack has finished.
    fn on_soda_installed(&self);

    /// Triggers the opening of the Chrome feedback dialog for `account_id` if
    /// active.
    fn open_feedback_dialog(&self, account_id: &AccountId);

    /// Launches the DriveFS video file `video_file_id` of `account_id` into the
    /// Projector app. `resource_key` is the extra token for link-shared files,
    /// and may be absent.
    fn get_video(
        &self,
        account_id: &AccountId,
        video_file_id: &str,
        resource_key: Option<&str>,
        callback: OnGetVideoCallback,
    );

    /// Called with true when the Projector UI owned by `account_id` starts, and
    /// with false when it is destroyed.
    fn notify_app_ui_active(&self, account_id: &AccountId, active: bool);

    /// Suppresses or resumes the system notification for `screencast_paths`.
    fn toggle_file_syncing_notification_for_paths(
        &self,
        screencast_paths: &[PathBuf],
        suppress: bool,
    );

    /// Triggers the reauth dialog for `account_id` with `email` if active.
    fn handle_account_reauth(&self, account_id: &AccountId, email: &str);
}

thread_local! {
    /// `g_instance`: the client that is registered on this thread.
    static INSTANCE: RefCell<Option<Rc<dyn ProjectorAppClient>>> = const { RefCell::new(None) };
}

impl dyn ProjectorAppClient {
    /// `ProjectorAppClient::Get()`.
    ///
    /// # Panics
    ///
    /// Panics if no client is registered on this thread. The C++ checks this
    /// with `DCHECK`, and returns null in builds without DCHECKs; a Rust
    /// reference cannot be null, so this always panics.
    pub fn get() -> Rc<dyn ProjectorAppClient> {
        let client = INSTANCE.with(|instance| instance.borrow().clone());
        match client {
            Some(client) => client,
            None => panic!("ProjectorAppClient::Get() without a registered client"),
        }
    }
}

/// Keeps a [`ProjectorAppClient`] registered, as the C++ constructor and
/// destructor do.
pub struct ProjectorAppClientRegistration {
    client: Rc<dyn ProjectorAppClient>,
}

impl ProjectorAppClientRegistration {
    /// Registers `client` as the instance that `ProjectorAppClient::get()`
    /// returns.
    ///
    /// # Panics
    ///
    /// Panics if a client is already registered on this thread.
    pub fn new(client: Rc<dyn ProjectorAppClient>) -> Self {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            assert!(slot.is_none(), "a ProjectorAppClient is already registered");
            *slot = Some(Rc::clone(&client));
        });
        Self { client }
    }
}

impl Drop for ProjectorAppClientRegistration {
    fn drop(&mut self) {
        // `DCHECK_EQ(g_instance, this)`.
        let previous = INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let registered = slot
                .as_ref()
                .is_some_and(|c| std::ptr::addr_eq(Rc::as_ptr(c), Rc::as_ptr(&self.client)));
            assert!(
                registered,
                "the registered ProjectorAppClient is another one"
            );
            slot.take()
        });
        // Dropped after the borrow has ended, since dropping the client may run
        // code that calls `ProjectorAppClient::get()`.
        drop(previous);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeClient {
        installs: RefCell<u32>,
    }

    impl ProjectorAppClient for FakeClient {
        fn add_observer(&self, _observer: &Rc<dyn ProjectorAppClientObserver>) {}
        fn remove_observer(&self, _observer: &Rc<dyn ProjectorAppClientObserver>) {}
        fn is_active_account(&self, _account_id: &AccountId) -> bool {
            false
        }
        fn on_new_screencast_precondition_changed(
            &self,
            _precondition: &NewScreencastPrecondition,
        ) {
        }
        fn get_pending_screencasts(
            &self,
            _account_id: &AccountId,
        ) -> &PendingScreencastContainerSet {
            empty_set()
        }
        fn should_download_soda(&self) -> bool {
            true
        }
        fn install_soda(&self) {
            *self.installs.borrow_mut() += 1;
        }
        fn on_soda_install_progress(&self, _combined_progress: i32) {}
        fn on_soda_install_error(&self) {}
        fn on_soda_installed(&self) {}
        fn open_feedback_dialog(&self, _account_id: &AccountId) {}
        fn get_video(
            &self,
            _account_id: &AccountId,
            _video_file_id: &str,
            _resource_key: Option<&str>,
            callback: OnGetVideoCallback,
        ) {
            callback(None);
        }
        fn notify_app_ui_active(&self, _account_id: &AccountId, _active: bool) {}
        fn toggle_file_syncing_notification_for_paths(
            &self,
            _screencast_paths: &[PathBuf],
            _suppress: bool,
        ) {
        }
        fn handle_account_reauth(&self, _account_id: &AccountId, _email: &str) {}
    }

    fn empty_set() -> &'static PendingScreencastContainerSet {
        static EMPTY: std::sync::OnceLock<PendingScreencastContainerSet> =
            std::sync::OnceLock::new();
        EMPTY.get_or_init(PendingScreencastContainerSet::default)
    }

    #[test]
    fn get_returns_registered_client() {
        let client = Rc::new(FakeClient::default());
        let registration = ProjectorAppClientRegistration::new(client.clone());
        let found = <dyn ProjectorAppClient>::get();
        assert!(found.should_download_soda());
        found.install_soda();
        assert_eq!(*client.installs.borrow(), 1);
        drop(found);
        drop(registration);
    }

    #[test]
    #[should_panic(expected = "without a registered client")]
    fn get_without_registration_panics() {
        let _ = <dyn ProjectorAppClient>::get();
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn second_registration_panics() {
        let first = ProjectorAppClientRegistration::new(Rc::new(FakeClient::default()));
        let _second = ProjectorAppClientRegistration::new(Rc::new(FakeClient::default()));
        drop(first);
    }
}

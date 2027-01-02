// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/file_system_access_permission_grant.h` and `.cc`.
//!
//! A grant is reference counted (`Rc`), and its observers are held weakly. The
//! grants are used on the UI thread only.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::third_party::blink::public::mojom::permissions::permission_status::PermissionStatus;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use net_base_s6::file_path::FilePath;

/// `FileSystemAccessPermissionGrant::Observer`: notified of changes to the
/// permission status of a grant.
pub trait FileSystemAccessPermissionGrantObserver {
    /// `Observer::OnPermissionStatusChanged`.
    fn on_permission_status_changed(&self);
}

/// `FileSystemAccessPermissionGrant::PermissionRequestOutcome`. The values are
/// persisted to logs, so they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PermissionRequestOutcome {
    BlockedByContentSetting = 0,
    InvalidFrame = 1,
    NoUserActivation = 2,
    ThirdPartyContext = 3,
    UserGranted = 4,
    UserDenied = 5,
    UserDismissed = 6,
    RequestAborted = 7,
    GrantedByContentSetting = 8,
    GrantedByPersistentPermission = 9,
    GrantedByAncestorPersistentPermission = 10,
    GrantedByRestorePrompt = 11,
}

impl PermissionRequestOutcome {
    /// `FileSystemAccessPermissionGrant::PermissionRequestOutcome::kMaxValue`,
    /// which is `kGrantedByRestorePrompt`.
    pub const MAX_VALUE: PermissionRequestOutcome =
        PermissionRequestOutcome::GrantedByRestorePrompt;
}

/// `FileSystemAccessPermissionGrant::UserActivationState`: whether a request
/// needs a user activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UserActivationState {
    Required,
    NotRequired,
}

/// `content::FileSystemAccessPermissionGrant`. Instances are made by a
/// `FileSystemAccessPermissionContext`. A grant is shared by the handles of a
/// directory and its children. It is used on the UI thread only.
pub trait FileSystemAccessPermissionGrant {
    /// The observers of the grant. Implementations keep them in a list.
    fn observers(&self) -> &ObserverList<dyn FileSystemAccessPermissionGrantObserver>;

    /// `FileSystemAccessPermissionGrant::GetStatus`.
    fn get_status(&self) -> PermissionStatus;

    /// `FileSystemAccessPermissionGrant::GetPath`. Empty if the grant is not
    /// for a specific path.
    fn get_path(&self) -> FilePath;

    /// `FileSystemAccessPermissionGrant::GetDisplayName`. Empty means the
    /// basename of the path is used.
    fn get_display_name(&self) -> String;

    /// `FileSystemAccessPermissionGrant::RequestPermission`: requests the
    /// permission. `callback` is called after the status has been updated.
    fn request_permission(
        &self,
        frame_id: GlobalRenderFrameHostId,
        user_activation_state: UserActivationState,
        callback: Box<dyn FnOnce(PermissionRequestOutcome)>,
    );

    /// `FileSystemAccessPermissionGrant::RequestPermissionForPickerAcceptedByDevTools`:
    /// for requests that follow a directory picker that a DevTools client
    /// accepted, where no user can answer a prompt. The default asks like
    /// `request_permission`, without requiring a user activation.
    fn request_permission_for_picker_accepted_by_dev_tools(
        &self,
        frame_id: GlobalRenderFrameHostId,
        callback: Box<dyn FnOnce(PermissionRequestOutcome)>,
    ) {
        self.request_permission(frame_id, UserActivationState::NotRequired, callback);
    }

    /// `FileSystemAccessPermissionGrant::AddObserver`. Adding an observer
    /// twice is an error in the C++; here the list keeps it once.
    fn add_observer(&self, observer: &Rc<dyn FileSystemAccessPermissionGrantObserver>) {
        self.observers().add(observer);
    }

    /// `FileSystemAccessPermissionGrant::RemoveObserver`. Does nothing if the
    /// observer is not in the list.
    fn remove_observer(&self, observer: &Rc<dyn FileSystemAccessPermissionGrantObserver>) {
        self.observers().remove(observer);
    }

    /// `FileSystemAccessPermissionGrant::NotifyPermissionStatusChanged`.
    fn notify_permission_status_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_permission_status_changed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Observer {
        notified: Cell<u32>,
    }

    impl FileSystemAccessPermissionGrantObserver for Observer {
        fn on_permission_status_changed(&self) {
            self.notified.set(self.notified.get() + 1);
        }
    }

    struct Grant {
        observers: ObserverList<dyn FileSystemAccessPermissionGrantObserver>,
        activation: RefCell<Vec<UserActivationState>>,
    }

    impl FileSystemAccessPermissionGrant for Grant {
        fn observers(&self) -> &ObserverList<dyn FileSystemAccessPermissionGrantObserver> {
            &self.observers
        }

        fn get_status(&self) -> PermissionStatus {
            PermissionStatus::ASK
        }

        fn get_path(&self) -> FilePath {
            FilePath::new(Vec::new())
        }

        fn get_display_name(&self) -> String {
            String::new()
        }

        fn request_permission(
            &self,
            _frame_id: GlobalRenderFrameHostId,
            user_activation_state: UserActivationState,
            callback: Box<dyn FnOnce(PermissionRequestOutcome)>,
        ) {
            self.activation.borrow_mut().push(user_activation_state);
            callback(PermissionRequestOutcome::UserGranted);
        }
    }

    fn frame() -> GlobalRenderFrameHostId {
        GlobalRenderFrameHostId::default()
    }

    #[test]
    fn notify_reaches_observers_until_they_are_removed() {
        let grant = Grant {
            observers: ObserverList::default(),
            activation: RefCell::new(Vec::new()),
        };
        let observer = Rc::new(Observer {
            notified: Cell::new(0),
        });
        let as_dyn: Rc<dyn FileSystemAccessPermissionGrantObserver> = observer.clone();
        grant.add_observer(&as_dyn);
        grant.notify_permission_status_changed();
        assert_eq!(observer.notified.get(), 1);
        grant.remove_observer(&as_dyn);
        grant.notify_permission_status_changed();
        assert_eq!(observer.notified.get(), 1);
    }

    #[test]
    fn dev_tools_picker_request_does_not_require_activation() {
        let grant = Grant {
            observers: ObserverList::default(),
            activation: RefCell::new(Vec::new()),
        };
        let outcome = Rc::new(Cell::new(None));
        let sink = Rc::clone(&outcome);
        grant.request_permission_for_picker_accepted_by_dev_tools(
            frame(),
            Box::new(move |result| sink.set(Some(result))),
        );
        assert_eq!(
            *grant.activation.borrow(),
            vec![UserActivationState::NotRequired]
        );
        assert_eq!(outcome.get(), Some(PermissionRequestOutcome::UserGranted));
    }
}

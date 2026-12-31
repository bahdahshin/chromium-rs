// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/password_sender_service_impl.{h,cc}`.
//!
//! The C++ service owns an `OutgoingPasswordSharingInvitationSyncBridge`. The
//! calls that it makes on the bridge are the trait [`OutgoingSyncBridge`].

use std::cell::RefCell;
use std::rc::Weak;

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_store::password_store_interface::DataTypeControllerDelegate;
use components_password_manager_s4::browser::sharing::password_sender_service::{
    PasswordRecipient, PasswordSenderService,
};

/// The calls of `OutgoingPasswordSharingInvitationSyncBridge` that
/// `PasswordSenderServiceImpl` makes.
pub trait OutgoingSyncBridge {
    /// `SendPasswordGroup`. The service calls it only with a non-empty list.
    fn send_password_group(&mut self, passwords: &[PasswordForm], recipient: &PasswordRecipient);

    /// `change_processor()->GetControllerDelegate()`.
    ///
    /// The change processor accessor of the bridge is private in
    /// `components-password-manager-s10`. An implementation of this trait
    /// provides the delegate through a public accessor there.
    fn controller_delegate(&self) -> Weak<dyn DataTypeControllerDelegate>;
}

/// `PasswordSenderServiceImpl`.
///
/// The C++ constructor takes a `unique_ptr` that must not be null (`CHECK`).
/// The Rust constructor takes the bridge by value, so the bridge is never
/// absent.
pub struct PasswordSenderServiceImpl<B: OutgoingSyncBridge> {
    /// `sync_bridge_`. `SendPasswords` needs a mutable bridge while the
    /// service is shared, so it is in a `RefCell`.
    sync_bridge: RefCell<B>,
}

impl<B: OutgoingSyncBridge> PasswordSenderServiceImpl<B> {
    /// The constructor.
    pub fn new(sync_bridge: B) -> Self {
        Self {
            sync_bridge: RefCell::new(sync_bridge),
        }
    }
}

impl<B: OutgoingSyncBridge> PasswordSenderService for PasswordSenderServiceImpl<B> {
    /// `SendPasswords`. An empty list is ignored.
    fn send_passwords(&self, passwords: &[PasswordForm], recipient: &PasswordRecipient) {
        if passwords.is_empty() {
            return;
        }
        self.sync_bridge
            .borrow_mut()
            .send_password_group(passwords, recipient);
    }

    /// `GetControllerDelegate`.
    fn get_controller_delegate(&self) -> Weak<dyn DataTypeControllerDelegate> {
        self.sync_bridge.borrow().controller_delegate()
    }
}

impl<B: OutgoingSyncBridge> KeyedService for PasswordSenderServiceImpl<B> {
    /// `Shutdown`. The C++ method is empty.
    fn shutdown(&mut self) {}
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    /// Records the calls that reach the bridge.
    struct RecordingBridge {
        sent: Vec<(usize, PasswordRecipient)>,
        delegate: Rc<dyn DataTypeControllerDelegate>,
    }

    impl OutgoingSyncBridge for RecordingBridge {
        fn send_password_group(
            &mut self,
            passwords: &[PasswordForm],
            recipient: &PasswordRecipient,
        ) {
            self.sent.push((passwords.len(), recipient.clone()));
        }

        fn controller_delegate(&self) -> Weak<dyn DataTypeControllerDelegate> {
            Rc::downgrade(&self.delegate)
        }
    }

    struct DelegateMarker;

    impl DataTypeControllerDelegate for DelegateMarker {}

    fn bridge() -> RecordingBridge {
        RecordingBridge {
            sent: Vec::new(),
            delegate: Rc::new(DelegateMarker),
        }
    }

    fn recipient() -> PasswordRecipient {
        PasswordRecipient {
            user_id: "user".to_string(),
            ..PasswordRecipient::default()
        }
    }

    #[test]
    fn send_passwords_ignores_an_empty_list() {
        let service = PasswordSenderServiceImpl::new(bridge());
        service.send_passwords(&[], &recipient());
        assert!(service.sync_bridge.borrow().sent.is_empty());
    }

    #[test]
    fn send_passwords_forwards_the_group_and_the_recipient() {
        let service = PasswordSenderServiceImpl::new(bridge());
        service.send_passwords(
            &[PasswordForm::default(), PasswordForm::default()],
            &recipient(),
        );
        let bridge = service.sync_bridge.borrow();
        assert_eq!(bridge.sent.len(), 1);
        assert_eq!(bridge.sent[0].0, 2);
        assert_eq!(bridge.sent[0].1, recipient());
    }

    #[test]
    fn get_controller_delegate_forwards_the_bridge_delegate() {
        let service = PasswordSenderServiceImpl::new(bridge());
        let weak = service.get_controller_delegate();
        assert!(weak.upgrade().is_some());
    }
}

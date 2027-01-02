// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/extension_install_prompt_client.h`: the
//! interface of the client that shows the extension install, re-enable and
//! permission prompts.
//!
//! The C++ types `Extension`, `CrxInstallError`, `PermissionSet`, `SkBitmap`
//! and `content::BrowserContext` are associated types of
//! [`ExtensionInstallPromptClient`], so this crate does not depend on the
//! crates that hold some of them. The `Observer` interface is [`Observer`].
//!
//! The `static_assert` on `ENABLE_EXTENSIONS_CORE` is a build check and is not
//! ported.

/// `ExtensionInstallPromptClient::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptResult {
    Accepted,
    AcceptedWithWithheldPermissions,
    UserCanceled,
    Aborted,
}

/// `ExtensionInstallPromptClient::DoneCallbackPayload`: the result of the
/// prompt, with the justification of the user if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoneCallbackPayload {
    pub result: PromptResult,
    pub justification: Vec<u8>,
}

impl DoneCallbackPayload {
    /// `DoneCallbackPayload(Result result)`: no justification.
    pub fn new(result: PromptResult) -> Self {
        Self {
            result,
            justification: Vec::new(),
        }
    }

    /// `DoneCallbackPayload(Result result, std::string justification)`.
    pub fn with_justification(result: PromptResult, justification: Vec<u8>) -> Self {
        Self {
            result,
            justification,
        }
    }
}

/// `ExtensionInstallPromptClient::DoneCallback`.
pub type DoneCallback = Box<dyn FnOnce(DoneCallbackPayload)>;

/// `ExtensionInstallPromptClient::Observer`: events on the prompt.
pub trait Observer {
    /// Called right before the dialog is about to show.
    fn on_dialog_opened(&mut self);
    /// Called when the user clicks accept on the dialog.
    fn on_dialog_accepted(&mut self);
    /// Called when the user clicks cancel on the dialog, presses 'x' or escape.
    fn on_dialog_canceled(&mut self);
}

/// `ExtensionInstallPromptClient`: the interface of the install prompt client.
pub trait ExtensionInstallPromptClient {
    /// `Extension`.
    type Extension;
    /// `SkBitmap`.
    type Bitmap;
    /// `CrxInstallError`.
    type InstallError;
    /// `PermissionSet`.
    type PermissionSet;
    /// `content::BrowserContext`.
    type BrowserContext;

    /// Installation was successful. `icon` may be absent.
    fn on_install_success(
        &mut self,
        extension: std::rc::Rc<Self::Extension>,
        icon: Option<&mut Self::Bitmap>,
    );

    /// Installation failed.
    fn on_install_failure(&mut self, error: &Self::InstallError);

    /// Sets whether to show a bubble when an app is installed.
    fn set_use_app_installed_bubble(&mut self, use_bubble: bool);

    /// Sets whether to show the default UI after completing the installation.
    fn set_skip_post_install_ui(&mut self, skip_ui: bool);

    /// Starts the process to show the install prompt.
    fn confirm_install(&mut self, install_callback: DoneCallback, extension: &Self::Extension);

    /// Starts the process to show the re-enable prompt.
    fn confirm_re_enable(
        &mut self,
        install_callback: DoneCallback,
        extension: &Self::Extension,
        browser_context: Option<&Self::BrowserContext>,
    );

    /// Starts the process to show a prompt requesting a specific set of
    /// additional permissions (for example, via `chrome.permissions.request()`),
    /// as opposed to the extension's full permission set.
    fn confirm_permissions(
        &mut self,
        done_callback: DoneCallback,
        extension: &Self::Extension,
        custom_permissions: Box<Self::PermissionSet>,
    );

    /// Starts the process to show the install prompt. `extension` is absent in
    /// the case of a bundle install. If `icon` is absent, the extension's icon
    /// is loaded.
    fn show_install_dialog(
        &mut self,
        install_callback: DoneCallback,
        extension: Option<&Self::Extension>,
        icon: Option<&Self::Bitmap>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn payload_constructors() {
        assert_eq!(
            DoneCallbackPayload::new(PromptResult::Aborted),
            DoneCallbackPayload {
                result: PromptResult::Aborted,
                justification: Vec::new(),
            }
        );
        let payload =
            DoneCallbackPayload::with_justification(PromptResult::Accepted, b"why".to_vec());
        assert_eq!(payload.result, PromptResult::Accepted);
        assert_eq!(payload.justification, b"why");
    }

    struct Prompt {
        events: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Observer for Prompt {
        fn on_dialog_opened(&mut self) {
            self.events.borrow_mut().push("opened");
        }
        fn on_dialog_accepted(&mut self) {
            self.events.borrow_mut().push("accepted");
        }
        fn on_dialog_canceled(&mut self) {
            self.events.borrow_mut().push("canceled");
        }
    }

    #[test]
    fn observer_receives_events() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut prompt = Prompt {
            events: Rc::clone(&events),
        };
        prompt.on_dialog_opened();
        prompt.on_dialog_accepted();
        prompt.on_dialog_canceled();
        assert_eq!(*events.borrow(), ["opened", "accepted", "canceled"]);
    }
}

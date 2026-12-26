// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/pam_utils.h` and `.cc`.
//!
//! The PAM library is an operating system service, so it is a trait. The
//! caller supplies the implementation, and the port keeps the logic around it.

/// `PAM_SUCCESS`.
pub const PAM_SUCCESS: i32 = 0;
/// `PAM_CONV_ERR`: a conversation function failed.
pub const PAM_CONV_ERR: i32 = 19;
/// `PAM_PROMPT_ECHO_OFF`, the first style that asks for input.
pub const PAM_PROMPT_ECHO_OFF: i32 = 1;
/// `PAM_PROMPT_ECHO_ON`.
pub const PAM_PROMPT_ECHO_ON: i32 = 2;
/// `PAM_ERROR_MSG`: an error message for the user.
pub const PAM_ERROR_MSG: i32 = 3;
/// `PAM_TEXT_INFO`: an informational message.
pub const PAM_TEXT_INFO: i32 = 4;

/// The service name that PAM uses for remote desktop logins.
pub const PAM_SERVICE_NAME: &str = "chrome-remote-desktop";

/// One message that PAM passes to the conversation function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PamMessage {
    /// One of the `PAM_*` message styles.
    pub msg_style: i32,
    /// The text of the message.
    pub msg: String,
}

/// One response that the conversation function returns to PAM. The port only
/// returns zeroed responses, as the C++ does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PamResponse {
    /// The response text. `None` is a null pointer.
    pub resp: Option<String>,
    /// The response code, which is always 0 here.
    pub resp_retcode: i32,
}

/// The PAM calls that `IsLocalLoginAllowed()` makes.
pub trait Pam {
    /// Calls `pam_start()` with `service` and `username`, and the given
    /// conversation function. Returns the result code.
    fn start(
        &mut self,
        service: &str,
        username: &str,
        conversation: fn(&[PamMessage]) -> (i32, Vec<PamResponse>),
    ) -> i32;

    /// Calls `pam_acct_mgmt()` on the handle from `start()`. Returns the
    /// result code.
    fn acct_mgmt(&mut self) -> i32;

    /// Calls `pam_end()` on the handle from `start()`, with the result of the
    /// last call.
    fn end(&mut self, result: i32);
}

/// The PAM conversation function. The host does not expect PAM to ask for
/// input, so it logs the messages and reports an error for any message that
/// needs an answer.
///
/// Returns the result code and one zeroed response for each message. The C++
/// function calls `LOG(FATAL)` on a message that needs an answer, which ends
/// the process. The port returns `PAM_CONV_ERR` instead, since a panic must
/// not unwind into the PAM library.
pub fn pam_conversation(messages: &[PamMessage]) -> (i32, Vec<PamResponse>) {
    let responses = vec![PamResponse::default(); messages.len()];
    for message in messages {
        match message.msg_style {
            PAM_ERROR_MSG => {
                // The message is logged as an error.
            }
            PAM_TEXT_INFO => {
                // The message is logged as an informational message.
            }
            _ => return (PAM_CONV_ERR, responses),
        }
    }
    (PAM_SUCCESS, responses)
}

/// Returns true if the local account `username` may log in, as PAM decides.
pub fn is_local_login_allowed(pam: &mut dyn Pam, username: &str) -> bool {
    if username.is_empty() {
        return false;
    }
    let mut result = pam.start(PAM_SERVICE_NAME, username, pam_conversation);
    if result == PAM_SUCCESS {
        result = pam.acct_mgmt();
    }
    pam.end(result);

    result == PAM_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePam {
        start_result: i32,
        acct_result: i32,
        ended_with: Option<i32>,
        acct_called: bool,
    }

    impl Pam for FakePam {
        fn start(
            &mut self,
            _service: &str,
            _username: &str,
            _conversation: fn(&[PamMessage]) -> (i32, Vec<PamResponse>),
        ) -> i32 {
            self.start_result
        }

        fn acct_mgmt(&mut self) -> i32 {
            self.acct_called = true;
            self.acct_result
        }

        fn end(&mut self, result: i32) {
            self.ended_with = Some(result);
        }
    }

    fn fake(start_result: i32, acct_result: i32) -> FakePam {
        FakePam {
            start_result,
            acct_result,
            ended_with: None,
            acct_called: false,
        }
    }

    #[test]
    fn empty_username_is_rejected_without_pam() {
        let mut pam = fake(PAM_SUCCESS, PAM_SUCCESS);
        assert!(!is_local_login_allowed(&mut pam, ""));
        assert!(!pam.acct_called);
        assert_eq!(None, pam.ended_with);
    }

    #[test]
    fn account_check_success_allows_login() {
        let mut pam = fake(PAM_SUCCESS, PAM_SUCCESS);
        assert!(is_local_login_allowed(&mut pam, "alice"));
        assert_eq!(Some(PAM_SUCCESS), pam.ended_with);
    }

    #[test]
    fn failed_start_skips_account_check_and_rejects() {
        let mut pam = fake(7, PAM_SUCCESS);
        assert!(!is_local_login_allowed(&mut pam, "alice"));
        assert!(!pam.acct_called);
        assert_eq!(Some(7), pam.ended_with);
    }

    #[test]
    fn failed_account_check_rejects() {
        let mut pam = fake(PAM_SUCCESS, 13);
        assert!(!is_local_login_allowed(&mut pam, "alice"));
        assert!(pam.acct_called);
        assert_eq!(Some(13), pam.ended_with);
    }

    #[test]
    fn conversation_accepts_info_and_error_messages() {
        let messages = vec![
            PamMessage {
                msg_style: PAM_TEXT_INFO,
                msg: "info".to_owned(),
            },
            PamMessage {
                msg_style: PAM_ERROR_MSG,
                msg: "error".to_owned(),
            },
        ];
        let (code, responses) = pam_conversation(&messages);
        assert_eq!(PAM_SUCCESS, code);
        assert_eq!(vec![PamResponse::default(); 2], responses);
    }

    #[test]
    fn conversation_rejects_prompts() {
        let messages = vec![PamMessage {
            msg_style: PAM_PROMPT_ECHO_OFF,
            msg: "password:".to_owned(),
        }];
        let (code, responses) = pam_conversation(&messages);
        assert_eq!(PAM_CONV_ERR, code);
        assert_eq!(1, responses.len());
    }
}

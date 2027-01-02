// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/simple_message_box.h`. The header declares the
//! functions, which are implemented for each platform. Here they are the trait
//! [`SimpleMessageBox`], and the window is a type parameter.

/// `chrome::MessageBoxResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageBoxResult {
    No = 0,
    Yes = 1,
    Deferred = 2,
}

/// `chrome::MessageBoxType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageBoxType {
    /// Shows an OK button.
    Warning,
    /// Shows YES and NO buttons.
    Question,
}

/// The message box functions of `chrome/browser/ui/simple_message_box.h`.
pub trait SimpleMessageBox {
    /// `gfx::NativeWindow`.
    type NativeWindow;

    /// `ShowWarningMessageBoxAsync()`. The callback gets the result.
    fn show_warning_message_box_async(
        &self,
        parent: Self::NativeWindow,
        title: &[u16],
        message: &[u16],
        callback: Box<dyn FnOnce(MessageBoxResult)>,
    );

    /// `ShowWarningMessageBoxSync()`.
    fn show_warning_message_box_sync(
        &self,
        parent: Self::NativeWindow,
        title: &[u16],
        message: &[u16],
    ) -> MessageBoxResult;

    /// `ShowWarningMessageBoxWithCheckboxAsync()`. The callback gets whether the
    /// checkbox was checked.
    fn show_warning_message_box_with_checkbox_async(
        &self,
        parent: Self::NativeWindow,
        title: &[u16],
        message: &[u16],
        checkbox_text: &[u16],
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `ShowQuestionMessageBoxSync()`.
    fn show_question_message_box_sync(
        &self,
        parent: Self::NativeWindow,
        title: &[u16],
        message: &[u16],
    ) -> MessageBoxResult;

    /// `ShowQuestionMessageBoxAsync()`.
    fn show_question_message_box_async(
        &self,
        parent: Self::NativeWindow,
        title: &[u16],
        message: &[u16],
        callback: Box<dyn FnOnce(MessageBoxResult)>,
    );

    /// `ShowMessageBoxWithButtonTextSync()`.
    fn show_message_box_with_button_text_sync(
        &self,
        parent: Self::NativeWindow,
        title: &[u16],
        message: &[u16],
        yes_text: &[u16],
        no_text: &[u16],
    ) -> MessageBoxResult;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_values() {
        assert_eq!(MessageBoxResult::No as i32, 0);
        assert_eq!(MessageBoxResult::Yes as i32, 1);
        assert_eq!(MessageBoxResult::Deferred as i32, 2);
        assert_ne!(MessageBoxType::Warning, MessageBoxType::Question);
    }
}

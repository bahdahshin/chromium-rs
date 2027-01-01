// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/devtools/devtools_toggle_action.{h,cc}`.

/// `DevToolsToggleAction::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevToolsToggleActionType {
    Show,
    ShowConsolePanel,
    ShowElementsPanel,
    PauseInDebugger,
    Inspect,
    Toggle,
    Reveal,
    NoOp,
}

/// `DevToolsToggleAction::RevealParams`. The URL is kept as UTF-16 code
/// units, as in the C++ `std::u16string`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevealParams {
    pub url: Vec<u16>,
    pub line_number: usize,
    pub column_number: usize,
}

impl RevealParams {
    /// `RevealParams::RevealParams`.
    pub fn new(url: &[u16], line_number: usize, column_number: usize) -> Self {
        Self {
            url: url.to_vec(),
            line_number,
            column_number,
        }
    }
}

/// `DevToolsToggleAction`. The parameters are set only for `Reveal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevToolsToggleAction {
    action_type: DevToolsToggleActionType,
    params: Option<RevealParams>,
}

impl DevToolsToggleAction {
    fn of_type(action_type: DevToolsToggleActionType) -> Self {
        Self {
            action_type,
            params: None,
        }
    }

    /// `DevToolsToggleAction::Show()`.
    pub fn show() -> Self {
        Self::of_type(DevToolsToggleActionType::Show)
    }

    /// `DevToolsToggleAction::ShowConsolePanel()`.
    pub fn show_console_panel() -> Self {
        Self::of_type(DevToolsToggleActionType::ShowConsolePanel)
    }

    /// `DevToolsToggleAction::ShowElementsPanel()`.
    pub fn show_elements_panel() -> Self {
        Self::of_type(DevToolsToggleActionType::ShowElementsPanel)
    }

    /// `DevToolsToggleAction::PauseInDebugger()`.
    pub fn pause_in_debugger() -> Self {
        Self::of_type(DevToolsToggleActionType::PauseInDebugger)
    }

    /// `DevToolsToggleAction::Inspect()`.
    pub fn inspect() -> Self {
        Self::of_type(DevToolsToggleActionType::Inspect)
    }

    /// `DevToolsToggleAction::Toggle()`.
    pub fn toggle() -> Self {
        Self::of_type(DevToolsToggleActionType::Toggle)
    }

    /// `DevToolsToggleAction::Reveal(url, line_number, column_number)`.
    pub fn reveal(url: &[u16], line_number: usize, column_number: usize) -> Self {
        Self {
            action_type: DevToolsToggleActionType::Reveal,
            params: Some(RevealParams::new(url, line_number, column_number)),
        }
    }

    /// `DevToolsToggleAction::NoOp()`.
    pub fn no_op() -> Self {
        Self::of_type(DevToolsToggleActionType::NoOp)
    }

    /// `DevToolsToggleAction::type()`.
    pub fn action_type(&self) -> DevToolsToggleActionType {
        self.action_type
    }

    /// `DevToolsToggleAction::params()`: `None` for every action but
    /// `Reveal`.
    pub fn params(&self) -> Option<&RevealParams> {
        self.params.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_set_the_type() {
        assert_eq!(
            DevToolsToggleAction::show().action_type(),
            DevToolsToggleActionType::Show
        );
        assert_eq!(
            DevToolsToggleAction::show_console_panel().action_type(),
            DevToolsToggleActionType::ShowConsolePanel
        );
        assert_eq!(
            DevToolsToggleAction::show_elements_panel().action_type(),
            DevToolsToggleActionType::ShowElementsPanel
        );
        assert_eq!(
            DevToolsToggleAction::pause_in_debugger().action_type(),
            DevToolsToggleActionType::PauseInDebugger
        );
        assert_eq!(
            DevToolsToggleAction::inspect().action_type(),
            DevToolsToggleActionType::Inspect
        );
        assert_eq!(
            DevToolsToggleAction::toggle().action_type(),
            DevToolsToggleActionType::Toggle
        );
        assert_eq!(
            DevToolsToggleAction::no_op().action_type(),
            DevToolsToggleActionType::NoOp
        );
    }

    #[test]
    fn only_reveal_has_params() {
        assert!(DevToolsToggleAction::show().params().is_none());
        assert!(DevToolsToggleAction::toggle().params().is_none());
        let url: Vec<u16> = "a.js".encode_utf16().collect();
        let action = DevToolsToggleAction::reveal(&url, 3, 7);
        assert_eq!(action.action_type(), DevToolsToggleActionType::Reveal);
        let params = action.params().expect("reveal has params");
        assert_eq!(params.url, url);
        assert_eq!(params.line_number, 3);
        assert_eq!(params.column_number, 7);
    }

    #[test]
    fn copies_are_deep() {
        let url: Vec<u16> = vec![0xD800, 0x61];
        let original = DevToolsToggleAction::reveal(&url, 1, 2);
        let copy = original.clone();
        assert_eq!(copy, original);
        assert_eq!(copy.params().map(|p| p.url.as_slice()), Some(&url[..]));
    }
}

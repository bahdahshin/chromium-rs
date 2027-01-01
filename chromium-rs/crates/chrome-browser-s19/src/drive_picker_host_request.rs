// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/drive_picker_host/drive_picker_host_request.h`
//! and `.cc`.
//!
//! The result handler is a `mojo::PendingRemote` of the generated
//! `DrivePickerResultHandler` interface, which is not in `chromium-mojom`. The
//! request takes the type of the remote as the parameter `R`.

/// `DrivePickerHostRequest::RequestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequestType {
    ConsentDialog,
    PickerUi,
    ErrorDialog,
}

/// `DrivePickerHostRequest::Style`: selects the dialog sizing, corner radius,
/// anchoring and Picker tab layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Style {
    #[default]
    Default,
    Glic,
}

/// `drive_picker_host::DrivePickerHostRequest`. Move-only: it is not Clone.
#[derive(Debug)]
pub struct DrivePickerHostRequest<R> {
    /// The type of request (e.g. show the consent dialog or the picker UI).
    request_type: RequestType,
    style: Style,
    /// Receives the results of the Drive Picker or the disclaimer dialog.
    result_handler: Option<R>,
}

impl<R> DrivePickerHostRequest<R> {
    /// `DrivePickerHostRequest(type, result_handler)`.
    pub fn new(request_type: RequestType, result_handler: R) -> Self {
        Self {
            request_type,
            style: Style::Default,
            result_handler: Some(result_handler),
        }
    }

    /// The type of request: `type()`.
    pub fn request_type(&self) -> RequestType {
        self.request_type
    }

    /// `set_style`.
    pub fn set_style(&mut self, style: Style) {
        self.style = style;
    }

    /// `style()`.
    pub fn style(&self) -> Style {
        self.style
    }

    /// `has_result_handler()`.
    pub fn has_result_handler(&self) -> bool {
        self.result_handler.is_some()
    }

    /// `TakeResultHandler()`: the handler is given away, so a second call gives none.
    pub fn take_result_handler(&mut self) -> Option<R> {
        self.result_handler.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handler_is_taken_once() {
        let mut request = DrivePickerHostRequest::new(RequestType::PickerUi, 7_u32);
        assert!(request.has_result_handler());
        assert_eq!(request.take_result_handler(), Some(7));
        assert!(!request.has_result_handler());
        assert_eq!(request.take_result_handler(), None);
    }

    #[test]
    fn style_defaults_and_is_set() {
        let mut request = DrivePickerHostRequest::new(RequestType::ConsentDialog, ());
        assert_eq!(request.request_type(), RequestType::ConsentDialog);
        assert_eq!(request.style(), Style::Default);
        request.set_style(Style::Glic);
        assert_eq!(request.style(), Style::Glic);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/scanner/scanner_command_delegate.{h,cc}`.
//!
//! The C++ interface names types of the Drive service, the Google APIs request
//! sender, the clipboard and `GURL`. Those are not in a crate that this crate
//! depends on, so the trait takes them as associated types.
//!
//! `base::WeakPtr` is a `std::rc::Weak`: an implementation keeps itself in an
//! `Rc`, and [`ScannerCommandDelegate::get_weak_ptr`] hands out a weak pointer
//! to it.

use std::rc::Weak;

/// `ScannerCommandDelegate`: what a Scanner command may do. The destructor of
/// the C++ interface has no body, so the port needs no `Drop` impl.
pub trait ScannerCommandDelegate {
    /// `GURL`.
    type Url;
    /// `drive::DriveServiceInterface`.
    type DriveService: ?Sized;
    /// `google_apis::RequestSender`.
    type RequestSender: ?Sized;
    /// `ui::ClipboardData`.
    type ClipboardData;

    /// Opens the provided URL in the browser.
    fn open_url(&mut self, url: &Self::Url);

    /// Gets the drive service used to upload files, if there is one.
    fn get_drive_service(&mut self) -> Option<&mut Self::DriveService>;

    /// Gets the Google APIs request sender, if there is one.
    fn get_google_apis_request_sender(&mut self) -> Option<&mut Self::RequestSender>;

    /// Sets the clipboard to the given data.
    fn set_clipboard(&mut self, data: Box<Self::ClipboardData>);

    /// `GetWeakPtr`. An implementation keeps itself in an `Rc`, so the weak
    /// pointer can be upgraded while the delegate lives.
    fn get_weak_ptr(&self) -> Weak<Self>
    where
        Self: Sized;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    /// A delegate that records the calls, with plain types in place of the
    /// associated types.
    #[derive(Default)]
    struct RecordingDelegate {
        opened: Vec<String>,
        clipboard: Vec<String>,
        self_weak: Weak<RecordingDelegate>,
    }

    impl ScannerCommandDelegate for RecordingDelegate {
        type Url = String;
        type DriveService = String;
        type RequestSender = String;
        type ClipboardData = String;

        fn open_url(&mut self, url: &String) {
            self.opened.push(url.clone());
        }

        fn get_drive_service(&mut self) -> Option<&mut String> {
            None
        }

        fn get_google_apis_request_sender(&mut self) -> Option<&mut String> {
            None
        }

        fn set_clipboard(&mut self, data: Box<String>) {
            self.clipboard.push(*data);
        }

        fn get_weak_ptr(&self) -> Weak<Self> {
            self.self_weak.clone()
        }
    }

    #[test]
    fn open_url_and_set_clipboard_are_recorded() {
        let mut delegate = RecordingDelegate::default();
        delegate.open_url(&"https://example.com/".to_string());
        delegate.set_clipboard(Box::new("text".to_string()));
        assert_eq!(delegate.opened, vec!["https://example.com/".to_string()]);
        assert_eq!(delegate.clipboard, vec!["text".to_string()]);
        assert!(delegate.get_drive_service().is_none());
        assert!(delegate.get_google_apis_request_sender().is_none());
    }

    #[test]
    fn get_weak_ptr_upgrades_while_the_delegate_lives() {
        let delegate = Rc::new_cyclic(|self_weak| RecordingDelegate {
            self_weak: self_weak.clone(),
            ..RecordingDelegate::default()
        });
        let weak = delegate.get_weak_ptr();
        assert!(weak
            .upgrade()
            .is_some_and(|upgraded| Rc::ptr_eq(&upgraded, &delegate)));
        drop(delegate);
        assert!(weak.upgrade().is_none());
    }
}

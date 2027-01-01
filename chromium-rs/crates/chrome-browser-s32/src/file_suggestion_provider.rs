// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/file_suggest/file_suggestion_provider.h` and
//! `.cc`.
//!
//! The C++ class has one pure virtual method, `GetSuggestFileData`, and one
//! protected method, `NotifySuggestionUpdate`, with a data member. Here the
//! pure virtual method is the trait [`GetSuggestFileData`], and the data
//! member and the notify method are [`FileSuggestionProvider`]. A subclass
//! holds a `FileSuggestionProvider` and implements the trait.

use std::rc::Rc;

use chrome_browser_s2::file_suggest_util::{FileSuggestionType, GetSuggestFileDataCallback};

/// The base of file suggestion providers (such as the drive file suggestion
/// provider). A subclass should ensure that
/// [`FileSuggestionProvider::notify_suggestion_update`] is called when the
/// suggestions managed by the provider update.
pub struct FileSuggestionProvider {
    /// Runs with the type of the suggestions that updated.
    notify_update_callback: Rc<dyn Fn(FileSuggestionType)>,
}

impl FileSuggestionProvider {
    /// `FileSuggestionProvider(notify_update_callback)`.
    pub fn new(notify_update_callback: Rc<dyn Fn(FileSuggestionType)>) -> Self {
        Self {
            notify_update_callback,
        }
    }

    /// `NotifySuggestionUpdate(type)`: sends the notification that the
    /// suggestions of `type` update.
    pub fn notify_suggestion_update(&self, type_: FileSuggestionType) {
        (self.notify_update_callback)(type_);
    }
}

/// The pure virtual part of the C++ `FileSuggestionProvider`.
pub trait GetSuggestFileData {
    /// Queries for the suggested files managed by this provider and returns
    /// the suggested file data, including file paths and suggestion reasons,
    /// through `callback`. The returned suggestions have been filtered by the
    /// file last modification time. Only the files that have been modified
    /// more recently than a threshold are returned.
    ///
    /// The implementation must ensure that `callback` runs finally.
    fn get_suggest_file_data(&self, callback: GetSuggestFileDataCallback);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn notify_suggestion_update_runs_callback_with_type() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_in_callback = Rc::clone(&seen);
        let provider = FileSuggestionProvider::new(Rc::new(move |type_| {
            seen_in_callback.borrow_mut().push(type_);
        }));
        provider.notify_suggestion_update(FileSuggestionType::DriveFile);
        provider.notify_suggestion_update(FileSuggestionType::LocalFile);
        assert_eq!(
            *seen.borrow(),
            vec![FileSuggestionType::DriveFile, FileSuggestionType::LocalFile]
        );
    }
}

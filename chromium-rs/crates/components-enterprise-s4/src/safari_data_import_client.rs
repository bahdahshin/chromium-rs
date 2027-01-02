// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_data_importer/utility/safari_data_import_client.h`:
//! the interface that a client of the Safari importer implements. The header
//! has no `.cc`, so the importer (which is not in a crate) calls these methods.

use std::rc::{Rc, Weak};

use components_password_manager_s2::browser::import::import_results::ImportResults;

/// `user_data_importer::ImportPreparationError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportPreparationError {
    /// The import of this data type is blocked by enterprise policy.
    BlockedByPolicy,
}

/// `user_data_importer::CountOrError`.
pub type CountOrError = Result<usize, ImportPreparationError>;

/// `user_data_importer::SafariDataImportClient`.
pub trait SafariDataImportClient {
    /// Phase one: parsing data. Called when the import fails entirely, such as
    /// for an invalid file.
    fn on_total_failure(&self);

    /// The number of bookmarks in the input file. Reading List entries are
    /// counted by `on_reading_list_ready`.
    fn on_bookmarks_ready(&self, result: CountOrError);

    /// The number of Reading List entries in the input file.
    fn on_reading_list_ready(&self, result: CountOrError);

    /// The number of history items. This is an estimate, since the input may
    /// hold one history file per Safari profile.
    fn on_history_ready(&self, estimated_count: CountOrError);

    /// The passwords of the input file, with the conflicts that the client must
    /// resolve before it continues.
    fn on_passwords_ready(&self, results: Result<ImportResults, ImportPreparationError>);

    /// The number of payment cards in the input file.
    fn on_payment_cards_ready(&self, result: CountOrError);

    /// Phase two: executing the import. `count` is the number that were imported.
    fn on_bookmarks_imported(&self, count: usize);

    /// The Reading List entries that were imported.
    fn on_reading_list_imported(&self, count: usize);

    /// The history entries that were imported.
    fn on_history_imported(&self, count: usize);

    /// The passwords that were imported, with any errors.
    fn on_passwords_imported(&self, results: &ImportResults);

    /// The payment cards that were imported.
    fn on_payment_cards_imported(&self, count: usize);

    /// Vends a weak pointer to the implementer. The implementer holds the `Rc`,
    /// so the default body is `Rc::downgrade`.
    fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(self)
    }
}

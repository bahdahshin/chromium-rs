// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/printing/history/print_job_database.h`: the storage of
//! the print job history. The implementation is in `print_job_database_impl`.
//!
//! The callbacks are called after the method returns, and may be called after
//! the database is dropped, as the C++ comments say. The trait only states the
//! calls; an implementation decides where they run.

use crate::print_job_info::PrintJobInfo;

/// `PrintJobDatabase::InitializeCallback`.
pub type InitializeCallback = Box<dyn FnOnce(bool)>;

/// `PrintJobDatabase::SavePrintJobCallback`.
pub type SavePrintJobCallback = Box<dyn FnOnce(bool)>;

/// `PrintJobDatabase::DeletePrintJobsCallback`.
pub type DeletePrintJobsCallback = Box<dyn FnOnce(bool)>;

/// `PrintJobDatabase::GetPrintJobsCallback`.
pub type GetPrintJobsCallback = Box<dyn FnOnce(bool, Vec<PrintJobInfo>)>;

/// `PrintJobDatabase::GetPrintJobsFromProtoDatabaseCallback`: the entries are
/// `None` where the C++ `unique_ptr` is null.
pub type GetPrintJobsFromProtoDatabaseCallback = Box<dyn FnOnce(bool, Option<Vec<PrintJobInfo>>)>;

/// `ash::PrintJobDatabase`.
pub trait PrintJobDatabase {
    /// Initializes this database asynchronously. The callback runs after the
    /// call returned.
    fn initialize(&mut self, callback: InitializeCallback);

    /// Returns whether the database is initialized.
    fn is_initialized(&mut self) -> bool;

    /// Saves the print job in the storage.
    fn save_print_job(&mut self, print_job_info: &PrintJobInfo, callback: SavePrintJobCallback);

    /// Removes the print jobs with the given `ids` from the storage.
    fn delete_print_jobs(&mut self, ids: &[String], callback: DeletePrintJobsCallback);

    /// Removes all the print jobs from the storage.
    fn clear(&mut self, callback: DeletePrintJobsCallback);

    /// Retrieves all print jobs from the storage.
    fn get_print_jobs(&mut self, callback: GetPrintJobsCallback);
}

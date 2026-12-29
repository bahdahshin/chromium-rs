// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `AutofillWebDataBackend`, from
//! `components/autofill/core/browser/webdata/autofill_webdata_backend.h`.
//!
//! The interface that exposes the Autofill tables to the service and to the
//! sync bridges. The C++ raw observer pointers are `Rc` handles here, and
//! removing an observer compares them with `Rc::ptr_eq`. The methods for
//! Autofill profiles and entity instances are not ported, see
//! [`crate::autofill_change`].

use std::rc::Rc;

use components_sync_base_2::data_type::DataType;
use components_sync_device_info_s1::web_database::WebDatabase;

use crate::autofill_change::{
    CreditCardChange, IbanChange, ServerCvcChange, ValuableMetadataChange,
};
use crate::autofill_webdata_service_observer::{
    AutofillWebDataServiceObserverOnDBSequence, AutofillWebDataServiceObserverOnUISequence,
};

/// `AutofillWebDataBackend`.
pub trait AutofillWebDataBackend {
    /// `GetDatabase()`: the database, if there is one.
    fn get_database(&mut self) -> Option<&mut WebDatabase>;

    /// Adds an observer that is notified on the database sequence.
    fn add_observer_on_db_sequence(
        &mut self,
        observer: Rc<dyn AutofillWebDataServiceObserverOnDBSequence>,
    );

    /// Removes an observer notified on the database sequence.
    fn remove_observer_on_db_sequence(
        &mut self,
        observer: &Rc<dyn AutofillWebDataServiceObserverOnDBSequence>,
    );

    /// Adds an observer that is notified on the UI sequence.
    fn add_observer_on_ui_sequence(
        &mut self,
        observer: Rc<dyn AutofillWebDataServiceObserverOnUISequence>,
    );

    /// Removes an observer notified on the UI sequence.
    fn remove_observer_on_ui_sequence(
        &mut self,
        observer: &Rc<dyn AutofillWebDataServiceObserverOnUISequence>,
    );

    /// `CommitChanges()`: commits the open transaction. Only the parties that
    /// talk to the database directly use it, such as Sync.
    fn commit_changes(&mut self);

    /// `NotifyOfCreditCardChanged()`: the database sequence is notified.
    fn notify_of_credit_card_changed(&mut self, change: &CreditCardChange);

    /// `NotifyOfIbanChanged()`: the database sequence is notified.
    fn notify_of_iban_changed(&mut self, change: &IbanChange);

    /// `NotifyOnAutofillChangedBySync()`: the UI sequences are notified,
    /// asynchronously in C++.
    fn notify_on_autofill_changed_by_sync(&mut self, data_type: DataType);

    /// `NotifyOnServerCvcChanged()`: the database sequence is notified.
    fn notify_on_server_cvc_changed(&mut self, change: &ServerCvcChange);

    /// `NotifyOnValuableMetadataChanged()`: the database sequence is notified.
    fn notify_on_valuable_metadata_changed(&mut self, change: &ValuableMetadataChange);
}

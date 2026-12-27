// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The observers of the Autofill web data service, from
//! `components/autofill/core/browser/webdata/autofill_webdata_service_observer.h`.
//!
//! The C++ methods are virtual with empty bodies, so an observer overrides only
//! the ones it needs. They are traits with default methods here. The methods
//! for Autofill profiles and entity instances are not ported, because their
//! types are not in this crate. See [`crate::autofill_change`].

use components_sync_base_2::data_type::DataType;

use crate::autofill_change::{
    AutocompleteChangeList, CreditCardChange, IbanChange, ServerCvcChange, ValuableMetadataChange,
};

/// `AutofillWebDataServiceObserverOnDBSequence`: notified on the database
/// sequence when Autofill records change.
pub trait AutofillWebDataServiceObserverOnDBSequence {
    /// Called whenever autocomplete entries change. The changes come only from
    /// the old, non-label-sensitive autocomplete table.
    fn autocomplete_entries_changed(&self, changes: &AutocompleteChangeList) {
        let _ = changes;
    }

    /// Called when a credit card is added, removed or updated.
    fn credit_card_changed(&self, change: &CreditCardChange) {
        let _ = change;
    }

    /// Called when an IBAN is added, removed or updated.
    fn iban_changed(&self, change: &IbanChange) {
        let _ = change;
    }

    /// Called when a server CVC is added, removed or updated.
    fn server_cvc_changed(&self, change: &ServerCvcChange) {
        let _ = change;
    }

    /// Called when valuable metadata is added, updated or deleted.
    fn valuable_metadata_changed(&self, change: &ValuableMetadataChange) {
        let _ = change;
    }
}

/// `AutofillWebDataServiceObserverOnUISequence`: notified on the UI sequence
/// when Sync changes Autofill entries.
pub trait AutofillWebDataServiceObserverOnUISequence {
    /// Called when Autofill entries are modified by Sync. It can be called more
    /// than once for the same `data_type`.
    fn on_autofill_changed_by_sync(&self, data_type: DataType) {
        let _ = data_type;
    }
}

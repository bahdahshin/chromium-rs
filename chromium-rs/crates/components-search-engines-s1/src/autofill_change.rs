// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Change notifications, from `components/autofill/core/browser/webdata/autofill_change.h`
//! and `.cc`.
//!
//! `AutocompleteChange` is ported with its key type, `AutocompleteKey`.
//! `AutofillDataModelChange` is ported as a generic type. Its C++ `requires`
//! clause is not expressed, and the data type is checked against its key by
//! the [`ChangeKey`] trait, which is implemented here for the data types whose
//! ports are in this workspace. The C++ `CHECK`s are `assert!`s.
//!
//! The aliases for the profile and entity instance changes are not ported,
//! because `AutofillProfile` (`autofill_profile.h`) and the entity instance
//! classes are not ported in this crate.

use components_autofill_s1::valuable_types::{ValuableId, ValuableMetadata};
use components_autofill_s10::credit_card::CreditCard;
use components_autofill_s11::iban::{Iban, RecordType as IbanRecordType};
use components_autofill_s4::autocomplete_entry::AutocompleteKey;
use components_autofill_s4::server_cvc::ServerCvc;

/// `AutocompleteChange::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutocompleteChangeType {
    /// `ADD`.
    Add,
    /// `UPDATE`.
    Update,
    /// `REMOVE`.
    Remove,
    /// `EXPIRE`.
    Expire,
}

/// `AutocompleteChange`: a change to an autocomplete entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutocompleteChange {
    type_: AutocompleteChangeType,
    key: AutocompleteKey,
}

impl AutocompleteChange {
    /// `AutocompleteChange(type, key)`.
    pub fn new(type_: AutocompleteChangeType, key: AutocompleteKey) -> Self {
        Self { type_, key }
    }

    /// `type()`.
    pub fn type_(&self) -> AutocompleteChangeType {
        self.type_
    }

    /// `key()`.
    pub fn key(&self) -> &AutocompleteKey {
        &self.key
    }
}

/// `AutocompleteChangeList`.
pub type AutocompleteChangeList = Vec<AutocompleteChange>;

/// `AutofillDataModelChange::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataModelChangeType {
    /// `ADD`.
    Add,
    /// `UPDATE`.
    Update,
    /// `REMOVE`.
    Remove,
    /// `HIDE_IN_AUTOFILL`. For some profiles it hides the entry instead of
    /// removing it. See the C++ comment on the enum.
    HideInAutofill,
}

/// Checks that `key` identifies `self`, as the constructor of
/// `AutofillDataModelChange` does with a `CHECK`.
pub trait ChangeKey<K> {
    /// Returns true if `key` identifies this data model.
    fn key_matches(&self, key: &K) -> bool;
}

/// `AutofillDataModelChange<DataType, KeyType>`: a change to one data model.
#[derive(Clone, Debug)]
pub struct AutofillDataModelChange<D, K> {
    type_: DataModelChangeType,
    key: K,
    data_model: D,
}

impl<D: ChangeKey<K>, K> AutofillDataModelChange<D, K> {
    /// `AutofillDataModelChange(type, key, data_model)`.
    ///
    /// # Panics
    ///
    /// Panics if `key` does not identify `data_model`, for changes other than
    /// `REMOVE`. The C++ code `CHECK`s this.
    pub fn new(type_: DataModelChangeType, key: K, data_model: D) -> Self {
        // For REMOVE changes the data model is not checked.
        if type_ != DataModelChangeType::Remove {
            assert!(data_model.key_matches(&key));
        }
        Self {
            type_,
            key,
            data_model,
        }
    }
}

impl<D, K> AutofillDataModelChange<D, K> {
    /// `type()`.
    pub fn type_(&self) -> DataModelChangeType {
        self.type_
    }

    /// `key()`.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// `data_model()`.
    pub fn data_model(&self) -> &D {
        &self.data_model
    }
}

impl<D: PartialEq, K: PartialEq> PartialEq for AutofillDataModelChange<D, K> {
    /// `operator==`: the type and key are equal, and the data models are equal
    /// unless the change is a `REMOVE`.
    fn eq(&self, other: &Self) -> bool {
        self.type_ == other.type_
            && self.key == other.key
            && (self.type_ == DataModelChangeType::Remove || self.data_model == other.data_model)
    }
}

/// `IbanChange`'s key: the GUID of a local IBAN, or the instrument ID of a
/// server IBAN. It is `std::variant<std::string, int64_t>` in C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IbanKey {
    /// The GUID of a local IBAN.
    Guid(String),
    /// The instrument ID of a server IBAN.
    InstrumentId(i64),
}

/// Identified by `CreditCard::guid()` for local cards and
/// `CreditCard::server_id()` for server cards.
pub type CreditCardChange = AutofillDataModelChange<CreditCard, String>;

/// Identified by `Iban::guid()` for local IBANs and `Iban::instrument_id()` for
/// server IBANs.
pub type IbanChange = AutofillDataModelChange<Iban, IbanKey>;

/// Identified by `ServerCvc::instrument_id`.
pub type ServerCvcChange = AutofillDataModelChange<ServerCvc, i64>;

/// Identified by `ValuableMetadata::valuable_id`.
pub type ValuableMetadataChange = AutofillDataModelChange<ValuableMetadata, ValuableId>;

impl ChangeKey<String> for CreditCard {
    fn key_matches(&self, key: &String) -> bool {
        // A server card is identified by its server ID, not by an instrument ID.
        self.guid() == key || self.server_id() == key
    }
}

impl ChangeKey<IbanKey> for Iban {
    fn key_matches(&self, key: &IbanKey) -> bool {
        match self.record_type() {
            IbanRecordType::LocalIban => {
                matches!(key, IbanKey::Guid(guid) if guid == self.guid())
            }
            IbanRecordType::ServerIban => {
                matches!(key, IbanKey::InstrumentId(id) if *id == self.instrument_id())
            }
            // The C++ `CHECK`s that the record type is the server one, so any
            // other record type fails.
            _ => false,
        }
    }
}

impl ChangeKey<i64> for ServerCvc {
    fn key_matches(&self, key: &i64) -> bool {
        self.instrument_id == *key
    }
}

impl ChangeKey<ValuableId> for ValuableMetadata {
    fn key_matches(&self, key: &ValuableId) -> bool {
        self.valuable_id == *key
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/core/browser/dice_response_params.h` and
//! `dice_response_params.cc`.
//!
//! The C++ `UmaHistogramBoolean` call in `SigninInfo::AddAccount` becomes a
//! [`Histograms`] argument, so that the caller decides where samples go.

use chromium_base::metrics::Histograms;
use components_signin_s1::tribool::Tribool;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// What the user asked for in the Dice response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiceAction {
    /// No valid action.
    None,
    /// Sign in an account.
    Signin,
    /// Sign out of all sessions.
    Signout,
    /// Enable Sync on a signed-in account.
    EnableSync,
}

/// The data of a Dice response. The C++ `std::monostate` is `None` in
/// [`DiceResponseParams::data`].
#[derive(Debug)]
pub enum DiceData {
    Signin(SigninInfo),
    Signout(SignoutInfo),
    EnableSync(EnableSyncInfo),
}

/// The parameters of a Dice response, `signin::DiceResponseParams`.
#[derive(Debug, Default)]
pub struct DiceResponseParams {
    pub data: Option<DiceData>,
}

/// An account of a Dice response, `DiceResponseParams::AccountInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountInfo {
    pub gaia_id: GaiaId,
    pub email: String,
    pub session_index: i32,
}

impl AccountInfo {
    /// `DiceResponseParams::AccountInfo::kInvalidSessionIndex`.
    pub const INVALID_SESSION_INDEX: i32 = -1;

    /// `AccountInfo(gaia_id, email, session_index)`.
    pub fn new(gaia_id: GaiaId, email: String, session_index: i32) -> AccountInfo {
        AccountInfo {
            gaia_id,
            email,
            session_index,
        }
    }

    /// `AccountInfo::IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.gaia_id.empty()
            && !self.email.is_empty()
            && self.session_index != Self::INVALID_SESSION_INDEX
    }
}

impl Default for AccountInfo {
    fn default() -> Self {
        AccountInfo {
            gaia_id: GaiaId::default(),
            email: String::new(),
            session_index: Self::INVALID_SESSION_INDEX,
        }
    }
}

/// `SigninInfo` (of `DiceResponseParams`) with its accounts. Copies are not
/// allowed in C++, so this type is not `Clone`.
#[derive(Debug, Default)]
pub struct SigninInfo {
    linked_accounts_metadata: LinkedAccountsMetadata,
    accounts: Vec<SigninAccount>,
}

/// `DiceResponseParams::SigninInfo::SigninAccount`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SigninAccount {
    pub account_info: AccountInfo,
    pub authorization_code: String,
    pub no_authorization_code: bool,
    pub supported_algorithms_for_token_binding: String,
    pub mtls_token_binding: bool,
    pub token_binding_provider_key: String,
}

impl SigninAccount {
    /// `SigninAccount(account_info, authorization_code, no_authorization_code,
    /// supported_algorithms_for_token_binding, mtls_token_binding,
    /// token_binding_provider_key)`.
    pub fn new(
        account_info: AccountInfo,
        authorization_code: String,
        no_authorization_code: bool,
        supported_algorithms_for_token_binding: String,
        mtls_token_binding: bool,
        token_binding_provider_key: String,
    ) -> SigninAccount {
        SigninAccount {
            account_info,
            authorization_code,
            no_authorization_code,
            supported_algorithms_for_token_binding,
            mtls_token_binding,
            token_binding_provider_key,
        }
    }

    /// `SigninAccount::IsValid`.
    pub fn is_valid(&self) -> bool {
        self.account_info.is_valid()
            && (!self.authorization_code.is_empty() || self.no_authorization_code)
    }
}

/// `DiceResponseParams::SigninInfo::LinkedAccountsMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedAccountsMetadata {
    pub primary_is_connected: Tribool,
    pub initiator_id: GaiaId,
}

impl Default for LinkedAccountsMetadata {
    fn default() -> Self {
        LinkedAccountsMetadata {
            primary_is_connected: Tribool::Unknown,
            initiator_id: GaiaId::default(),
        }
    }
}

impl LinkedAccountsMetadata {
    /// `LinkedAccountsMetadata::IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.initiator_id.empty() && self.primary_is_connected != Tribool::Unknown
    }
}

impl SigninInfo {
    /// `SigninInfo::IsValid`.
    pub fn is_valid(&self) -> bool {
        if self.accounts.is_empty() {
            return false;
        }
        if !self.accounts.iter().all(SigninAccount::is_valid) {
            return false;
        }
        self.get_initiator().is_some()
    }

    /// `SigninInfo::GetInitiator`: the only account, or the account whose Gaia
    /// ID is the initiator in the metadata.
    pub fn get_initiator(&self) -> Option<&SigninAccount> {
        if self.accounts.len() == 1 {
            return self.accounts.first();
        }
        let initiator_id = &self.linked_accounts_metadata.initiator_id;
        self.accounts
            .iter()
            .find(|account| account.account_info.gaia_id == *initiator_id)
    }

    /// `SigninInfo::AddAccount`. Records `Signin.DiceAuthorizationCode` for a
    /// valid account.
    pub fn add_account(&mut self, account: SigninAccount, histograms: &Histograms) {
        if account.is_valid() {
            histograms.record(
                "Signin.DiceAuthorizationCode",
                i64::from(!account.authorization_code.is_empty()),
            );
        }
        self.accounts.push(account);
    }

    /// `SigninInfo::accounts()`.
    pub fn accounts(&self) -> &[SigninAccount] {
        &self.accounts
    }

    /// `SigninInfo::linked_accounts_metadata()`.
    pub fn linked_accounts_metadata(&self) -> &LinkedAccountsMetadata {
        &self.linked_accounts_metadata
    }

    /// `SigninInfo::set_linked_accounts_metadata`.
    pub fn set_linked_accounts_metadata(&mut self, metadata: LinkedAccountsMetadata) {
        self.linked_accounts_metadata = metadata;
    }
}

/// `DiceResponseParams::SignoutInfo`.
#[derive(Clone, Debug, Default)]
pub struct SignoutInfo {
    pub account_infos: Vec<AccountInfo>,
}

impl SignoutInfo {
    /// `SignoutInfo::IsValid`.
    pub fn is_valid(&self) -> bool {
        !self.account_infos.is_empty()
    }
}

/// `DiceResponseParams::EnableSyncInfo`.
#[derive(Clone, Debug, Default)]
pub struct EnableSyncInfo {
    pub account_info: AccountInfo,
}

impl EnableSyncInfo {
    /// `EnableSyncInfo::IsValid`.
    pub fn is_valid(&self) -> bool {
        self.account_info.is_valid()
    }
}

impl DiceResponseParams {
    /// `DiceResponseParams::IsValid`.
    pub fn is_valid(&self) -> bool {
        match self.user_intention() {
            DiceAction::None => false,
            DiceAction::Signin => self.signin_info().is_some_and(SigninInfo::is_valid),
            DiceAction::Signout => self.signout_info().is_some_and(SignoutInfo::is_valid),
            DiceAction::EnableSync => self
                .enable_sync_info()
                .is_some_and(EnableSyncInfo::is_valid),
        }
    }

    /// `DiceResponseParams::user_intention`.
    pub fn user_intention(&self) -> DiceAction {
        match self.data {
            Some(DiceData::Signin(_)) => DiceAction::Signin,
            Some(DiceData::Signout(_)) => DiceAction::Signout,
            Some(DiceData::EnableSync(_)) => DiceAction::EnableSync,
            None => DiceAction::None,
        }
    }

    /// `DiceResponseParams::signin_info() const`.
    pub fn signin_info(&self) -> Option<&SigninInfo> {
        match &self.data {
            Some(DiceData::Signin(info)) => Some(info),
            _ => None,
        }
    }

    /// `DiceResponseParams::signout_info() const`.
    pub fn signout_info(&self) -> Option<&SignoutInfo> {
        match &self.data {
            Some(DiceData::Signout(info)) => Some(info),
            _ => None,
        }
    }

    /// `DiceResponseParams::enable_sync_info() const`.
    pub fn enable_sync_info(&self) -> Option<&EnableSyncInfo> {
        match &self.data {
            Some(DiceData::EnableSync(info)) => Some(info),
            _ => None,
        }
    }

    /// `DiceResponseParams::signin_info()`.
    pub fn signin_info_mut(&mut self) -> Option<&mut SigninInfo> {
        match &mut self.data {
            Some(DiceData::Signin(info)) => Some(info),
            _ => None,
        }
    }

    /// `DiceResponseParams::signout_info()`.
    pub fn signout_info_mut(&mut self) -> Option<&mut SignoutInfo> {
        match &mut self.data {
            Some(DiceData::Signout(info)) => Some(info),
            _ => None,
        }
    }

    /// `DiceResponseParams::enable_sync_info()`.
    pub fn enable_sync_info_mut(&mut self) -> Option<&mut EnableSyncInfo> {
        match &mut self.data {
            Some(DiceData::EnableSync(info)) => Some(info),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "dice_response_params_tests.rs"]
mod tests;

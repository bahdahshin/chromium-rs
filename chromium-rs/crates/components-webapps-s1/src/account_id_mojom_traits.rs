// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/account_id/mojom/account_id_mojom_traits.h`.
//!
//! The C++ `EnumTraits` and `StructTraits` convert between `AccountId` and the
//! mojom types of `account_id.mojom`. chromium-mojom does not generate that
//! module, so the wire types are written here, with the fields of the mojom
//! file. Each conversion has the same rules as the C++ trait.

use components_user_manager_s1::account_id::{empty_account_id, AccountId, AccountType};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `signin::mojom::AccountType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum MojomAccountType {
    /// `UNKNOWN`.
    #[default]
    Unknown = 0,
    /// `GOOGLE`.
    Google = 1,
}

/// `signin::mojom::AccountId`: the fields of the struct in `account_id.mojom`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MojomAccountId {
    /// `account_type`.
    pub account_type: MojomAccountType,
    /// `id`: the Gaia id, or empty for an account of unknown type.
    pub id: String,
    /// `user_email`.
    pub user_email: String,
}

/// `EnumTraits<signin::mojom::AccountType, AccountType>::ToMojom`.
pub fn account_type_to_mojom(input: AccountType) -> MojomAccountType {
    match input {
        AccountType::Unknown => MojomAccountType::Unknown,
        AccountType::Google => MojomAccountType::Google,
    }
}

/// `EnumTraits<signin::mojom::AccountType, AccountType>::FromMojom`.
pub fn account_type_from_mojom(input: MojomAccountType) -> AccountType {
    match input {
        MojomAccountType::Unknown => AccountType::Unknown,
        MojomAccountType::Google => AccountType::Google,
    }
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::account_type`.
pub fn account_type(input: &AccountId) -> MojomAccountType {
    account_type_to_mojom(input.get_account_type())
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::id`. An account
/// of unknown type has no id: it is empty.
pub fn id(input: &AccountId) -> String {
    match input.get_account_type() {
        AccountType::Google => input.get_gaia_id().to_string(),
        AccountType::Unknown => String::new(),
    }
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::user_email`.
pub fn user_email(input: &AccountId) -> String {
    input.get_user_email().to_string()
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::ToMojom`: the
/// whole struct, as the C++ getters give it.
pub fn account_id_to_mojom(input: &AccountId) -> MojomAccountId {
    MojomAccountId {
        account_type: account_type(input),
        id: id(input),
        user_email: user_email(input),
    }
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::Read`. Returns
/// `None` when the C++ `Read` returns false: an account of unknown type with no
/// email, or an account that is not valid afterwards.
pub fn read(data: MojomAccountId) -> Option<AccountId> {
    let out = match account_type_from_mojom(data.account_type) {
        AccountType::Google => {
            AccountId::from_user_email_gaia_id(&data.user_email, GaiaId::new(data.id))
        }
        AccountType::Unknown => {
            // UNKNOWN type is used for users that have only email (e.g. in tests
            // or legacy users that have not run through migration code).
            // Bail if there is no user email.
            if data.user_email.is_empty() {
                return None;
            }
            AccountId::from_user_email(&data.user_email)
        }
    };
    if out.is_valid() {
        Some(out)
    } else {
        None
    }
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::IsNull`.
pub fn is_null(input: &AccountId) -> bool {
    !input.is_valid()
}

/// `StructTraits<signin::mojom::AccountIdDataView, AccountId>::SetToNull`.
pub fn set_to_null() -> AccountId {
    empty_account_id().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_type_round_trips() {
        for account_type in [AccountType::Unknown, AccountType::Google] {
            assert_eq!(
                account_type_from_mojom(account_type_to_mojom(account_type)),
                account_type
            );
        }
        assert_eq!(account_type_to_mojom(AccountType::Google) as i32, 1);
        assert_eq!(account_type_to_mojom(AccountType::Unknown) as i32, 0);
    }

    #[test]
    fn google_account_is_written_with_its_gaia_id() {
        let account = AccountId::from_user_email_gaia_id(
            "user@example.com",
            GaiaId::new("1234567890".to_string()),
        );
        let data = account_id_to_mojom(&account);
        assert_eq!(
            data,
            MojomAccountId {
                account_type: MojomAccountType::Google,
                id: "1234567890".to_string(),
                user_email: "user@example.com".to_string(),
            }
        );
        let read_back = read(data).expect("valid account");
        assert_eq!(read_back.get_account_type(), AccountType::Google);
        assert_eq!(read_back.get_user_email(), "user@example.com");
        assert_eq!(read_back.get_gaia_id().to_string(), "1234567890");
    }

    #[test]
    fn unknown_account_has_an_empty_id() {
        let account = AccountId::from_user_email("legacy@example.com");
        let data = account_id_to_mojom(&account);
        assert_eq!(data.account_type, MojomAccountType::Unknown);
        assert!(data.id.is_empty());
        let read_back = read(data).expect("valid account");
        assert_eq!(read_back.get_account_type(), AccountType::Unknown);
        assert_eq!(read_back.get_user_email(), "legacy@example.com");
    }

    #[test]
    fn unknown_account_without_email_is_rejected() {
        let data = MojomAccountId {
            account_type: MojomAccountType::Unknown,
            id: String::new(),
            user_email: String::new(),
        };
        assert_eq!(read(data), None);
    }

    #[test]
    fn null_account_is_null_and_set_to_null_gives_one() {
        let null_account = set_to_null();
        assert!(is_null(&null_account));
        let account = AccountId::from_user_email("a@example.com");
        assert!(!is_null(&account));
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/error_types.h` and `.cc`.
//!
//! The C++ `ErrorWrapper` holds `user_data_auth::CryptohomeErrorCode` and
//! `user_data_auth::CryptohomeErrorInfo`, which are generated from a protocol
//! buffer that is not in this tree. The types are taken as the trait
//! [`CryptohomeErrorTypes`], which the caller implements.

use std::fmt::{self, Write as _};

/// The types and functions of `user_data_auth` that `ErrorWrapper` uses.
pub trait CryptohomeErrorTypes {
    /// `user_data_auth::CryptohomeErrorCode`. The legacy code, a C++ enum of `int`.
    type Code: Copy + Eq + Into<i64>;
    /// `user_data_auth::CryptohomeErrorInfo`.
    type Info: Clone;

    /// `user_data_auth::CRYPTOHOME_ERROR_NOT_SET`.
    fn error_not_set() -> Self::Code;

    /// A new `CryptohomeErrorInfo` with `set_primary_action(PRIMARY_NO_ERROR)`
    /// already applied.
    fn info_primary_no_error() -> Self::Info;

    /// `info.error_id()`, as text.
    fn info_error_id(info: &Self::Info) -> String;

    /// `static_cast<int>(info.primary_action())`, as the enum value.
    fn info_primary_action(info: &Self::Info) -> i64;

    /// `info.possible_actions(i)` for each entry, as the enum values.
    fn info_possible_actions(info: &Self::Info) -> Vec<i64>;
}

/// `cryptohome::ErrorWrapper`. Holds the legacy code, and the info if it is set.
pub struct ErrorWrapper<P: CryptohomeErrorTypes> {
    /// `code_`, the legacy `CryptohomeErrorCode`.
    code: P::Code,
    /// `info_`, the new way to represent a cryptohome error. `None` if not set.
    info: Option<P::Info>,
}

/// `CloneInfo`. The C++ copies the pointed-to info, or gives null.
fn clone_info<I: Clone>(info: &Option<I>) -> Option<I> {
    info.clone()
}

impl<P: CryptohomeErrorTypes> ErrorWrapper<P> {
    /// The private constructor of the C++ class.
    fn new(code: P::Code, info: Option<P::Info>) -> Self {
        Self { code, info }
    }

    /// `ErrorWrapper::code`.
    pub fn code(&self) -> P::Code {
        self.code
    }

    /// `ErrorWrapper::info`. A copy of the info, or `None` if not set.
    pub fn info(&self) -> Option<P::Info> {
        self.info.clone()
    }

    /// `ErrorWrapper::success`. Code not set, with a primary action of no error.
    pub fn success() -> Self {
        Self::new(P::error_not_set(), Some(P::info_primary_no_error()))
    }

    /// `ErrorWrapper::CreateFrom`. Creates an error with both the legacy code
    /// and the new info. This should be used if possible.
    pub fn create_from(code: P::Code, info: P::Info) -> Self {
        Self::new(code, Some(info))
    }

    /// `ErrorWrapper::CreateFromErrorCodeOnly`. Only the legacy code is set. This
    /// is only used during the migration and will be removed in the future.
    pub fn create_from_error_code_only(code: P::Code) -> Self {
        Self::new(code, None)
    }
}

impl<P: CryptohomeErrorTypes> Clone for ErrorWrapper<P> {
    /// The copy constructor. The info is copied, not shared.
    fn clone(&self) -> Self {
        Self::new(self.code, clone_info(&self.info))
    }

    /// The copy assignment. Assigning to itself does nothing.
    fn clone_from(&mut self, other: &Self) {
        self.code = other.code;
        self.info = clone_info(&other.info);
    }
}

/// `operator<<(std::ostream&, const ErrorWrapper&)`.
impl<P: CryptohomeErrorTypes> fmt::Display for ErrorWrapper<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = String::new();
        let code: i64 = self.code.into();
        let _ = write!(text, "code={code} ");
        match &self.info {
            Some(info) => {
                let possible_actions: Vec<String> = P::info_possible_actions(info)
                    .into_iter()
                    .map(|action| (action as i32).to_string())
                    .collect();
                let _ = write!(text, "error_id={}", P::info_error_id(info));
                let _ = write!(
                    text,
                    " primary_action={}",
                    P::info_primary_action(info) as i32
                );
                let _ = write!(text, " possible_actions={}", possible_actions.join(","));
            }
            None => {
                let _ = write!(text, "info=nullopt");
            }
        }
        f.write_str(&text)
    }
}

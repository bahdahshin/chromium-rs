// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/user_manager`,
//! `components/account_id`, `components/session_manager` and
//! `components/certificate_transparency`.
//!
//! C++ files covered:
//!
//! - `components/user_manager/user_type.h` and `user_type.cc` as [`user_type`]
//! - `components/user_manager/include_exclude_account_id_filter.h` and `.cc` as
//!   [`include_exclude_account_id_filter`]
//! - `components/account_id/account_id.h` and `account_id.cc` as [`account_id`]
//! - `components/session_manager/session_manager_types.h` as
//!   [`session_manager_types`]
//! - `components/session_manager/core/session_manager_delegate.h` as
//!   [`session_manager_delegate`]
//! - `components/user_manager/user_image/user_image.h` as [`user_image`], and
//!   `user_image.cc` in part: see below
//!
//! ## Not ported
//!
//! - `components/user_manager/user_image/user_image.cc`: `UserImage::Encode`,
//!   `UserImage::CreateAndEncode`, `UserImage::ChooseImageFormat` and
//!   `UserImage::CreateStub` are missing. Encoding needs a `SkiaCodecs` backend
//!   and a bitmap that `ui-gfx-codec-s1` and `third-party-api` share, and
//!   these two crates have different bitmap types with no conversion. The stub
//!   needs the `ui::ResourceBundle` singleton and `IDR_LOGIN_DEFAULT_USER`.
//!   The three `UserImage` constructors and `MarkAsSafe` are ported.
//! - `components/user_manager/user.h` and `user.cc`: missing. They need
//!   `PrefService` for the profile preferences, the profile observers and the
//!   `UserManager` friends.
//! - `components/user_manager/user_manager.h` and `user_manager.cc`: missing.
//!   The `UserManager` interface needs `User`, the observers and the
//!   `PrefService` types, which are not ported here.
//! - `components/certificate_transparency/chrome_require_ct_delegate.h` and
//!   `.cc`: missing. They need the policy preferences and the certificate
//!   transparency types of `net`.
//! - `components/session_manager/core/session_manager.h` and `.cc`: missing.
//!   They need `UserManager`, `Session` and the session manager observers.
//!   `components/session_manager/core/session.h` is not in this crate.
//! - `components/account_id/account_id_literal.h`: the `AccountIdLiteral` type
//!   that `AccountId::Literal` names. It is not in this slice.
//!
//! ## Tests not ported
//!
//! - `components/certificate_transparency/chrome_require_ct_delegate_unittest.cc`:
//!   its cases need the certificate transparency delegate, which is missing.
//! - `components/session_manager/core/session_manager_unittest.cc`: its cases
//!   need `SessionManager`, which is missing.
//! - `components/user_manager/user_unittest.cc`: its cases need `User`, which is
//!   missing.
//!
//! ## Differences from the C++
//!
//! - `AccountId::StringToAccountType` returns `Option` instead of hitting
//!   `NOTREACHED()` on an unknown string. `AccountId::deserialize` takes data
//!   from outside, so it returns `None` where the C++ would abort, for an
//!   unknown account type or for an email that the constructor would refuse.
//! - `AccountId::get_account_id_key` returns `Option`, and returns `None` where
//!   the C++ `CHECK`s or hits `NOTREACHED()`.
//! - The `DCHECK` that an email is canonical is a `debug_assert!`, and it is
//!   not made in `AccountId::deserialize`, which takes data from outside.
//! - `IncludeExcludeAccountIdFilter` keeps its sets as maps from the email to
//!   the account id. Two account ids are the same member when their emails are
//!   the same, as with `base::flat_set` and `operator<`.
//! - `UserImage` keeps its bytes as `Rc<Vec<u8>>` in place of
//!   `scoped_refptr<base::RefCountedBytes>`, and its file path as a `PathBuf`.

pub mod account_id;
pub mod include_exclude_account_id_filter;
pub mod session_manager_delegate;
pub mod session_manager_types;
pub mod user_image;
pub mod user_type;

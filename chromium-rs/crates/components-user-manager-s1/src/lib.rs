// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/user_manager`,
//! `components/account_id` and `components/session_manager`. The
//! certificate transparency files are not ported; see "Not ported" below.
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
//! - `components/user_manager/user.h` and `user.cc` as [`user`]
//! - `components/session_manager/core/session_manager.h` and `.cc` as
//!   [`session_manager`]
//! - `components/session_manager/core/session.h` and `session.cc` as
//!   [`session`]. No crate has them yet (`components-autofill-s13` lists them
//!   as planned), so they are ported here, and that crate may take them over.
//! - `components/session_manager/core/session_manager_observer.h` as
//!   [`session_manager_observer`]. Same reason as `session.h`.
//!
//! ## Not ported
//!
//! - `components/user_manager/user_image/user_image.cc`: `UserImage::Encode`,
//!   `UserImage::CreateAndEncode`, `UserImage::ChooseImageFormat` and
//!   `UserImage::CreateStub` are missing. Encoding needs a `SkiaCodecs` backend
//!   and a bitmap that `ui-gfx-codec-s1` and `third-party-api` share, and
//!   these two crates have different bitmap types with no conversion. The stub
//!   needs the `ui::ResourceBundle` singleton and `IDR_LOGIN_DEFAULT_USER`.
//!   The stub image of a kiosk or guest user is taken from the caller through
//!   [`user::StubUserImage`] instead.
//! - `components/user_manager/user_manager.h` and `user_manager.cc`: missing.
//!   The C++ interface needs the observers and the `PrefService` types of the
//!   users. [`user_manager::UserManager`] is a trait with only the calls that
//!   `SessionManager` makes.
//! - `components/session_manager/core/session_manager.h`:
//!   `SessionManager::NotifyNetworkErrorScreenShown()` is declared but is not
//!   defined in the source tree, so it is not ported.
//! - `components/certificate_transparency/chrome_require_ct_delegate.h` and
//!   `.cc`: missing. They need the policy preferences and the certificate
//!   transparency types of `net`.
//! - `components/account_id/account_id_literal.h`: the `AccountIdLiteral` type
//!   that `AccountId::Literal` names. It is not in this slice.
//!
//! ## Tests not ported
//!
//! - `components/certificate_transparency/chrome_require_ct_delegate_unittest.cc`:
//!   its cases need the certificate transparency delegate, which is missing.
//! - `components/session_manager/core/session_manager_unittest.cc`,
//!   `LocalStateCommitTiming`: it checks when the Local State is committed to
//!   disk. The commits are made by `UserManagerImpl`
//!   (`components/user_manager/user_manager_impl.cc`) in `UserLoggedIn`,
//!   `SwitchActiveUser` and `OnSessionStarted`, and that file is in no slice.
//!   `SessionManager` writes no preferences itself, and this crate has only the
//!   [`user_manager::UserManager`] trait. The test environment
//!   `components/session_manager/test/user_session_test_environment.cc` is in
//!   no slice either.
//!
//! The other C++ tests of `user_unittest.cc` and
//! `session_manager_unittest.cc` are ported; see the differences below for how
//! their fixtures are replaced.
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
//! - `User` owns its profile preferences as `Rc<PrefService>` where the C++
//!   keeps a raw pointer. `User::get_path` takes the user data directory
//!   (`ash::DIR_USER_DATA`) as a parameter, and `User::set_type` takes the
//!   `Histograms` that it records to. The C++ `LOG` calls are not made.
//! - The C++ `User` constructors and setters are private with friends. Here the
//!   constructors and setters that the friends need are `pub`.
//! - Two C++ methods have the same name in Rust style: `HasGaiaAccount()`
//!   (returns the same as `TypeHasGaiaAccount` of the type) is
//!   `User::has_gaia_account_by_type`, and the lowercase `has_gaia_account()`
//!   switches on the type, as in C++. `IsAffiliated()` is
//!   `User::is_affiliated_or_false`, since `is_affiliated()` returns the
//!   `Option`.
//! - `User::set_user_policy_status` and the other setters are called directly
//!   in the tests. The C++ tests call `UserManager::SetUserPolicyStatus`, and
//!   `UserManager` is not ported.
//! - `SessionManager` is an `Rc`, and the process singleton is a thread-local
//!   `Weak` that `SessionManager::get` upgrades. The methods take `&self`,
//!   because the user manager calls back into the session manager. The C++
//!   observation of the user manager is replaced by the calls that the user
//!   manager makes: `on_user_profile_created` and `active_user_changed`.
//! - `SessionManager::sessions()` returns a `Ref`, so it must be dropped before
//!   any call that creates or removes a session.
//! - The tests of `SessionManager` use a fake user manager. It does not take
//!   the `TestingPrefServiceSimple` profile preferences, which the test
//!   environment would pass, because those preferences do not change the
//!   results of the tests.
//! - `GetPath` tests set the username hash directly, and check the path under
//!   a given directory, not under `ash::DIR_USER_DATA`.

pub mod account_id;
pub mod include_exclude_account_id_filter;
pub mod session;
pub mod session_manager;
pub mod session_manager_delegate;
pub mod session_manager_observer;
pub mod session_manager_types;
pub mod user;
pub mod user_image;
pub mod user_manager;
pub mod user_type;

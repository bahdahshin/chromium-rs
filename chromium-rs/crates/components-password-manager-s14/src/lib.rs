// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/password_manager/core/browser`: form parsing,
//! bulk leak checks, the reuse manager's sign-in notifier, the password store
//! results observer and the remote actor credential saving histograms.
//!
//! C++ files covered, with the Rust module for each:
//!
//! - `form_parsing/form_data_parser.{h,cc}` -> [`form_data_parser`]
//! - `leak_detection/bulk_leak_check_impl.{h,cc}` -> [`bulk_leak_check_impl`]
//! - `password_reuse_manager_signin_notifier_impl.{h,cc}` ->
//!   [`password_reuse_manager_signin_notifier_impl`]
//! - `password_store/password_store_results_observer.{h,cc}` ->
//!   [`password_store_results_observer`]
//! - `remote_actor/remote_actor_credential_saving_result.{h,cc}` ->
//!   [`remote_actor_credential_saving_result`]
//!
//! Every function of these files has a row in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has not been accepted, because the 72 C++ tests of the form
//! parser are not ported.
//!
//! ## Not ported
//!
//! Nothing in the listed C++ functions is left out. The parser in
//! [`form_data_parser`] calls the autofill regex engine
//! (`components_autofill_s1::autofill_regexes::RegexEngine`). The tree has no
//! production implementation of that engine, only test fakes, so the parser
//! takes the engine as a parameter and the caller must supply one.
//!
//! ## Tests not ported
//!
//! `form_data_parser_unittest.cc`: none of its 72 `TEST_F` cases are ported
//! (`FormParserTest.*`). Their expected results depend on regex matches of
//! field names, labels and values, and the tree has no regex engine to produce
//! them, so they cannot be run faithfully. The cases that use the same code
//! paths without regexes are not covered by a test here.
//!
//! `bulk_leak_check_impl_unittest.cc`: the `BulkLeakCheckTest` fixture used the
//! C++ identity test environment and mock request factory. Ported as
//! `bulk_leak_check_impl::tests` with fakes instead. All eleven `TEST_F` cases
//! have a test: `Create`, `CheckCredentialsAndDestroyImmediately`,
//! `CheckCredentialsAndDestroyAfterPayload`, the three access token error cases
//! (`CheckCredentialsAccessTokenAuthError`, `...NetError`, `...SignedOut`, in one
//! test, `access_token_errors_are_reported_as_leak_errors`),
//! `CheckCredentialsAccessDoesNetworkRequest`
//! (`lookup_carries_the_access_token_and_the_payload`),
//! `CheckCredentialsMultipleNetworkRequests`, `CheckCredentialsDecryptionError`,
//! `CheckCredentialsNotLeaked` and `CheckCredentialsLeaked`. The fake cipher is
//! an XOR with a key byte, and the fake server uses a second key, so the
//! expected results come from the same cipher steps as the C++ helpers. The
//! C++ `CheckCredentialsNotLeaked` also checks the user data of the credential;
//! the Rust `LeakCheckCredential` has no user data, so that check is left out.
//!
//! `password_reuse_manager_signin_notifier_impl_unittest.cc`: `Subscribed`,
//! `Unsubscribed` and `SignOutContentArea` are ported with a fake identity
//! manager, which passes the sign-in events on directly, as
//! `subscribed_clears_all_hashes_on_sign_out`,
//! `unsubscribed_does_not_clear_hashes` and
//! `sign_out_of_content_area_account_clears_its_hash`.
//!
//! ## Differences from the C++
//!
//! - `PasswordStoreResultsObserver::WaitForResults` blocks in C++ until the
//!   results arrive. Here it runs the queue until it is empty, then returns the
//!   results received so far. A missing result therefore returns an empty list
//!   instead of hanging.
//! - `FormDataParser` takes its regex engine, text services and histograms in
//!   `new`. The C++ code used globals for these.
//! - `AssemblePasswordForm` drops the unused form-predictions argument.
//! - `ClassifyAsPasswordForm` takes the regex and text engines as arguments.
//! - Histograms are recorded through `chromium_base::metrics::Histograms`
//!   and UKM through `services_network_s8`'s recorder, not through global UMA
//!   calls.
//! - `PasswordReuseManagerSigninNotifierImpl` does not implement the
//!   `PasswordReuseManagerSigninNotifier` trait of
//!   `components_password_manager_s3`. That trait passes a borrowed reuse manager
//!   per call, which cannot be stored safely. The notifier stores a `Weak` to a
//!   `GaiaPasswordHashes` trait object instead. Shutdown does not remove the
//!   observer from the identity manager's list.
//! - `BulkLeakCheckImpl` holds its state in a shared `Rc`. The stage callbacks
//!   hold a `Weak` to it, which plays the role of the C++ `WeakPtr`. Credentials
//!   are found in their stage queue by id, not by a holder pointer.
//! - `BulkLeakCheckImpl::new` takes the network request factory as an argument.
//!   The C++ default factory is not ported.
//!
//! ## Checking this crate
//!
//! `tools/slices/functions.py check` reports every file and line ported. The
//! regex-dependent tests listed above are the reason the test count is low.

pub mod bulk_leak_check_impl;
pub mod form_data_parser;
pub mod password_reuse_manager_signin_notifier_impl;
pub mod password_store_results_observer;
pub mod remote_actor_credential_saving_result;

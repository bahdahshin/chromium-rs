// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `device/fido` (slice device-fido-s13).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/auth_token_requester.h` and `device/fido/auth_token_requester.cc`:
//!   [`auth_token_requester`], complete except for the logging calls.
//! - `device/fido/appid_exclude_probe_task.h` and `device/fido/appid_exclude_probe_task.cc`:
//!   [`appid_exclude_probe_task`], complete except for the logging calls.
//! - `device/fido/u2f_sign_operation.h` and `device/fido/u2f_sign_operation.cc`:
//!   [`u2f_sign_operation`], complete except for the logging calls.
//! - `device/fido/get_assertion_task.h` and `device/fido/get_assertion_task.cc`:
//!   [`get_assertion_task`], complete except for the logging calls.
//!
//! ## Tests
//!
//! - `device/fido/auth_token_requester_unittest.cc`: all 11 tests are ported,
//!   in `auth_token_requester::tests`.
//! - `device/fido/u2f_sign_operation_unittest.cc`: all 12 tests are ported,
//!   in `u2f_sign_operation::tests`.
//! - `device/fido/get_assertion_task_unittest.cc`: 10 of 11 tests are ported,
//!   in `get_assertion_task::tests`. The one not ported is named below.
//! - `device/fido/appid_exclude_probe_task.cc` has no unit test file in the C++
//!   tree, so there are no tests of [`appid_exclude_probe_task`].
//!
//! Two tests use a scripted device in place of the C++ virtual device:
//! `u2f_sign_operation::tests::sign_success_with_fake_device` and
//! `get_assertion_task::tests::sign_success_with_fake`. The script gives the
//! answer that the virtual device gives for the one credential: the user
//! presence flag, the counter 1, and a signature that is not checked.
//!
//! ## Tests not ported
//!
//! - `get_assertion_task_unittest.cc`, `RedactLog`: it checks the FIDO event
//!   log after a response with secret values, which the device operation writes
//!   with the response redacted. `Ctap2DeviceOperation` in `device-fido-s8`
//!   leaves out that logging and takes no redacter, and this crate writes no log
//!   either, so there is no log for the test to read.
//!
//! The test vectors of [`test_data`] are copied from `device/fido/fido_test_data.h`
//! by a script. The fakes of [`test_support`] are: a scripted device for the
//! commands and answers of a test, a key library that checks only the DER of a
//! signature, and a PIN environment without a PIN protocol.
//!
//! ## Differences from the C++
//!
//! - `AuthTokenRequester` keeps its state in an `Rc`, and its callbacks hold a
//!   `Weak`, in place of the C++ weak pointers. The authenticator and the
//!   delegate are held in `RefCell`s. A callback that the delegate or the
//!   authenticator runs inside a call into it is run after that call returns,
//!   in the same order as in the C++.
//! - `AuthTokenRequester::Result` is named [`auth_token_requester::AuthTokenRequesterResult`],
//!   and the delegate is the trait [`auth_token_requester::AuthTokenRequesterDelegate`].
//! - The key library, the hash primitives, the PIN environment, the feature list
//!   and the histograms are parameters, not process globals. They are passed to
//!   [`appid_exclude_probe_task::AppIdExcludeProbeTask::new`],
//!   [`u2f_sign_operation::U2fSignOperation::new`] and
//!   [`get_assertion_task::GetAssertionTask::new`], which take a
//!   [`get_assertion_task::GetAssertionEnv`].
//! - The `FIDO_LOG` messages of the C++ are not written, and the failure
//!   messages of `LogAndFail` are dropped.
//! - Callbacks of device operations, and the callback of `GetAssertionTask`,
//!   run on a later task, so a task that is borrowed by its caller is not
//!   called back in place.
//! - `GetAssertionTask` uses a local request type for `authenticatorGetNextAssertion`,
//!   because the request type of `device-fido-s6` has no
//!   `AsCTAPRequestValuePair` in its crate.
//! - `GetAssertionTask` reports `Ctap2ErrOther` for a success without a
//!   response, and for a PRF input without a PIN protocol or key agreement.
//! - `AuthTokenRequester` treats a success without a response as invalid.
//! - `AppIdExcludeProbeTask` reports `Ctap2ErrOther` when the request has no
//!   App ID. Its callback's `Option<bool>` is always `None`.

pub mod appid_exclude_probe_task;
pub mod auth_token_requester;
pub mod get_assertion_task;
#[cfg(test)]
mod test_data;
#[cfg(test)]
mod test_support;
pub mod u2f_sign_operation;

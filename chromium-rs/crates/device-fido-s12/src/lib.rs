// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the enclave protocol and the CTAP make-credential path of Chromium's
//! `device/fido`.
//!
//! C++ files covered:
//! - `device/fido/enclave/enclave_protocol_utils.{h,cc}`: [`enclave_protocol_utils`].
//! - `device/fido/enclave/transact.{h,cc}`: [`transact`].
//! - `device/fido/u2f_register_operation.{h,cc}`: [`u2f_register_operation`].
//! - `device/fido/make_credential_task.{h,cc}`: [`make_credential_task`].
//!
//! Every function of these four C++ files has a Rust counterpart, listed in
//! `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging: the `FIDO_LOG` lines and the diagnostic dumps of requests and
//!   responses. The `Redact*` functions are ported, because they are plain
//!   functions of the data; they are called only from the logging, so the
//!   callers that log are not ported.
//! - The redacter of the make-credential operation is passed to the CTAP2
//!   operation, and the operation keeps it, but the operation does not log.
//! - The CTAP2 operation of `device_fido_s8` borrows itself while its device
//!   answers. A device that answers inside its `device_transact` call therefore
//!   panics in that crate. The parser of the CTAP2 register operation borrows
//!   the device, so a device that answers inside its call panics there too.
//!   The other callbacks of this crate run later, as described under
//!   "Differences".
//!
//! ## Tests not ported
//!
//! Every C++ test of the three test files is ported, with the same inputs and
//! expected values, except for the parts named here.
//!
//! - `RedactLog` (`make_credential_task_unittest.cc`) reads the text that the
//!   CTAP2 operation of `device_fido_s8` logs through its redacter. That
//!   operation takes no redacter and logs nothing in this port, so the test
//!   checks the redacted fields of the same response, and that the secret does
//!   not survive redaction.
//! - `TestRegisterSuccessWithFake` (`make_credential_task_unittest.cc`) runs
//!   `VirtualCtap2Device`, which is in no crate. The
//!   `TestRegisterSuccessWithFake` of `u2f_register_operation_unittest.cc` runs
//!   `VirtualU2fDevice`, which is partly ported in `device-fido-s5`: its
//!   `FidoDevice` adapter is not. Both tests use `MockFidoDevice` with a canned
//!   response that the test builds, with a credential ID of the size the C++
//!   check expects. They check the parser of this crate, not the output of a
//!   virtual authenticator.
//!
//! The tests are in `src/enclave_protocol_utils/tests.rs`,
//! `src/make_credential_task/tests.rs` and `src/u2f_register_operation/tests.rs`.
//! Besides the C++ tests they hold a few tests of the Rust behaviour: a second
//! take of the make-credential callback, a silent probing of an exclude list,
//! and an answer that a device gives inside its call.
//!
//! ## Differences from the C++
//!
//! - The C++ globals are arguments: the key library (`lib`), the primitives
//!   (`primitives`), the random source (`rng`), the feature list (`features`),
//!   the current time (`now`), the histograms (`histograms`) and the enclave
//!   environment (`env`).
//! - C++ variant returns (`std::variant<T, ErrorResponse>`) are `Result`.
//! - Operations and tasks are `Rc<RefCell<_>>` with `Weak` back-references,
//!   instead of raw pointers and `WeakPtr`.
//! - The callbacks from a device or an operation into this crate run on a later
//!   task of the current queue: the continuations after `FidoDevice::try_wink`,
//!   the answers of the U2F device commands, the answers of the silent GetAssertion
//!   and the dummy touch of the make-credential task, the make-credential
//!   result, and the failure of a U2F register whose request cannot be converted.
//!   So the task
//!   and the operation are not borrowed when they run. The C++ runs some of these
//!   at once, inside the call that made the device answer.
//! - The retries of the U2F register operation use `post_delayed`.
//! - `to_cbor` panics on a null or a double value, as the C++ `NOTREACHED` does.
//! - `build_command_request_body` calls its callback with `None` if the CBOR
//!   encoding of the command fails. The C++ code has no check for this case.
//! - `build_get_assertion_command` and `build_make_credential_command` panic if
//!   the request is not a JSON dict. This is the C++ `GetDict()` CHECK. The
//!   signatures cannot return an error, so the CHECK stays a panic, and the
//!   `# Panics` sections say so.
//! - `Transaction::OnData` of the enclave transaction runs in a posted task, where
//!   the C++ code runs it at once from the WebSocket client. The order of the
//!   responses does not change.
//! - `Transaction::StartInternal` handles a missing first handshake message: the
//!   port records `HandshakeFailed` and completes the transaction. The C++
//!   `BuildInitialMessage` always returns a message, so this path has no C++
//!   counterpart.
//! - The second take of a make-credential callback runs a no-op callback, where
//!   the C++ `OnceCallback` would be null.
//! - `Transact` uses its environment argument (`TransactEnv`) instead of the
//!   C++ globals and the attestation check is the [`transact::EnclaveAttestation`]
//!   trait, which wraps `device_fido_s11`'s `process_attestation`.

#[cfg(test)]
mod test_data;
#[cfg(test)]
mod test_device;
#[cfg(test)]
mod test_support;

pub mod enclave_protocol_utils;
pub mod make_credential_task;
pub mod transact;
pub mod u2f_register_operation;

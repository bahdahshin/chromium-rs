// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `device/fido` for the biometric enrollment, the
//! credential management, the device abstraction and the CTAP2 operations, and
//! the PIN/UV Auth Protocol implementations.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/bio/enrollment.h`, `enrollment.cc`: [`enrollment`]
//! - `device/fido/bio/enroller.h`, `enroller.cc`: [`enroller`]
//! - `device/fido/credential_management.h`, `credential_management.cc`:
//!   [`credential_management`]
//! - `device/fido/fido_device.h`, `fido_device.cc`: [`fido_device`]
//! - `device/fido/device_operation.h`: [`device_operation`]
//! - `device/fido/ctap2_device_operation.h`: [`ctap2_device_operation`]
//! - `device/fido/ctap_authenticator_selection_request.h`,
//!   `ctap_authenticator_selection_request.cc`:
//!   [`ctap_authenticator_selection_request`]
//! - `device/fido/fido_task.h`, `fido_task.cc`: [`fido_task`]
//! - `device/fido/pin_internal.h`, `pin_internal.cc`: [`pin_internal`]. The
//!   interface is `device_fido_s3::pin_internal`, and the implementations
//!   ProtocolV1 and ProtocolV2 are in this crate.
//!
//! ## Not ported
//!
//! - Logging. The `FIDO_LOG` calls are left out, and with them the
//!   `cbor::WriteDiagnostic` output and the redacter of
//!   `Ctap2DeviceOperation`, which exist only for the log.
//! - `base::SequencedTaskRunner::GetCurrentDefault()` is
//!   [`device_operation::current_default`], one task queue per thread.
//! - `CredentialManagementRequest::EncodeAsCBOR`. The header declares it, and no
//!   file of the source tree defines it. The adapter
//!   [`credential_management::CredentialManagementPreviewRequestAdapter`] is
//!   generic over the trait [`credential_management::EncodeAsCbor`], which the
//!   caller implements.
//! - `FidoDevice::GetTunnelDevice` returns the trait
//!   `device_fido_s7::fido_tunnel_device::FidoTunnelDevice`, which has no methods
//!   here.
//! - The `BioEnroller` callbacks of the C++ code bind weak pointers, and run
//!   without the enroller. Here they hold a `Weak` reference, and they do
//!   nothing once the enroller has been dropped.
//!
//! ## Tests not ported
//!
//! The C++ files of this slice have no unit tests of their own. The tests of
//! this crate were written from the C++ code, and `device/fido/pin_unittest.cc`
//! is ported in part, see below. They cover:
//!
//! - the enrollment response parser and the sensor-info and cancel requests
//!   ([`enrollment`]);
//! - the credential management requests, the get-next encoding with the preview
//!   command, the metadata and relying-party parsers, and the string fixup
//!   predicates ([`credential_management`]);
//! - the discovery of a device, the done callback of a device in an error state,
//!   the unrecognised-credential statuses and the transport check
//!   ([`fido_device`]);
//! - the response handling of [`ctap2_device_operation::Ctap2DeviceOperation`]:
//!   the command byte, the payload, the error codes and the rejected payloads
//!   ([`ctap2_device_operation`]);
//! - the authenticatorSelection request ([`ctap_authenticator_selection_request`]);
//! - the encryption and the authentication of both PIN/UV Auth Protocols, with
//!   a shared key given directly ([`pin_internal`]). These are the
//!   `EncryptDecrypt` and `AuthenticateVerify` tests of
//!   `device/fido/pin_unittest.cc`, for `kV1` and `kV2`, and a test of the
//!   PIN/UV Auth Token form of `ProtocolV2::Authenticate`.
//!
//! Not ported, and not tested here:
//!
//! - `device/fido/pin_unittest.cc`: `PINProtocolTest.EncapsulateDecapsulate`,
//!   for `kV1` and `kV2`. It calls `Encapsulate`, which makes a P-256 key, and
//!   checks that the shared key is the ECDH secret. The crate takes the key
//!   library as the trait `KeyLibrary`. The only implementations of that trait
//!   in the workspace are test fakes, and none makes real P-256 keys. So the
//!   test has no real keys here. The tests of this crate use a key library that
//!   makes no keys.
//! - The state machine of `BioEnroller` has no test here. No C++ test names
//!   `BioEnroller` directly. `device/fido/bio/enrollment_handler_unittest.cc`
//!   runs it through `EnrollmentHandler`, which this crate does not port.
//! - The AES-CBC of the tests is the padded primitive of `crypto_s1::reference`,
//!   turned into the unpadded form. It is test code only, and the crate itself
//!   takes AES-CBC as the trait [`pin_internal::RawAesCbc`].
//!
//! ## Differences from the C++
//!
//! - The `FidoDevice` abstraction is a trait. Its state is the struct
//!   [`fido_device::FidoDeviceState`], and the devices are held as
//!   `Rc<RefCell<dyn FidoDevice>>`. The C++ raw pointers are shared references.
//! - Callbacks are `Box<dyn FnOnce>`. A callback that the C++ binds to a
//!   `WeakPtr` holds a `Weak` reference here.
//! - Several C++ overloads have different names. `AsCTAPRequestValuePair` is
//!   the free function `as_ctap_request_value_pair` of each module, and the
//!   trait [`ctap2_device_operation::AsCtapRequestValuePair`]. The trait is also
//!   implemented for the requests of `device_fido_s6` and `device_fido_s7`.
//! - `BioEnrollmentSampleStatus` has no value for 0x0C, which the C++ range
//!   accepts. A response with that status is rejected by
//!   [`enrollment::parse_bio_enrollment_response`].
//! - `BioEnrollmentResponse::operator==` is [`enrollment::bio_enrollment_response_eq`],
//!   which compares the fields that the C++ operator compares.
//! - `ProtocolV2::Authenticate` with a key that is neither 32 nor 64 bytes is a
//!   `debug_assert!` failure, and gives an empty result in a release build.
//!   `ProtocolV2::Verify` then returns false. `ProtocolV2::Decrypt` of an input
//!   shorter than the IV gives an empty result. The C++ code has no such
//!   branch. A PIN/UV Auth Token and the input of a decryption can come from the
//!   device, so the port does not rely on their size.
//! - `BioEnroller` does not call its delegate or its authenticator while it is
//!   borrowed. Each method returns [`enroller::Action`]s, and the caller runs
//!   them.
//! - `Ctap2DeviceOperation::new` takes no redacter, since it only made log
//!   output.

pub mod credential_management;
pub mod ctap2_device_operation;
pub mod ctap_authenticator_selection_request;
pub mod device_operation;
pub mod enroller;
pub mod enrollment;
pub mod fido_device;
pub mod fido_task;
pub mod pin_internal;

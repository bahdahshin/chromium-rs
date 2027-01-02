// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/components`, `chromeos/ui`,
//! `chromeos/services` and `skia/` directories, in slice 2 of this series.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! Each C++ file pair has a module of the same name. The list below is the
//! C++ file and its module.
//!
//! - `chromeos/components/mojo_bootstrap/pending_connection_manager.h` and
//!   `.cc`: [`pending_connection_manager`]. Fully ported.
//! - `chromeos/components/cdm_factory_daemon/mojom/cdm_types_enum_mojom_traits.h`:
//!   [`cdm_types_enum_mojom_traits`]. Fully ported.
//! - `chromeos/components/mahi/public/cpp/mahi_media_app_events_proxy.h` and
//!   `.cc`: [`mahi_media_app_events_proxy`]. Fully ported.
//! - `chromeos/components/mahi/public/cpp/mahi_types.h` and `.cc`:
//!   [`mahi_types`]. Fully ported.
//! - `chromeos/components/mahi/public/cpp/mahi_util.h` and `.cc`:
//!   [`mahi_util`]. Fully ported.
//! - `chromeos/components/mahi/public/cpp/mahi_web_contents_manager.h` and
//!   `.cc`: [`mahi_web_contents_manager`]. Fully ported.
//! - `chromeos/components/onc/certificate_scope.h` and `.cc`:
//!   [`certificate_scope`]. Fully ported.
//! - `chromeos/components/onc/variable_expander.h` and `.cc`:
//!   [`variable_expander`]. Fully ported.
//! - `chromeos/components/webauthn/webauthn_request_registrar.h` and `.cc`:
//!   [`webauthn_request_registrar`]. Fully ported.
//! - `chromeos/system/core_scheduling.h` and `.cc`: [`core_scheduling`].
//!   Fully ported, with the system calls behind a trait.
//! - `chromeos/ui/clipboard_history/clipboard_history_types.h`:
//!   [`clipboard_history_types`]. Fully ported.
//! - `chromeos/ui/frame/caption_buttons/snap_controller.h` and `.cc`:
//!   [`snap_controller`]. Fully ported.
//! - `chromeos/ui/frame/multitask_menu/float_controller_base.h` and `.cc`:
//!   [`float_controller_base`]. Fully ported.
//! - `chromeos/services/machine_learning/public/cpp/service_connection.h` and
//!   `.cc`: [`ml_service_connection`]. Fully ported, except the tests listed
//!   below.
//! - `chromeos/services/chromebox_for_meetings/public/cpp/service_connection.h`
//!   and `.cc`: [`chromebox_service_connection`]. Fully ported, except the
//!   test listed below.
//! - `chromeos/services/chromebox_for_meetings/public/cpp/service_adaptor.h`
//!   and `.cc`: [`service_adaptor`]. Ported, except the template overload of
//!   `GetService`, which is listed below.
//! - `skia/public/mojom/hdr_metadata_mojom_traits.h`:
//!   [`hdr_metadata_mojom_traits`]. Fully ported.
//! - `skia/ext/skia_histogram.h` and `.cc`: [`skia_histogram`]. Fully ported.
//!
//! ## Not ported
//!
//! - The template `ServiceAdaptor::GetService(mojo::Remote<Interface>&,
//!   callback)` is not ported. It passes the receiver end of a typed pipe as
//!   a message pipe. `chromium-mojom` lacks the accessor for that: a `Handle`
//!   from a typed `PendingReceiver` (the C++ `PassPipe()`). The non-template
//!   `ServiceAdaptor::get_service` takes the `Handle` and is ported.
//! - The `chromeos.cfm.mojom` interfaces `CfmServiceContext` and
//!   `CfmServiceAdaptor` are not in `chromium-mojom`. [`chromebox_service_connection`]
//!   holds the calls of them that this crate makes, and `Handle` stands for
//!   the message pipe. `ResetWithReason` and the disconnect reason are not in
//!   `chromium-mojom` either: see the test list below.
//! - The platform implementations of the two `ServiceConnection` classes
//!   (`service_connection_ash.cc`, `service_connection_lacros.cc`) are not in
//!   this slice. [`ml_service_connection::get_instance`] and
//!   [`chromebox_service_connection::get_instance`] take the constructor of
//!   the real instance as a parameter. The real instance is therefore not
//!   available: the C++ tests that use it cannot run here.
//! - `base::ReadFileToString`, `prctl` and the sysfs reads of
//!   `core_scheduling` are behind [`core_scheduling::CoreSchedulingSystem`].
//!   std has no `prctl`, so the caller supplies the calls.
//! - Logging (`LOG`, `VLOG`, `DLOG`, `PLOG`) and `ScopedAllowBlocking` are
//!   left out.
//! - The `chromeos.cdm.mojom` enums are generated from a mojom file that no
//!   crate has. [`cdm_types_enum_mojom_traits::mojom`] holds the five enums
//!   that this file maps, with the variant names of that file.
//! - `skhdr::` and `aura::Window` are not in the source tree or in a crate.
//!   The HDR types are defined in [`hdr_metadata_mojom_traits`] with the
//!   fields of the C++ types. `aura::Window` is passed as `&dyn Any`.
//!   `AdaptiveGlobalToneMap::isValid()` is Skia code, so the caller passes
//!   its rule to [`hdr_metadata_mojom_traits::read_adaptive_global_tone_map`].
//! - `content::WebContents` has too many associated types to be used as a
//!   `dyn` trait. [`mahi_web_contents_manager::MahiWebContentsManager`]
//!   takes the pointer as `&dyn Any`.
//! - `kIsMahiMenuKey` is defined as a `ui::ClassProperty` of `ui-base-s1`.
//!   The property storage is not part of this crate.
//! - `appid_util.h` and `.cc` of the chromebox directory are not in this
//!   slice, and are not ported here.
//!
//! ## Tests not ported
//!
//! - `chromeos/services/machine_learning/public/cpp/service_connection_unittest.cc`:
//!   14 of its 20 tests are ported in `ml_service_connection_tests`, against
//!   the fake in `ml_fakes`. The other 6 are not ported, because they use the
//!   real connection from `ServiceConnection::GetInstance()`, which is in
//!   `service_connection_ash.cc` and `service_connection_lacros.cc`. Those
//!   files are not in the source tree, so no test can reach them from this
//!   crate. They are `LoadBuiltinModel`, `LoadFlatBufferModel`,
//!   `LoadTextClassifier`, `LoadHandwritingModel`, `LoadGrammarModel` and
//!   `LoadImageAnnotator`.
//! - `chromeos/services/chromebox_for_meetings/public/cpp/service_connection_unittest.cc`:
//!   `FakeBindServiceContext` is ported in `chromebox_service_connection`. It
//!   checks the success flag. The C++ also checks `remote.is_bound()`, which
//!   `chromium-mojom` has no method for: a `Remote` exists only when it is
//!   bound.
//!   `RestrictedServiceContextUnavailableByDefault` is not ported: it checks
//!   the disconnect reason of the receiver (`ResetWithReason` and
//!   `set_disconnect_with_reason_handler`), which `chromium-mojom` does not
//!   expose. The default `bind_restricted_service_context` only drops the
//!   receiver, which closes the pipe without a reason.
//! - `chromeos/services/chromebox_for_meetings/public/cpp/service_adaptor_unittest.cc`
//!   (`BindServiceAdaptor`) is ported in `service_adaptor`.
//!
//! The tests of `pending_connection_manager_unittest.cc` and
//! `chromeos/components/onc/variable_expander_unittest.cc` are ported. The
//! C++ tests of the other files do not exist.
//!
//! The fakes are in test code only: `chromebox_fakes` for
//! `fake_service_connection.cc` and `fake_service_context.cc` of
//! `chromebox_for_meetings`, and `ml_fakes` for the machine learning
//! `fake_service_connection.cc`. Shared memory regions are `Handle` values,
//! and the tests use a handle for the 256 x 256 region of zeros, since the
//! fake does not read the region. As in the C++ fake, the machine learning
//! fake answers `load_speech_recognizer` and `load_heatmap_palm_rejection`
//! with success and keeps the client. The removed methods do nothing, and
//! the SODA recognizer methods do nothing.
//!
//! ## Differences from the C++
//!
//! - The singletons (`PendingConnectionManager::GetForDriveFs`,
//!   `MahiWebContentsManager::Get`, `WebAuthnRequestRegistrar::Get` and the
//!   others) are per thread. They hold `Weak` references, so they do not keep
//!   the object alive. Their constructors and destructors become registration
//!   guards.
//! - `base::ScopedFD` is `Option<OwnedFd>`: `None` is the empty descriptor.
//! - `std::u16string` is `Vec<u16>`, so that unpaired surrogates are kept.
//!   `std::string` that holds bytes is `Vec<u8>`, as in `variable_expander`.
//! - `VariableExpander::expand_value`: when the expansion of a string value is
//!   not valid UTF-8, which is possible when `${name,pos,count}` cuts a
//!   multi-byte character, the value is left unchanged and the result is
//!   `false`. The C++ keeps the bytes.
//! - `base::UnguessableToken` default-constructed is the empty token, which is
//!   `None` in the structs that have a default.
//! - The histogram functions of `skia_histogram` record the sample with
//!   `chromium_base::metrics::Histograms`. The bucket arguments define
//!   buckets in the C++, which `Histograms` does not model; they are taken
//!   and not used. The atomic histogram-pointer cache is not ported.
//! - `CoreScheduling` caches the results of the C++ function-local statics in
//!   each instance, not once per process.
//! - `CertificateScope::default_scope` is `CertificateScope::Default()`.
//! - `MahiPageInfo`, `MahiPageContent` and other structs with `std::optional`
//!   or `UnguessableToken` fields are described in the field comments.
//! - `ServiceAdaptor::get_context` returns `None` when the platform connection
//!   is missing, so `bind_service_adaptor` and `get_service` send nothing. The
//!   C++ dereferences the null instance there.
//! - `ml_service_connection` and `chromebox_service_connection` are
//!   `ServiceConnection` traits, and the test fake is held as a `Weak` that
//!   the caller keeps alive, as the C++ does not take ownership.

pub mod cdm_types_enum_mojom_traits;
pub mod certificate_scope;
pub mod chromebox_service_connection;
pub mod clipboard_history_types;
pub mod core_scheduling;
pub mod float_controller_base;
pub mod hdr_metadata_mojom_traits;
pub mod mahi_media_app_events_proxy;
pub mod mahi_types;
pub mod mahi_util;
pub mod mahi_web_contents_manager;
pub mod ml_service_connection;
pub mod pending_connection_manager;
pub mod service_adaptor;
pub mod skia_histogram;
pub mod snap_controller;
pub mod variable_expander;
pub mod webauthn_request_registrar;

#[cfg(test)]
mod chromebox_fakes;
#[cfg(test)]
mod ml_fakes;
#[cfg(test)]
mod ml_service_connection_tests;

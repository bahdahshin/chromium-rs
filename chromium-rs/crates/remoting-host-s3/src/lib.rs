// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Linux and POSIX host files of `remoting/host`, the
//! signaling constants and FTL device IDs, and four Blink headers.
//!
//! ## C++ files covered
//!
//! - `remoting/host/linux/gvariant_type.h` and `.cc`
//! - `remoting/host/linux/user_session_eligibility.h` and `.cc`
//! - `remoting/host/pam_utils.h` and `.cc`
//! - `remoting/host/peer_session.h`
//! - `remoting/host/posix/signal_handler.h` and `.cc`
//! - `remoting/host/remote_ssl_private_key.h` and `.cc`
//! - `remoting/host/remote_client_cert_store.h` and `.cc`
//! - `remoting/host/remote_open_url/remote_open_url_constants.h` and `.cc`
//! - `remoting/host/remote_open_url/remote_open_url_util.h` and `.cc`
//! - `remoting/host/setup/host_starter.h` and `.cc`
//! - `remoting/host/shutdown_watchdog.h` and `.cc`
//! - `remoting/host/webauthn/remote_webauthn_constants.h` and `.cc`
//! - `remoting/host/worker_process_ipc_delegate.h`
//! - `remoting/signaling/corp_messaging_constants.h` and `.cc`
//! - `remoting/signaling/ftl_device_id_provider.h`
//! - `remoting/signaling/ftl_host_device_id_provider.h` and `.cc`
//! - `third_party/blink/renderer/core/css/parser/css_parser_mode.h`
//! - `third_party/blink/renderer/modules/webcodecs/codec_trace_names.h`
//! - `third_party/blink/renderer/platform/audio/audio_frame_stats_accumulator.h` and `.cc`
//!
//! ## Not ported
//!
//! - The Windows branches: the registry check in `remote_open_url_util`, the
//!   Windows ProgIDs and application names in `remote_open_url_constants`, and
//!   the Windows side of `shutdown_watchdog`.
//! - `GetValidLoginShells()` reads the host list through libc
//!   `setusershell()`. The port takes that list from a `UserShellSource`
//!   supplied by the caller.
//! - Logging. Every `LOG` and `HOST_LOG` call is left out, as in chromium-base.
//!   So `RemoteSSLPrivateKey::OnDisconnected` and the watchdog's error message
//!   are not written.
//! - `PeerSessionFactory` and `PeerSession` are traits. The Mojo binding of
//!   `PeerSession::EventHandler` to `mojom::PeerSessionEventHandler` is left
//!   to the caller.
//!
//! ## Tests not ported
//!
//! None. Every TEST_F and TEST of the five C++ test files is ported.
//!
//! ## Differences from the C++
//! - `gvariant_type`: the compile-time `Type<N>` and the `consteval` functions
//!   are the run-time functions, with the same results. The GLib conversions
//!   (`gvariant_type()` and `Type(const GVariantType*)`) take a
//!   `GVariantTypeConverter`, which the caller supplies. A type string that is
//!   not UTF-8 is replaced with U+FFFD, since `Type` holds a `String`.
//! - `pam_utils`: a PAM conversation that needs an answer gives `PAM_CONV_ERR`
//!   and logs nothing. The C++ aborts with `LOG(FATAL)`. A panic must not go
//!   into the PAM library. Log messages are not written by this crate.
//! - `signal_handler`: the process signal handler and the event loop are in
//!   `SignalOs`. The C++ `char` is treated as signed, as on the platforms
//!   Chromium builds for, so a signal number of 128 or more never matches.
//! - `shutdown_watchdog`: `base::Watchdog` is replaced by a thread and a
//!   channel. `Alarm()` calls `std::process::exit()` instead of `_exit()`,
//!   so `atexit()` handlers run. The error message of `Alarm()` is not
//!   written.
//! - `remote_ssl_private_key`: the Mojo pipe is `SslPrivateKeyRemote`. The
//!   disconnect handler only logs in the C++, so the port does not register
//!   one, and `on_disconnected()` does nothing.
//! - `remote_client_cert_store`: the broker is the trait `CertificateBroker`,
//!   and `ClientCertificateDetails` is defined here, since `chromium-mojom`
//!   has neither. `None` for the broker means the C++ remote is not valid.
//!   The caller supplies `IsIssuedByEncoded`, the `TaskQueue` on which the
//!   request is deferred (in place of `SequencedTaskRunner::GetCurrentDefault()`),
//!   and the clock that the identities are sorted by (in place of
//!   `base::Time::Now()`).
//!   The identities are sorted with a stable sort. The C++ `std::sort` is not
//!   stable, so identities that compare equal may come in another order.
//!   `get_client_certs()` takes a non-null request, since `Arc` cannot be null.
//! - Constants: names are the C++ names without the `k` prefix, in upper case
//!   (`kCorpSignalingDomain` is `CORP_SIGNALING_DOMAIN`).
//! - `host_starter`: `HostStarter::Result` is `HostStarterResult`, and
//!   `HostStarter::Params` is `HostStarterParams`.
//! - `ftl_host_device_id_provider`: the Linux prefix is used. The ChromeOS
//!   prefix is in `CHROMEOS_DEVICE_ID_PREFIX`, and `with_prefix` takes any prefix.
//! - `audio_frame_stats_accumulator`: `base::ClampedNumeric<uint64_t>` is a
//!   saturating `u64`. The C++ `size_t` glitch event count wraps, as the port's
//!   `wrapping_add` does.
//! - `gvariant_type`: `ToFixed` and `ToFixedTuple` only convert between the
//!   dynamic and the fixed forms of a type. Rust has one `Type`, so they are
//!   mapped to `Type::from_string` and `Type::unpack` in `PORTED.tsv`.
//! - `codec_trace_names`: the C++ trace name `"::Ouput"` is kept as it is.
//! - `user_session_eligibility`: `GetValidLoginShells()` takes its list from a
//!   `UserShellSource`. `EtcShellsSource` reads `/etc/shells` for the host,
//!   with the default `/bin/sh` and `/bin/csh` when the file cannot be read.
//! - `remote_client_cert_store_unittest.cc`,
//!   `ImmediateGetClientCertsOnChannelProxyIpcThread`: the test runs on a
//!   `std::thread`. The store, its task queue and the fake broker are made on
//!   that thread, in place of the IPC channel and its associated interface.
//! - `ftl_device_id_provider_unittest.cc`: the classes of its two tests that no
//!   other crate has are ported in this crate, in
//!   `signaling::ftl_client_uuid_device_id_provider` and
//!   `signaling::ftl_support_host_device_id_provider`. Their files are not in
//!   the slice list. The client UUID takes its random bytes from a `Random`
//!   given by the caller, in place of `base::Uuid::GenerateRandomV4()`.

pub mod blink;
pub mod linux;
pub mod pam_utils;
pub mod peer_session;
pub mod posix;
pub mod remote_client_cert_store;
pub mod remote_open_url;
pub mod remote_ssl_private_key;
pub mod setup;
pub mod shutdown_watchdog;
pub mod signaling;
pub mod webauthn;
pub mod worker_process_ipc_delegate;

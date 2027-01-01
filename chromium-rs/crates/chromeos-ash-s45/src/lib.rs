// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/services/secure_channel`,
//! `chromeos/services/assistant/public/shared`, `chromeos/constants`,
//! `chromeos/ui/frame/immersive` and `chromeos/printing`.
//!
//! Ported files:
//! - `ble_weave_packet_receiver`: the Weave packet receiver of a BLE connection.
//! - `client_channel_impl`: the concrete client channel of Secure Channel.
//! - `connection_attempt`, `connection_attempt_impl`: the connection attempt and
//!   its implementation.
//! - `printer_config_cache`: the cache of printer configuration files.
//! - `remote_ppd_fetcher`: the fetcher of remote PPD files.
//! - `url_download`: the network trait that the two printing files use. It has
//!   no C++ counterpart; see "Differences from the C++".
//! - `assistant_constants`, `chromeos_switches`, `immersive_revealed_lock`: the
//!   constants, switches and revealed lock of the files with the same names.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The Windows, Apple and Android parts of the C++ files, if any.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests of the ported files is left out.
//!
//! ## Differences from the C++
//!
//! - `GetGeminiAppPreinstallActivationTimeThreshold` takes the command line and
//!   a UTC date parser as parameters. chromium-base has no process-wide
//!   `CommandLine` and no `base::Time::FromUTCString`.
//! - The network is the [`url_download::UrlDownloader`] trait, not
//!   `network::SimpleURLLoader`. The URL loader needs a URL loader factory, a
//!   network environment and a traffic annotation, and none of them is in the
//!   crate set. The printing fetchers take the trait, and the caller gives an
//!   implementation for the network.
//! - `ClientChannelImpl` and `ConnectionAttemptImpl` are handles that own their
//!   state through `Rc`. The mojom pipes hold only `Weak` references to it, so a
//!   dropped handle disconnects its channel. The C++ owns the receivers directly.
//! - The disconnect handler of the channel gets no disconnect reason: the
//!   mojom bindings of the crate do not pass one.
//! - After the channel has disconnected, a send or a metadata request does
//!   nothing, and its callback never runs. A payload registration keeps its
//!   transfer callback, and its result callback never runs.
//! - A message whose payload is not UTF-8 is not sent, because a mojom string
//!   holds UTF-8. Its sent callback does not run.
//! - The factories of the C++ `Factory::Create` take the task queue as an extra
//!   parameter, and the test factories are per thread.
//! - `ImmersiveRevealedLock` holds its delegate through `Weak`. When the
//!   delegate is already gone at construction, no lock is taken.
//! - `ConnectionAttemptDelegateSlot` panics where the C++ `NOTREACHED()` is
//!   reached: a notify call without a delegate.

pub mod assistant_constants;
pub mod ble_weave_packet_receiver;
pub mod chromeos_switches;
pub mod client_channel_impl;
pub mod connection_attempt;
pub mod connection_attempt_impl;
pub mod immersive_revealed_lock;
pub mod printer_config_cache;
pub mod remote_ppd_fetcher;
pub mod url_download;

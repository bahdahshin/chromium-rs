// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `remoting/signaling`, with the files
//! `ipc/message_mojom_traits`, `google_apis/common/api_key_request_util` and
//! `sandbox/linux/services/yama`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `sandbox/linux/services/yama.h` and `.cc` as [`yama`]. The `prctl`,
//!   `access` and `open`/`read` calls are the methods of [`yama::YamaSystem`],
//!   which the caller supplies. Safe Rust with std has none of them.
//! - `google_apis/common/api_key_request_util.h` and `.cc` as
//!   [`api_key_request_util`]. `AddDefaultAPIKeyToRequest` takes the key that
//!   the C++ `GetAPIKey(channel)` gives, because the process-wide key cache and
//!   its build-time defaults are not ported here. The overload with
//!   [`api_key_request_util::add_default_api_key_to_request_from_cache`] reads
//!   an [`google_apis_gaia_s1::google_api_keys::ApiKeyCache`] that the caller
//!   supplies.
//! - `ipc/message_mojom_traits.h` and `.cc` as [`message_mojom_traits`]. The
//!   mojom `IPC::mojom::MessageData` is not in `chromium-mojom`, so `read` takes
//!   its two fields as arguments.
//! - `remoting/signaling/corp_messaging_client.h` and `.cc` as
//!   [`corp_messaging_client`]. The `ProtobufHttpClient` calls are the methods of
//!   the trait [`corp_messaging_client::CorpHttpTransport`], which the caller
//!   supplies, and the virtual methods of `CorpMessagingClient` are the trait
//!   [`corp_messaging_client::CorpMessagingClientApi`].
//! - `remoting/signaling/corp_signal_strategy.h` and `.cc` as
//!   [`corp_signal_strategy`]. The Jingle message conversion is the trait
//!   [`corp_signal_strategy::JingleMessageStructConverter`], which the caller
//!   supplies.
//!
//! - `remoting/signaling/ftl_signal_strategy.h` and `.cc` as
//!   [`ftl_signal_strategy`]. The header's `FtlListener` is the trait
//!   [`ftl_signal_strategy::FtlListener`]. The FTL messaging client is the trait
//!   [`ftl_signal_strategy::FtlMessagingClientApi`], the registration manager
//!   and the OAuth token getter are the traits of `remoting-host-s12` and
//!   `remoting-base-s1`, and the Jingle conversions and `ParseStanzaXml` are the
//!   trait [`ftl_signal_strategy::FtlStanzaCodec`]. The negotiated formats are
//!   kept in [`lru_cache::LruCache`].
//!
//! ## Not ported
//!
//! - `remoting/signaling/ftl_signal_strategy.h` and `.cc`: the constructor that
//!   builds `FtlRegistrationManager` and `FtlMessagingClient` from a
//!   `network::SharedURLLoaderFactory` and an `FtlDeviceIdProvider`, and the
//!   protected default constructor. Those concrete classes are in other crates,
//!   and the caller builds them and passes them as traits: see
//!   [`ftl_signal_strategy::FtlSignalStrategy::new`].
//!
//! ## Tests not ported
//!
//! - `sandbox/linux/services/yama_unittest.cc`: `Yama.GetStatus` is ported as
//!   `yama::tests::get_status_of_the_machine_is_consistent`, with a
//!   `YamaSystem` in the test code that reads `/proc` with std. The tests
//!   below are not ported. `Yama.RestrictPtraceWorks`,
//!   `Yama.RestrictPtraceSucceedsWhenYamaPresent`,
//!   `Yama.RestrictPtraceIsDefault`. They fork child processes and call
//!   `ptrace` and `waitid` on them. Safe Rust with std cannot do that. The
//!   logic of this crate (the choice of the `prctl` argument and the result) is
//!   tested with a fake [`yama::YamaSystem`].
//! - `remoting/signaling/corp_messaging_client_unittest.cc` is ported in
//!   `corp_messaging_client::tests`.
//! - `remoting/signaling/ftl_signal_strategy_unittest.cc`: all 43 `TEST_F` are
//!   ported in `ftl_signal_strategy::tests`. Two of them,
//!   `SendMessage_IqStanza_Success` and
//!   `SendMessage_IqStanza_InvalidPayload_FallbackLogging`, check the text of
//!   the C++ `HOST_LOG` and `LOG` output with a `MockLog`. This crate writes no
//!   log lines, so those two tests check the message that is sent and not the
//!   log text. `ReceiveStanza_RejectUtf16StanzaWithDtd` is ported with UTF-8
//!   text, see the differences below.
//! - `remoting/signaling/corp_signal_strategy_unittest.cc`: all 16 `TEST_F` are
//!   ported in `corp_signal_strategy::tests`, with one more test for a listener
//!   that disconnects from its own state callback.
//!
//! ## Differences from the C++
//!
//! - Yama: the `errno` values are those of the generic Linux numbering, which
//!   `asm-generic/errno-base.h` gives (`ENOENT` 2, `EINVAL` 22, `ENOSYS` 38).
//!   `PR_SET_PTRACER` and `PR_SET_PTRACER_ANY` come from
//!   `sandbox_linux_s6::linux_prctl`.
//! - Yama: the `DCHECK` and `CHECK` of the C++ are `debug_assert!` and
//!   `assert!`. `NOTREACHED` and `PCHECK` panic.
//! - Listeners that are already running. A listener that calls back into the
//!   strategy from its own callback is borrowed, so the nested notification
//!   that would reach it is skipped instead of panicking (the C++ `ObserverList`
//!   delivers it). Other listeners still get it, in order. This applies to the
//!   corp and FTL strategies alike.
//! - FTL: the `InvalidateCache()` and `SignOut()` calls of `HandleHttpStatusError`
//!   that come back while the OAuth token getter or the registration manager is
//!   running are made when that call returns. Calls that a synchronous
//!   collaborator makes back into the same collaborator are deferred this way
//!   instead of panicking.
//! - FTL: `~FtlSignalStrategy` drops the core at once. The C++ posts its deletion
//!   to the sequence. Messages already given to the messaging client still go
//!   out, and their callbacks find no core.
//! - FTL: `ChromotingXmppMessage::stanza` is a `String` in `chromium-proto`, so
//!   the UTF-16 bytes of `ReceiveStanza_RejectUtf16StanzaWithDtd` cannot be
//!   carried. The test uses the same DTD as UTF-8 text. The proto field should
//!   be bytes.
//! - FTL: `HOST_LOG`, `VLOG` and `LOG` messages are not ported.
//! - API keys: header values are bytes, as in `net::HttpRequestHeaders`.
//!   `GetAPIKey(url)` and `GetAPIKey(headers)` return `Vec<u8>`.

pub mod api_key_request_util;
pub mod corp_messaging_client;
pub mod corp_signal_strategy;
pub mod ftl_signal_strategy;
pub mod lru_cache;
pub mod message_mojom_traits;
pub mod yama;

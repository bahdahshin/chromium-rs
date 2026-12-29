// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Types that the ported files use, but that are not ported in this crate.
//! Each is a small trait. The caller, or the crate that ports the type,
//! implements it. Nothing here implements behaviour.

use std::fmt::Debug;

/// `net::SSLPrivateKey`: a client certificate's private key, used by
/// `HttpTransaction::RestartWithCertificate`. The key is not ported.
pub trait SSLPrivateKey: Debug + Send + Sync {}

/// `net::TransportInfo`: the transport information that the connected
/// callback of `HttpTransaction` receives. Its fields are not ported here.
pub trait TransportInfo: Debug {}

/// `net::WebSocketHandshakeStreamBase::CreateHelper`: the helper that makes
/// a WebSocket handshake stream. The WebSocket code is not ported here.
pub trait WebSocketHandshakeStreamCreateHelper {}

/// `net::SharedDictionaryIsolationKey`. It is used only as the argument of
/// `SharedDictionaryGetter`.
pub trait SharedDictionaryIsolationKey: Debug {}

/// `net::SharedDictionary`: a shared dictionary for a request. It is used
/// only as the result of `SharedDictionaryGetter`.
pub trait SharedDictionary: Debug + Send + Sync {}

/// `net::ConnectionManagementConfig` (`net/base/reconnect_notifier.h`). It
/// is held by `HttpRequestInfo` and is not ported here.
pub trait ConnectionManagementConfig: Debug + Send + Sync {}

/// `base::OnceClosure`.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `base::SequencedTaskRunner`: runs tasks in order on one sequence. The
/// runner of the current sequence is supplied by the caller
/// (`SequencedTaskRunner::GetCurrentDefault()`).
pub trait SequencedTaskRunner {
    /// `PostTask`. The task runs later, on the sequence of the runner.
    fn post_task(&self, task: OnceClosure);
}

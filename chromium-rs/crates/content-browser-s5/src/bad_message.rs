// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `mojo::ReportBadMessage`: the reaction to a message that a peer must not
//! send. In Chromium it ends the connection with that peer, and the message is
//! logged. The bindings of `chromium-mojom` have no such call, so the caller
//! supplies the reaction as this trait.

/// The reaction to a bad message from a peer.
pub trait BadMessageReporter {
    /// `mojo::ReportBadMessage(message)`.
    fn report_bad_message(&self, message: &str);
}

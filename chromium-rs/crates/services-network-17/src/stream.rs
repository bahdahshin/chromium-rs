// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `WebTransport::Stream`: one WebTransport stream, which moves bytes between
//! a QUIC stream and the Mojo data pipes of the renderer.
//!
//! The Mojo watchers of the C++ are replaced by calls from the session. The
//! session calls `send()` or `receive()` when the QUIC stream or a data pipe
//! may have changed, and it runs them as posted tasks, as the C++ does.

use std::rc::Rc;

use chromium_mojom::bindings::{DataPipeConsumer, DataPipeError, DataPipeProducer};
use chromium_mojom::services::network::public::mojom::web_transport::WebTransportSendStreamStats;

use crate::datagram::StreamPriority;
use crate::quic::WebTransportStream;
use crate::session::{PostedTask, Shared};

/// The largest chunk moved between a QUIC stream and a data pipe in one step.
/// The C++ uses the contiguous span that the pipe offers, which has no fixed
/// size here.
const MAX_CHUNK_BYTES: usize = 64 * 1024;

/// A bidirectional, outgoing or incoming stream of one session.
///
/// `outgoing` and `incoming` refer to the same QUIC stream when the stream is
/// bidirectional. Each is cleared when the QUIC stream or the data pipe on
/// that side is finished.
pub(crate) struct Stream {
    id: u32,
    outgoing: Option<Rc<dyn WebTransportStream>>,
    incoming: Option<Rc<dyn WebTransportStream>>,
    // For `outgoing`: the renderer writes here.
    readable: Option<DataPipeConsumer>,
    // For `incoming`: the renderer reads from here.
    writable: Option<DataPipeProducer>,
    // Bytes taken from `readable` that QUIC has not accepted yet. The C++
    // leaves them in the pipe until QUIC accepts them. The data pipe here has
    // no two-phase read, so the bytes are kept here instead, in the same order.
    outgoing_pending: Vec<u8>,
    // Bytes taken from QUIC that the data pipe has not accepted yet.
    incoming_pending: Vec<u8>,
    // A FIN was read from QUIC, and it is handled after `incoming_pending`
    // has been written.
    incoming_fin_pending: bool,
    has_seen_end_of_pipe_for_readable: bool,
    has_received_fin_from_client: bool,
    // Bytes removed from the QUIC stream. A pending chunk counts as removed.
    bytes_forwarded_to_data_pipe: u64,
}

impl Stream {
    /// `Stream(transport, stream, readable, writable)`: a bidirectional stream.
    pub(crate) fn new_bidirectional(
        id: u32,
        stream: Rc<dyn WebTransportStream>,
        readable: DataPipeConsumer,
        writable: DataPipeProducer,
    ) -> Self {
        Self::new(
            id,
            Some(stream.clone()),
            Some(stream),
            Some(readable),
            Some(writable),
        )
    }

    /// `Stream(transport, outgoing, readable)`: a unidirectional stream that
    /// this side sends.
    pub(crate) fn new_outgoing(
        id: u32,
        stream: Rc<dyn WebTransportStream>,
        readable: DataPipeConsumer,
    ) -> Self {
        Self::new(id, Some(stream), None, Some(readable), None)
    }

    /// `Stream(transport, incoming, writable)`: a unidirectional stream that
    /// the peer sends.
    pub(crate) fn new_incoming(
        id: u32,
        stream: Rc<dyn WebTransportStream>,
        writable: DataPipeProducer,
    ) -> Self {
        Self::new(id, None, Some(stream), None, Some(writable))
    }

    fn new(
        id: u32,
        outgoing: Option<Rc<dyn WebTransportStream>>,
        incoming: Option<Rc<dyn WebTransportStream>>,
        readable: Option<DataPipeConsumer>,
        writable: Option<DataPipeProducer>,
    ) -> Self {
        debug_assert!(outgoing.is_some() == readable.is_some());
        debug_assert!(incoming.is_some() == writable.is_some());
        Self {
            id,
            outgoing,
            incoming,
            readable,
            writable,
            outgoing_pending: Vec::new(),
            incoming_pending: Vec::new(),
            incoming_fin_pending: false,
            has_seen_end_of_pipe_for_readable: false,
            has_received_fin_from_client: false,
            bytes_forwarded_to_data_pipe: 0,
        }
    }

    /// `Init()`: registers the send side and starts the first pass over both
    /// pipes. The C++ arms the watchers at this point.
    pub(crate) fn init(&mut self, shared: &mut Shared) {
        if self.outgoing.is_some() {
            debug_assert!(self.readable.is_some());
            shared.transport.register_send_stream(self.id);
            shared.post(PostedTask::Send(self.id));
        }
        if self.incoming.is_some() {
            debug_assert!(self.writable.is_some());
            shared.post(PostedTask::Receive(self.id));
        }
    }

    /// `NotifyFinFromClient()`: the renderer closed its side of the stream.
    pub(crate) fn notify_fin_from_client(&mut self) {
        self.has_received_fin_from_client = true;
        self.may_send_fin();
    }

    /// `SetPriority()`.
    pub(crate) fn set_priority(&self, priority: StreamPriority) {
        if let Some(outgoing) = &self.outgoing {
            outgoing.set_priority(priority);
        }
    }

    /// `Abort()`: resets the send side with `code`. Returns the final send
    /// stats, or `None` when there is no send side.
    pub(crate) fn abort(
        &mut self,
        shared: &mut Shared,
        code: u32,
    ) -> Option<WebTransportSendStreamStats> {
        let outgoing = self.outgoing.take()?;
        let stats = shared.take_send_stream_stats(self.id);
        outgoing.reset_with_user_code(code);
        self.readable = None;
        self.outgoing_pending.clear();
        self.may_dispose_later(shared);
        stats
    }

    /// `StopSending()`: asks the peer to stop, and finishes the receive side.
    pub(crate) fn stop_sending(&mut self, shared: &mut Shared, code: u32) {
        let Some(incoming) = self.incoming.clone() else {
            return;
        };
        self.finalize_receive_stats();
        incoming.send_stop_sending(code);
        self.writable = None;
        self.incoming_pending.clear();
        self.may_dispose_later(shared);
    }

    /// The part of `~Stream()` that resets the stream. The session calls it
    /// before it drops the stream. A closing or torn-down session does nothing.
    pub(crate) fn drop_stream(&self, shared: &Shared) {
        let stream = self.incoming.as_ref().or(self.outgoing.as_ref());
        let Some(stream) = stream else {
            return;
        };
        if shared.closing || shared.torn_down {
            return;
        }
        stream.maybe_reset_due_to_stream_object_gone();
    }

    /// Spec bytesReceived: the bytes that the peer has sent up to the stream's
    /// current position, whether or not they reached the data pipe.
    pub(crate) fn bytes_received(&self) -> u64 {
        let readable = self
            .incoming
            .as_ref()
            .map_or(0, |incoming| incoming.readable_bytes() as u64);
        self.bytes_forwarded_to_data_pipe + readable
    }

    /// `FinalizeReceiveStats()`: fixes the byte count and detaches the receive
    /// side. Returns the count.
    pub(crate) fn finalize_receive_stats(&mut self) -> u64 {
        self.bytes_forwarded_to_data_pipe = self.bytes_received();
        self.incoming = None;
        self.bytes_forwarded_to_data_pipe
    }

    /// `Send()`: moves data from the outgoing data pipe into the QUIC stream.
    pub(crate) fn send(&mut self) {
        self.may_send_fin();
        loop {
            let Some(outgoing) = self.outgoing.clone() else {
                return;
            };
            if self.readable.is_none() || !outgoing.can_write() {
                return;
            }
            if self.outgoing_pending.is_empty() {
                let Some(readable) = self.readable.as_ref() else {
                    return;
                };
                match readable.read(MAX_CHUNK_BYTES) {
                    Ok(data) => self.outgoing_pending = data,
                    // The C++ arms the watcher here. The session calls send()
                    // again when the pipe has data.
                    Err(DataPipeError::ShouldWait) => return,
                    Err(DataPipeError::Closed) => {
                        self.has_seen_end_of_pipe_for_readable = true;
                        self.may_send_fin();
                        return;
                    }
                }
            }
            // A failed write keeps the chunk, and the next send() retries it.
            if !outgoing.write(&self.outgoing_pending) {
                return;
            }
            self.outgoing_pending.clear();
        }
    }

    /// `MaySendFin()`: sends the FIN once the renderer closed the pipe and
    /// called SendFin().
    pub(crate) fn may_send_fin(&mut self) {
        let (Some(outgoing), true) = (self.outgoing.as_ref(), self.readable.is_some()) else {
            return;
        };
        if !self.has_seen_end_of_pipe_for_readable || !self.has_received_fin_from_client {
            return;
        }
        // The outgoing side is kept, so that the stream's ACK can still arrive.
        if outgoing.send_fin() {
            self.readable = None;
        }
        // Otherwise send() retries.
    }

    /// `Receive()`: moves data from the QUIC stream into the incoming data
    /// pipe, and finishes the stream at its FIN.
    pub(crate) fn receive(&mut self, shared: &mut Shared) {
        loop {
            let Some(incoming) = self.incoming.clone() else {
                return;
            };
            if self.incoming_pending.is_empty() && !self.incoming_fin_pending {
                if incoming.readable_bytes() > 0 {
                    let mut buffer = vec![0u8; incoming.readable_bytes().min(MAX_CHUNK_BYTES)];
                    let result = incoming.read(&mut buffer);
                    buffer.truncate(result.bytes_read);
                    self.bytes_forwarded_to_data_pipe += result.bytes_read as u64;
                    self.incoming_pending = buffer;
                    self.incoming_fin_pending = result.fin;
                } else {
                    // Even with no readable bytes, the FIN at the end of the
                    // stream still has to be read.
                    let result = incoming.read(&mut []);
                    if !result.fin {
                        return;
                    }
                    self.incoming_fin_pending = true;
                }
            }
            if !self.incoming_pending.is_empty() {
                let Some(writable) = self.writable.as_ref() else {
                    return;
                };
                match writable.write(&self.incoming_pending) {
                    Ok(written) => {
                        self.incoming_pending
                            .drain(..written.min(self.incoming_pending.len()));
                    }
                    // The C++ arms the watcher here.
                    Err(DataPipeError::ShouldWait) => return,
                    Err(DataPipeError::Closed) => {
                        // The client does not want more data. Keep the count
                        // for the stats request that may follow.
                        let bytes_received = self.finalize_receive_stats();
                        shared.put_final_receive_stream_stats(self.id, bytes_received);
                        self.writable = None;
                        self.incoming_pending.clear();
                        self.incoming_fin_pending = false;
                        self.may_dispose_later(shared);
                        return;
                    }
                }
                if !self.incoming_pending.is_empty() {
                    return;
                }
            }
            if self.incoming_fin_pending {
                self.incoming_fin_pending = false;
                let bytes_received = self.finalize_receive_stats();
                shared.client_on_incoming_stream_closed(self.id, true, bytes_received);
                self.writable = None;
                self.may_dispose_later(shared);
                return;
            }
        }
    }

    /// `OnResetStreamReceived()`: the peer reset its send side.
    pub(crate) fn on_reset_stream_received(&mut self, shared: &mut Shared, error: u32) {
        let bytes_received = self.finalize_receive_stats();
        shared.client_on_received_reset_stream(self.id, error, bytes_received);
        self.writable = None;
        self.incoming_pending.clear();
        self.incoming_fin_pending = false;
        self.may_dispose_later(shared);
    }

    /// `OnStopSendingReceived()`: the peer asked this side to stop sending.
    pub(crate) fn on_stop_sending_received(&mut self, shared: &mut Shared, error: u32) {
        let stats = shared.take_send_stream_stats(self.id);
        shared.client_on_received_stop_sending(self.id, error, stats);
        self.outgoing = None;
        self.readable = None;
        self.outgoing_pending.clear();
        self.may_dispose_later(shared);
    }

    /// `OnWriteSideInDataRecvdState()`: every byte this side sent was
    /// acknowledged.
    pub(crate) fn on_write_side_in_data_recvd_state(&mut self, shared: &mut Shared) {
        let stats = shared.take_send_stream_stats(self.id);
        shared.client_on_outgoing_stream_closed(self.id, stats);
        self.outgoing = None;
        self.readable = None;
        self.outgoing_pending.clear();
        self.may_dispose_later(shared);
    }

    /// The QUIC stream object went away. This is `~StreamVisitor()`.
    pub(crate) fn on_quic_stream_destroyed(&mut self, shared: &mut Shared) {
        if self.incoming.is_some() {
            let bytes_received = self.finalize_receive_stats();
            self.writable = None;
            self.incoming_pending.clear();
            self.incoming_fin_pending = false;
            shared.client_on_incoming_stream_closed(self.id, false, bytes_received);
        }
        if self.outgoing.is_some() {
            let stats = shared.take_send_stream_stats(self.id);
            shared.client_on_outgoing_stream_stats_finalized(self.id, stats);
            self.readable = None;
            self.outgoing_pending.clear();
            self.outgoing = None;
        }
        self.may_dispose_later(shared);
    }

    /// `MayDisposeLater()`: asks the session to drop the stream once neither
    /// side is left.
    pub(crate) fn may_dispose_later(&self, shared: &mut Shared) {
        if self.outgoing.is_some() || self.incoming.is_some() {
            return;
        }
        shared.post(PostedTask::Dispose(self.id));
    }
}

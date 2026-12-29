// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/bidirectional_stream.{h,cc}`.
//!
//! The C++ constructor and destructor post `CreateStreams` and `DestroyStreams`
//! to the sequence and wait for them. This port has one thread, so the streams
//! are made and dropped directly, after the same calls on the queue.

use chrome_services_s1::sharing::nearby::platform::Exception;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::Medium;

use super::input_stream_impl::InputStreamImpl;
use super::output_stream_impl::OutputStreamImpl;

/// `nearby::chrome::BidirectionalStream`.
pub struct BidirectionalStream {
    /// `medium_`: the input and output streams are made for this medium.
    _medium: Medium,
    /// `task_runner_`: the sequence, as a task queue.
    task_queue: TaskQueue,
    /// `input_stream_`.
    input_stream: InputStreamImpl,
    /// `output_stream_`.
    output_stream: OutputStreamImpl,
}

impl BidirectionalStream {
    /// `BidirectionalStream(medium, task_runner, receive_stream, send_stream)`.
    pub fn new(
        medium: Medium,
        task_queue: TaskQueue,
        receive_stream: DataPipeConsumer,
        send_stream: DataPipeProducer,
        histograms: Histograms,
    ) -> Self {
        let input_stream = InputStreamImpl::new(
            medium,
            task_queue.clone(),
            receive_stream,
            histograms.clone(),
        );
        let output_stream =
            OutputStreamImpl::new(medium, task_queue.clone(), send_stream, histograms);
        Self {
            _medium: medium,
            task_queue,
            input_stream,
            output_stream,
        }
    }

    /// `GetInputStream()`.
    pub fn get_input_stream(&self) -> &InputStreamImpl {
        &self.input_stream
    }

    /// `GetOutputStream()`.
    pub fn get_output_stream(&self) -> &OutputStreamImpl {
        &self.output_stream
    }

    /// `Close()`. Returns the first failure of the two streams, or success.
    pub fn close(&self) -> Exception {
        let input_exception = self.input_stream.close();
        let output_exception = self.output_stream.close();
        if input_exception == Exception::Success && output_exception == Exception::Success {
            return Exception::Success;
        }
        if input_exception != Exception::Success {
            return input_exception;
        }
        output_exception
    }

    /// `input_stream_for_testing()`.
    pub fn input_stream_for_testing(&self) -> &InputStreamImpl {
        &self.input_stream
    }

    /// `output_stream_for_testing()`.
    pub fn output_stream_for_testing(&self) -> &OutputStreamImpl {
        &self.output_stream
    }
}

impl Drop for BidirectionalStream {
    fn drop(&mut self) {
        // Close both streams and wait for the reads and writes in flight to
        // return. The streams are dropped after this, as `DestroyStreams` does.
        self.close();
        self.input_stream.wait_for_in_flight_reads();
        self.output_stream.wait_for_in_flight_writes();
        self.task_queue.run_until_idle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_mojom::bindings::data_pipe;

    #[test]
    fn read_and_write() {
        let (receive_producer, receive_consumer) = data_pipe(64);
        let (send_producer, send_consumer) = data_pipe(64);
        let stream = BidirectionalStream::new(
            Medium::kBluetooth,
            TaskQueue::default(),
            receive_consumer,
            send_producer,
            Histograms::default(),
        );
        let received = b"ReceivedMessage";
        assert_eq!(receive_producer.write(received), Ok(received.len()));
        assert_eq!(
            stream.get_input_stream().read(received.len() as i64),
            Ok(received.to_vec())
        );
        let sent = b"SentMessage".to_vec();
        assert_eq!(stream.get_output_stream().write(&sent), Exception::Success);
        assert_eq!(send_consumer.read(sent.len()), Ok(sent.clone()));
        // Can't read or write after the streams are closed.
        assert_eq!(receive_producer.write(received), Ok(received.len()));
        assert_eq!(stream.close(), Exception::Success);
        assert_eq!(
            stream.get_input_stream().read(received.len() as i64),
            Err(Exception::Io)
        );
        assert_eq!(stream.get_output_stream().write(&sent), Exception::Io);
        assert_eq!(stream.close(), Exception::Success);
    }
}

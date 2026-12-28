// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/serial/bluetooth_serial_port_impl_unittest.cc`,
//! with the same tests of `BluetoothSerialPortImplTest`.
//!
//! The C++ `RunLoop`s are [`Fixture::settle`] here, and the C++ watchers are
//! the armed watchers that `settle` runs once their pipes are ready.

use std::cell::Cell;
use std::rc::Rc;

use chromium_mojom::bindings::{self, DataPipeConsumer, DataPipeError, DataPipeProducer};
use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionOptions, SerialPortFlushMode,
};
use device_bluetooth_s1::bluetooth_socket::ErrorReason;
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};
use services_device_s1::bluetooth_utils::get_serial_port_profile_uuid;
use services_device_s4::serial_port_impl::DataPipeWriter;

use super::fakes::{
    client_pipe, create_port, CappedWriter, ConnectAction, Fixture, OpenedPort, ReceiveAction,
    SendAction, DEVICE_ADDRESS,
};
use super::{BluetoothSerialPortImpl, OpenParams};

/// The capacity of the data pipes of the tests, as in the C++ `CreateDataPipe`.
const CAPACITY_NUM_BYTES: usize = 64;

/// The data of the tests, as in the C++ `CreateTestData`.
fn create_test_data(size: usize) -> Vec<u8> {
    (0..size)
        .map(|i| u8::try_from(1 + (i % 127)).unwrap_or(0))
        .collect()
}

/// A data pipe of the test size.
fn pipe() -> (DataPipeProducer, DataPipeConsumer) {
    bindings::data_pipe(CAPACITY_NUM_BYTES)
}

/// Reads what the port writes into `consumer`, and returns it with whether the
/// producer has closed. It runs the port until it does nothing more, as the
/// C++ `ReadConsumerData` waits for the peer to close.
fn read_all(fixture: &Fixture, consumer: &DataPipeConsumer) -> (Vec<u8>, bool) {
    let mut data = Vec::new();
    loop {
        fixture.settle();
        match consumer.read(32) {
            Ok(chunk) => data.extend(chunk),
            Err(DataPipeError::ShouldWait) => return (data, false),
            Err(DataPipeError::Closed) => return (data, true),
        }
    }
}

/// Closes the client's end of the port, and checks that the port has released
/// its watcher, which the C++ tests wait for.
fn drop_port(fixture: &Fixture, port: OpenedPort) {
    let OpenedPort {
        remote,
        watcher,
        client: _client,
    } = port;
    drop(remote);
    fixture.settle();
    assert!(watcher.closed.get(), "the port released its watcher");
}

#[test]
fn open_failure() {
    let fixture = Fixture::new();
    *fixture.device.connect.borrow_mut() = ConnectAction::Fail("Error");

    let got_remote = Rc::new(Cell::new(None));
    let slot = got_remote.clone();
    let (client, _client_receiver) = client_pipe(&fixture);
    BluetoothSerialPortImpl::open(
        fixture.runtime.clone(),
        fixture.histograms.clone(),
        OpenParams {
            adapter: fixture.adapter.clone(),
            address: DEVICE_ADDRESS.to_owned(),
            service_class_id: get_serial_port_profile_uuid().clone(),
            options: SerialConnectionOptions::default(),
            client: Some(client),
            watcher: None,
        },
        Box::new(move |remote| slot.set(Some(remote.is_some()))),
    );
    fixture.settle();

    assert_eq!(got_remote.get(), Some(false), "the open reports no remote");
    assert!(fixture.socket.receive_sizes.borrow().is_empty());
    assert_eq!(fixture.socket.disconnects.get(), 0);
    assert_eq!(fixture.open_socket_results(), vec![0]);
}

#[test]
fn start_writing_test() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    assert_eq!(producer.write(b"test"), Ok(4));

    port.remote.call(move |port| port.start_writing(consumer));
    fixture.settle();

    assert_eq!(*fixture.socket.sent.borrow(), vec![(b"test".to_vec(), 4)]);
    drop_port(&fixture, port);
    assert_eq!(fixture.socket.disconnects.get(), 1);
}

#[test]
fn start_reading_test() {
    let fixture = Fixture::new();
    fixture.socket.receive_script.borrow_mut().extend([
        ReceiveAction::Data(b"test".to_vec()),
        ReceiveAction::Fail(ErrorReason::SystemError),
    ]);
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    port.remote.call(move |port| port.start_reading(producer));
    fixture.settle();

    let (data, closed) = read_all(&fixture, &consumer);
    assert_eq!(data, b"test");
    assert!(closed);
    drop_port(&fixture, port);
    assert_eq!(fixture.socket.disconnects.get(), 1);
}

#[test]
fn start_reading_large_buffer_test() {
    let fixture = Fixture::new();
    // The socket answers with twice the capacity of the pipe.
    let test_data = create_test_data(2 * CAPACITY_NUM_BYTES);
    fixture.socket.receive_script.borrow_mut().extend([
        ReceiveAction::Data(test_data.clone()),
        ReceiveAction::Fail(ErrorReason::SystemError),
    ]);
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    port.remote.call(move |port| port.start_reading(producer));
    fixture.settle();

    let (data, closed) = read_all(&fixture, &consumer);
    assert!(closed);
    assert_eq!(data.len(), test_data.len());
    assert_eq!(data, test_data);
    drop_port(&fixture, port);
    assert_eq!(fixture.socket.disconnects.get(), 1);
}

#[test]
fn flush_write() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    port.remote.call(move |port| port.start_writing(consumer));
    fixture.settle();
    assert!(fixture.socket.sent.borrow().is_empty());

    // Flushing the transmit side closes the data pipe.
    let flushed = Rc::new(Cell::new(false));
    let flag = flushed.clone();
    port.remote.call(move |port| {
        port.flush(
            SerialPortFlushMode::kTransmit,
            Box::new(move || flag.set(true)),
        );
    });
    fixture.settle();

    assert!(producer.peer_closed());
    assert!(flushed.get());
    assert!(fixture.socket.sent.borrow().is_empty());
    drop_port(&fixture, port);
}

#[test]
fn flush_write_with_data_in_pipe() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    assert_eq!(producer.write(b"test"), Ok(4));

    // The send stays in flight: the test never completes it.
    port.remote.call(move |port| port.start_writing(consumer));
    fixture.settle();
    assert_eq!(*fixture.socket.sent.borrow(), vec![(b"test".to_vec(), 4)]);

    let flushed = Rc::new(Cell::new(false));
    let flag = flushed.clone();
    port.remote.call(move |port| {
        port.flush(
            SerialPortFlushMode::kTransmit,
            Box::new(move || flag.set(true)),
        );
    });
    fixture.settle();

    assert!(producer.peer_closed());
    assert!(flushed.get());
    drop_port(&fixture, port);
}

#[test]
fn flush_write_and_write_new_pipe() {
    let fixture = Fixture::new();
    // The first send is held. The second one completes at once.
    fixture
        .socket
        .send_script
        .borrow_mut()
        .extend([SendAction::Hold, SendAction::Complete]);
    let port = create_port(&fixture);

    let write_data = create_test_data(CAPACITY_NUM_BYTES);
    let pre_flush_data = write_data[..CAPACITY_NUM_BYTES / 2].to_vec();
    let post_flush_data = write_data[CAPACITY_NUM_BYTES / 2..].to_vec();

    // Start writing, so that the first send is in flight, and flush.
    let (pre_producer, pre_consumer) = pipe();
    assert_eq!(
        pre_producer.write(&pre_flush_data),
        Ok(pre_flush_data.len())
    );
    port.remote
        .call(move |port| port.start_writing(pre_consumer));
    fixture.settle();
    let pre_flush_send = fixture.socket.take_held_send();
    assert_eq!(
        fixture.socket.sent.borrow().last(),
        Some(&(pre_flush_data.clone(), pre_flush_data.len() as i32))
    );

    port.remote.call(|port| {
        port.flush(SerialPortFlushMode::kTransmit, Box::new(|| {}));
    });
    fixture.settle();
    assert!(pre_producer.peer_closed());

    // Start writing a second time after flushing.
    let (post_producer, post_consumer) = pipe();
    assert_eq!(
        post_producer.write(&post_flush_data),
        Ok(post_flush_data.len())
    );
    port.remote
        .call(move |port| port.start_writing(post_consumer));
    fixture.settle();
    // The second write waits for the first send, which is still in flight.
    assert_eq!(fixture.socket.sent.borrow().len(), 1);

    // The in-flight send of before the flush completes. The second send starts
    // then, with the data written after the flush.
    (pre_flush_send.success)(pre_flush_data.len() as i32);
    fixture.settle();

    assert_eq!(
        *fixture.socket.sent.borrow(),
        vec![
            (pre_flush_data.clone(), pre_flush_data.len() as i32),
            (post_flush_data.clone(), post_flush_data.len() as i32),
        ]
    );
    drop_port(&fixture, port);
}

#[test]
fn flush_read() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    port.remote.call(move |port| port.start_reading(producer));
    fixture.settle();
    assert!(fixture.socket.has_held_receive());

    // Flushing the receive side closes the data pipe.
    let flushed = Rc::new(Cell::new(false));
    let flag = flushed.clone();
    port.remote.call(move |port| {
        port.flush(
            SerialPortFlushMode::kReceive,
            Box::new(move || flag.set(true)),
        );
    });
    fixture.settle();
    assert!(consumer.peer_closed());
    assert!(flushed.get());

    // A receive that completes after the flush is discarded.
    let discarded: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(b"discarded".to_vec()));
    let held = fixture.socket.take_held_receive();
    (held.success)(
        i32::try_from(discarded.span().len()).unwrap_or(0),
        discarded,
    );
    fixture.settle();

    // Reading again on a new pipe gets only the data received after it.
    let test_data = create_test_data(4);
    fixture.socket.receive_script.borrow_mut().extend([
        ReceiveAction::Data(test_data.clone()),
        ReceiveAction::Fail(ErrorReason::SystemError),
    ]);
    let (new_producer, new_consumer) = pipe();
    port.remote
        .call(move |port| port.start_reading(new_producer));
    fixture.settle();

    let (data, _) = read_all(&fixture, &new_consumer);
    assert_eq!(data, test_data);
    drop_port(&fixture, port);
}

#[test]
fn flush_read_and_read_new_pipe() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    // The first read is in flight when the pipe is flushed.
    let (pre_producer, pre_consumer) = pipe();
    port.remote
        .call(move |port| port.start_reading(pre_producer));
    fixture.settle();
    port.remote.call(|port| {
        port.flush(SerialPortFlushMode::kReceive, Box::new(|| {}));
    });
    fixture.settle();
    assert!(pre_consumer.peer_closed());
    assert!(fixture.socket.has_held_receive());

    // The second half of the data is received on a new pipe. The first half
    // completes the first read, after the new pipe has started.
    let write_data = create_test_data(CAPACITY_NUM_BYTES - 1);
    let midpoint = (CAPACITY_NUM_BYTES - 1) / 2;
    let pre_flush_data = write_data[..midpoint].to_vec();
    let post_flush_data = write_data[midpoint..].to_vec();
    fixture.socket.receive_script.borrow_mut().extend([
        ReceiveAction::Data(post_flush_data.clone()),
        ReceiveAction::Fail(ErrorReason::SystemError),
    ]);

    let (post_producer, post_consumer) = pipe();
    port.remote
        .call(move |port| port.start_reading(post_producer));
    fixture.settle();

    let pre_flush_receive = fixture.socket.take_held_receive();
    let pre_flush_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(pre_flush_data.clone()));
    (pre_flush_receive.success)(
        i32::try_from(pre_flush_data.len()).unwrap_or(0),
        pre_flush_buffer,
    );
    fixture.settle();

    // The consumer gets the first half, and then the second, in order.
    let (data, closed) = read_all(&fixture, &post_consumer);
    assert_eq!(data, write_data);
    assert!(closed);
    drop_port(&fixture, port);
}

#[test]
fn drain() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    let (producer, consumer) = pipe();
    port.remote.call(move |port| port.start_writing(consumer));
    fixture.settle();

    // The producer closes, and the drain completes once the pipe is closed.
    drop(producer);
    let drained = Rc::new(Cell::new(false));
    let flag = drained.clone();
    port.remote.call(move |port| {
        port.drain(Box::new(move || flag.set(true)));
    });
    fixture.settle();
    assert!(drained.get());
    drop_port(&fixture, port);
}

#[test]
fn close() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    let _pipe = pipe();
    let closed = Rc::new(Cell::new(false));
    let flag = closed.clone();
    port.remote.call(move |port| {
        port.close(false, Box::new(move || flag.set(true)));
    });
    fixture.settle();

    assert!(closed.get());
    assert_eq!(fixture.socket.disconnects.get(), 1);
    // The port released itself when the socket disconnected.
    assert!(port.watcher.closed.get());
    drop_port(&fixture, port);
}

#[test]
fn close_consumer_while_read_pending() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    // The receive of the first pipe stays in flight, and its consumer closes.
    let (producer1, consumer1) = pipe();
    port.remote.call(move |port| port.start_reading(producer1));
    fixture.settle();
    let held = fixture.socket.take_held_receive();
    drop(consumer1);

    // The bytes that arrive now are discarded, not kept for the next pipe.
    let discarded: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(b"discarded".to_vec()));
    (held.success)(
        i32::try_from(discarded.span().len()).unwrap_or(0),
        discarded,
    );
    fixture.settle();

    // Start reading on a new pipe, and only the new data arrives.
    fixture.socket.receive_script.borrow_mut().extend([
        ReceiveAction::Data(b"test".to_vec()),
        ReceiveAction::Fail(ErrorReason::SystemError),
    ]);
    let (producer2, consumer2) = pipe();
    port.remote.call(move |port| port.start_reading(producer2));
    fixture.settle();

    let (data, _) = read_all(&fixture, &consumer2);
    assert_eq!(data, b"test");
    drop_port(&fixture, port);
    assert_eq!(fixture.socket.disconnects.get(), 1);
}

#[test]
fn flush_write_while_pipe_empty_and_write_new_pipe() {
    let fixture = Fixture::new();
    let port = create_port(&fixture);

    // Start writing on an empty pipe, and flush while the producer is open.
    let (producer1, consumer1) = pipe();
    port.remote.call(move |port| port.start_writing(consumer1));
    fixture.settle();
    assert!(fixture.socket.sent.borrow().is_empty());
    port.remote.call(|port| {
        port.flush(SerialPortFlushMode::kTransmit, Box::new(|| {}));
    });
    fixture.settle();

    // Start writing on a new pipe that already holds data. Both sends are held.
    let (producer2, consumer2) = pipe();
    assert_eq!(producer2.write(b"test"), Ok(4));
    port.remote.call(move |port| port.start_writing(consumer2));
    fixture.settle();
    let first_send = fixture.socket.take_held_send();
    assert_eq!(
        fixture.socket.sent.borrow().last(),
        Some(&(b"test".to_vec(), 4))
    );

    (first_send.success)(4);
    fixture.settle();
    // The new pipe is still open and usable for more writes.
    assert!(!producer2.peer_closed());
    assert_eq!(producer2.write(b"test"), Ok(4));
    fixture.settle();

    let second_send = fixture.socket.take_held_send();
    assert_eq!(
        fixture.socket.sent.borrow().last(),
        Some(&(b"test".to_vec(), 4))
    );
    (second_send.success)(4);
    fixture.settle();
    drop(producer1);
    drop_port(&fixture, port);
    assert_eq!(fixture.socket.disconnects.get(), 1);
}

#[test]
fn flush_read_while_pipe_full_and_read_new_pipe() {
    // The output pipe takes CAPACITY_NUM_BYTES bytes, and then it is full.
    super::OUTPUT_WRITER_HOOK.with(|hook| {
        *hook.borrow_mut() = Some(Rc::new(|producer| {
            Rc::new(CappedWriter::new(producer, CAPACITY_NUM_BYTES)) as Rc<dyn DataPipeWriter>
        }));
    });
    let fixture = Fixture::new();
    let fill_data = create_test_data(CAPACITY_NUM_BYTES);
    fixture
        .socket
        .receive_script
        .borrow_mut()
        .push_back(ReceiveAction::Data(fill_data.clone()));
    let port = create_port(&fixture);

    // The first receive fills the pipe, and no second receive starts while the
    // pipe is full.
    let (producer1, consumer1) = pipe();
    port.remote.call(move |port| port.start_reading(producer1));
    fixture.settle();
    assert_eq!(fixture.socket.receive_sizes.borrow().len(), 1);
    assert_eq!(consumer1.read(CAPACITY_NUM_BYTES).ok(), Some(fill_data));

    // Flushing the receive side closes the first pipe.
    port.remote.call(|port| {
        port.flush(SerialPortFlushMode::kReceive, Box::new(|| {}));
    });
    fixture.settle();
    assert!(consumer1.peer_closed());

    // A new pipe gets the data of a receive that holds, and then the error of
    // the next receive.
    fixture.socket.receive_script.borrow_mut().extend([
        ReceiveAction::Hold,
        ReceiveAction::Fail(ErrorReason::SystemError),
    ]);
    let second_data = create_test_data(16);
    let (producer2, consumer2) = pipe();
    port.remote.call(move |port| port.start_reading(producer2));
    fixture.settle();
    let held = fixture.socket.take_held_receive();
    let second_buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(second_data.clone()));
    (held.success)(i32::try_from(second_data.len()).unwrap_or(0), second_buffer);
    fixture.settle();

    let (data, closed) = read_all(&fixture, &consumer2);
    assert_eq!(data, second_data);
    assert!(closed);
    drop_port(&fixture, port);
    assert_eq!(fixture.socket.disconnects.get(), 1);
    super::OUTPUT_WRITER_HOOK.with(|hook| *hook.borrow_mut() = None);
}

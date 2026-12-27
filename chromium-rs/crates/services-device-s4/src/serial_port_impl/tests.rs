// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/serial/serial_port_impl_unittest.cc`, with the
//! same ten tests of `SerialPortImplTest`.
//!
//! The C++ `FlushForTesting` is `run_until_idle` here. The C++ watchers that
//! wait for a signal are [`FakeWatcher::fire`], which the test calls with the
//! result that the mojo watcher would have passed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_mojom::bindings::data_pipe;
use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionOptions, SerialHostControlSignals, SerialPortControlSignals,
    SerialPortFlushMode,
};

use super::fakes::{create_port, Fixture, OpenedPort};
use super::MojoResult;

/// The capacity of the data pipes of the tests, as in the C++ `CreateDataPipe`.
const PIPE_CAPACITY: usize = 64;

#[test]
fn watcher_closed_when_port_closed() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());

    // To start with both the serial port connection and the connection watcher
    // connection should remain open.
    fixture.run();
    assert!(port.remote.is_connected());
    assert!(!port.watcher.closed.get());

    // When the serial port connection is closed the watcher connection should be
    // closed.
    let OpenedPort { remote, watcher } = port;
    drop(remote);
    fixture.run();
    assert!(watcher.closed.get());
}

#[test]
fn port_closed_when_watcher_closed() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());

    // To start with both the serial port connection and the connection watcher
    // connection should remain open.
    fixture.run();
    assert!(port.remote.is_connected());
    assert!(!port.watcher.closed.get());

    // When the watcher connection is closed, for safety, the serial port
    // connection should also be closed.
    let OpenedPort { remote, watcher } = port;
    drop(watcher);
    fixture.run();
    assert!(!remote.is_connected());
}

#[test]
fn flush_read() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());

    let (producer, consumer) = data_pipe(PIPE_CAPACITY);
    port.remote
        .call(move |serial_port| serial_port.start_reading(producer));
    fixture.run();

    // The output pipe is writable, so the port reads from the serial port into
    // it. The read stays pending, since the fake does not complete it.
    let output_watcher = fixture.runtime.watcher(1);
    output_watcher.fire(MojoResult::Ok);

    // Calling Flush(kReceive) should cause the data pipe to close.
    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    port.remote.call(move |serial_port| {
        serial_port.flush(
            SerialPortFlushMode::kReceive,
            Box::new(move || flag.set(true)),
        );
    });
    fixture.run();
    assert!(done.get());
    assert!(consumer.peer_closed());
}

#[test]
fn open_failure() {
    let fixture = Fixture::new();
    fixture.os.fail_open.set(true);
    let watcher = fixture.watcher_pipe();

    let opened: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
    let slot = opened.clone();
    super::SerialPortImpl::open(
        fixture.runtime.clone(),
        fixture.handler(),
        SerialConnectionOptions::default(),
        None,
        watcher.remote,
        Box::new(move |remote| {
            *slot.borrow_mut() = Some(remote.is_some());
        }),
    );
    fixture.run();

    // The port did not open, so the callback gets the invalid remote.
    assert_eq!(*opened.borrow(), Some(false));
}

#[test]
fn get_control_signals_failure() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());
    fixture.platform.fail_get_control_signals.set(true);

    let signals: Rc<RefCell<Option<Option<SerialPortControlSignals>>>> =
        Rc::new(RefCell::new(None));
    let slot = signals.clone();
    port.remote.call(move |serial_port| {
        serial_port.get_control_signals(Box::new(move |signals| {
            *slot.borrow_mut() = Some(signals);
        }));
    });
    fixture.run();

    assert_eq!(*signals.borrow(), Some(None));
}

#[test]
fn set_control_signals_failure() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());
    fixture.platform.fail_set_control_signals.set(true);

    let success: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
    let slot = success.clone();
    let signals = SerialHostControlSignals {
        has_dtr: true,
        dtr: true,
        ..SerialHostControlSignals::default()
    };
    port.remote.call(move |serial_port| {
        serial_port.set_control_signals(
            signals,
            Box::new(move |success| {
                *slot.borrow_mut() = Some(success);
            }),
        );
    });
    fixture.run();

    assert_eq!(*success.borrow(), Some(false));
}

#[test]
fn flush_write() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());

    let (producer, consumer) = data_pipe(PIPE_CAPACITY);
    port.remote
        .call(move |serial_port| serial_port.start_writing(consumer));
    fixture.run();

    // Calling Flush(kTransmit) should cause the data pipe to close.
    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    port.remote.call(move |serial_port| {
        serial_port.flush(
            SerialPortFlushMode::kTransmit,
            Box::new(move || flag.set(true)),
        );
    });
    fixture.run();
    assert!(done.get());
    assert!(producer.peer_closed());
    // The watcher let go of the input pipe, as `Cancel` does.
    assert!(!fixture.runtime.watcher(0).holds_target());
}

#[test]
fn drain() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());

    let (producer, consumer) = data_pipe(PIPE_CAPACITY);
    port.remote
        .call(move |serial_port| serial_port.start_writing(consumer));
    fixture.run();

    // Drain() will wait for the data pipe to close before replying.
    drop(producer);

    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    port.remote.call(move |serial_port| {
        serial_port.drain(Box::new(move || flag.set(true)));
    });
    fixture.run();
    assert!(!done.get());

    // The input pipe reports that its producer is gone. The port then closes
    // the pipe, and the drain replies.
    fixture
        .runtime
        .watcher(0)
        .fire(MojoResult::FailedPrecondition);
    fixture.run();
    assert!(done.get());
}

#[test]
fn close() {
    let fixture = Fixture::new();
    let port = create_port(&fixture, fixture.handler());

    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    port.remote.call(move |serial_port| {
        serial_port.close(true, Box::new(move || flag.set(true)));
    });
    fixture.run();

    assert!(done.get());
    // The handler closed the file of the port.
    assert_eq!(fixture.os.closed_files.get(), 1);
}

/// The C++ test checks that the handler, which the port keeps, is destroyed on
/// a pooled worker when the port closes. The handler here is reference counted
/// and not `Send`, so it cannot run on a pool worker. This test checks the same
/// result on the test thread: the handler is released when the port closes,
/// and the file it held is handed to the operating system to close.
#[test]
fn handler_destroyed_on_thread_pool_worker() {
    let fixture = Fixture::new();
    let io_handler = fixture.handler();
    let handler_weak = Rc::downgrade(&io_handler);
    let port = create_port(&fixture, io_handler);

    // The port holds the only reference to the handler.
    assert!(handler_weak.upgrade().is_some());

    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    port.remote.call(move |serial_port| {
        serial_port.close(false, Box::new(move || flag.set(true)));
    });
    fixture.run();

    assert!(done.get());
    assert!(handler_weak.upgrade().is_none());
    assert_eq!(fixture.os.closed_files.get(), 1);
}

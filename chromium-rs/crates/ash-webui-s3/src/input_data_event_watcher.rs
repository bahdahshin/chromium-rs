// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/backend/input/input_data_event_watcher.{h,cc}`:
//! reads the `input_event` records of one evdev device and hands each one to an
//! [`EventProcessor`].
//!
//! The C++ class is a base class: `ProcessEvent` is virtual, and the file
//! descriptor is watched on the UI message loop. Here the processor is a type
//! parameter, and the file descriptor and its watch are an [`EvdevFd`] that the
//! caller supplies, along with the [`EvdevEnvironment`] that opens devices and
//! logs errors. The evdev file is opened by the environment, not by this crate.
//!
//! The constants of `<linux/input-event-codes.h>` used by this crate are in
//! [`codes`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `struct input_event`, without its timestamp. The timestamp is not used by
/// the watchers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputEvent {
    /// `type`: an `EV_*` code.
    pub event_type: u16,
    /// `code`: depends on `event_type`.
    pub code: u16,
    pub value: i32,
}

/// The codes of `<linux/input-event-codes.h>` that the watchers use.
///
/// The header is not in the Chromium source tree. The values were compared
/// with `linux/input-event-codes.h` of the Linux 6.12 kernel headers.
pub mod codes {
    pub const EV_SYN: u16 = 0x00;
    pub const EV_KEY: u16 = 0x01;
    pub const EV_MSC: u16 = 0x04;
    pub const EV_LED: u16 = 0x11;
    pub const EV_REP: u16 = 0x14;

    pub const SYN_REPORT: u16 = 0;

    pub const MSC_SCAN: u16 = 4;

    pub const KEY_RESERVED: u16 = 0;
    pub const KEY_A: u16 = 30;
    pub const KEY_LEFTALT: u16 = 56;
    pub const KEY_LEFTMETA: u16 = 125;

    pub const LED_NUML: u16 = 0x00;
    pub const LED_CAPSL: u16 = 0x01;
    pub const LED_SCROLLL: u16 = 0x02;

    pub const REP_DELAY: u16 = 0x00;
    pub const REP_PERIOD: u16 = 0x01;
}

/// Why a `read` of an evdev file gave no event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// `EINTR`: the read was interrupted. Wait for the next readable event.
    Interrupted,
    /// `EAGAIN`: nothing is left to read. Wait for the next readable event.
    WouldBlock,
    /// `ENODEV`: the device went away. Not logged.
    NoDevice,
    /// Any other failure. The watcher logs it and stops watching.
    Failed,
}

/// The file descriptor of one evdev device, and the watch on it that the UI
/// message loop does in C++ (`FdWatchController`). Dropping it closes the
/// device, as `base::ScopedFD` does.
pub trait EvdevFd {
    /// `read(fd, &input, sizeof(input))` for one `input_event`. A read that
    /// returns fewer bytes is an error.
    fn read_event(&self) -> Result<InputEvent, ReadError>;

    /// `WatchFileDescriptor(fd, true, WATCH_READ, ...)`: calls `on_readable`
    /// each time the device can be read, until [`EvdevFd::stop_watching`].
    fn start_watching(&self, on_readable: Rc<dyn Fn()>);

    /// `StopWatchingFileDescriptor`.
    fn stop_watching(&self);
}

/// What the watchers need from the system: opening evdev devices and logging.
pub trait EvdevEnvironment {
    /// Opens `path` with `O_NONBLOCK | O_RDWR`. Returns `None` when the open
    /// fails, after the caller has logged the failure.
    fn open_device(&self, path: &str) -> Option<Box<dyn EvdevFd>>;

    /// Logs an error, as `PLOG(ERROR)` does.
    fn log_error(&self, message: &str);
}

/// Receives the events of one device, as `ProcessEvent` does in C++.
pub trait EventProcessor {
    fn process_event(&mut self, event: &InputEvent);
}

/// The path of the device node of `evdev_id`.
pub fn evdev_path(evdev_id: u32) -> String {
    format!("/dev/input/event{evdev_id}")
}

/// `InputDataEventWatcher` with the processor `P`.
pub struct InputDataEventWatcher<P: EventProcessor + 'static> {
    /// `/dev/input/event{evdev_id}`.
    pub(crate) path: String,
    /// The device, or `None` when it could not be opened. Starting a watcher
    /// without a device does nothing.
    fd: Option<Box<dyn EvdevFd>>,
    environment: Rc<dyn EvdevEnvironment>,
    pub(crate) processor: RefCell<P>,
}

impl<P: EventProcessor + 'static> InputDataEventWatcher<P> {
    /// Constructor for unittests: the device is already open as `fd`. `path` is
    /// only used in the logs.
    pub fn new_with_fd(
        path: &str,
        fd: Box<dyn EvdevFd>,
        environment: Rc<dyn EvdevEnvironment>,
        processor: P,
    ) -> Rc<Self> {
        Rc::new(Self {
            path: path.to_string(),
            fd: Some(fd),
            environment,
            processor: RefCell::new(processor),
        })
    }

    /// Opens `/dev/input/event{evdev_id}`. The watcher is not started: call
    /// [`InputDataEventWatcher::start`].
    pub fn new(evdev_id: u32, environment: Rc<dyn EvdevEnvironment>, processor: P) -> Rc<Self> {
        let path = evdev_path(evdev_id);
        let fd = environment.open_device(&path);
        if fd.is_none() {
            environment.log_error(&format!(
                "Unable to open event device {evdev_id}, not forwarding events for input \
                 diagnostics."
            ));
        }
        Rc::new(Self {
            path,
            fd,
            environment,
            processor: RefCell::new(processor),
        })
    }

    /// `Start`: starts watching the device.
    pub fn start(self: &Rc<Self>) {
        // `DoStart`. Without a device there is nothing to watch.
        if let Some(fd) = &self.fd {
            let weak: Weak<Self> = Rc::downgrade(self);
            fd.start_watching(Rc::new(move || {
                if let Some(watcher) = weak.upgrade() {
                    watcher.on_file_can_read_without_blocking();
                }
            }));
        }
    }

    /// `Stop`: stops watching the device.
    pub fn stop(&self) {
        // `DoStop`.
        if let Some(fd) = &self.fd {
            fd.stop_watching();
        }
    }

    /// `ProcessEvent`: passes one event to the processor.
    pub fn process_event(&self, event: &InputEvent) {
        self.processor.borrow_mut().process_event(event);
    }

    /// `OnFileCanReadWithoutBlocking`: reads events until the device has no
    /// more, then returns.
    pub fn on_file_can_read_without_blocking(&self) {
        let Some(fd) = &self.fd else {
            return;
        };
        loop {
            match fd.read_event() {
                Ok(event) => self.process_event(&event),
                // Recoverable failure: wait for the next readable event.
                Err(ReadError::Interrupted | ReadError::WouldBlock) => return,
                Err(error) => {
                    // Not recoverable: stop watching the device.
                    if error != ReadError::NoDevice {
                        self.environment
                            .log_error(&format!("error reading device {}", self.path));
                    }
                    self.stop();
                    return;
                }
            }
        }
    }

    /// `OnFileCanWriteWithoutBlocking`: the watcher never writes, so nothing
    /// happens.
    pub fn on_file_can_write_without_blocking(&self) {}
}

impl<P: EventProcessor + 'static> Drop for InputDataEventWatcher<P> {
    fn drop(&mut self) {
        // `~InputDataEventWatcher`: stops watching before the device is closed.
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    use super::codes::*;
    use super::*;

    const FAKE_EVDEV_ID: u32 = 999;
    const FAKE_EVDEV_PATH: &str = "/dev/input/event999";

    // Sample of events that an InputDataEventWatcher might process.
    const FAKE_KEY_CAPL_PRESS_AND_RELEASE: [InputEvent; 14] = [
        // Begin press on "left alt".
        InputEvent {
            event_type: EV_MSC,
            code: MSC_SCAN,
            value: 0x0,
        },
        InputEvent {
            event_type: EV_KEY,
            code: KEY_LEFTALT,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 1,
        },
        // Begin press on "left meta".
        InputEvent {
            event_type: EV_MSC,
            code: MSC_SCAN,
            value: 0x38,
        },
        InputEvent {
            event_type: EV_KEY,
            code: KEY_LEFTMETA,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 1,
        },
        // Release press on "left meta".
        InputEvent {
            event_type: EV_MSC,
            code: MSC_SCAN,
            value: 0xdb,
        },
        InputEvent {
            event_type: EV_KEY,
            code: KEY_LEFTMETA,
            value: 0,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 1,
        },
        // Release press on "left alt".
        InputEvent {
            event_type: EV_MSC,
            code: MSC_SCAN,
            value: 0x38,
        },
        InputEvent {
            event_type: EV_KEY,
            code: KEY_LEFTALT,
            value: 0,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 1,
        },
        // Enable LED.
        InputEvent {
            event_type: EV_LED,
            code: LED_CAPSL,
            value: 1,
        },
        InputEvent {
            event_type: EV_SYN,
            code: SYN_REPORT,
            value: 1,
        },
    ];

    /// Stands in for the pipe of the C++ test: events are written to it, and
    /// `fire_readable` plays the role of the UI message loop.
    #[derive(Default)]
    struct FakePipe {
        queue: RefCell<VecDeque<InputEvent>>,
        on_readable: RefCell<Option<Rc<dyn Fn()>>>,
    }

    impl FakePipe {
        /// Writes one event to the pipe.
        fn write(&self, event: InputEvent) {
            self.queue.borrow_mut().push_back(event);
        }

        /// Tells the watcher that the pipe can be read.
        fn fire_readable(&self) {
            let callback = self.on_readable.borrow().clone();
            if let Some(callback) = callback {
                callback();
            }
        }
    }

    struct FakeFd(Rc<FakePipe>);

    impl EvdevFd for FakeFd {
        fn read_event(&self) -> Result<InputEvent, ReadError> {
            // A non-blocking pipe with nothing to read gives EAGAIN.
            self.0
                .queue
                .borrow_mut()
                .pop_front()
                .ok_or(ReadError::WouldBlock)
        }

        fn start_watching(&self, on_readable: Rc<dyn Fn()>) {
            *self.0.on_readable.borrow_mut() = Some(on_readable);
        }

        fn stop_watching(&self) {
            *self.0.on_readable.borrow_mut() = None;
        }
    }

    #[derive(Default)]
    struct FakeEnvironment {
        logs: RefCell<Vec<String>>,
        opened: Cell<u32>,
    }

    impl EvdevEnvironment for FakeEnvironment {
        fn open_device(&self, _path: &str) -> Option<Box<dyn EvdevFd>> {
            self.opened.set(self.opened.get() + 1);
            None
        }

        fn log_error(&self, message: &str) {
            self.logs.borrow_mut().push(message.to_string());
        }
    }

    /// Records the events that the watcher processes.
    struct RecordingProcessor {
        events: Rc<RefCell<Vec<InputEvent>>>,
    }

    impl EventProcessor for RecordingProcessor {
        fn process_event(&mut self, event: &InputEvent) {
            self.events.borrow_mut().push(*event);
        }
    }

    /// Check expected event data matches event "processed" by the processor.
    fn verify_input_event(
        events: &RefCell<Vec<InputEvent>>,
        expected: &InputEvent,
        call_index: usize,
    ) {
        assert_eq!(call_index + 1, events.borrow().len());
        let written_event = events.borrow()[call_index];
        assert_eq!(expected.event_type, written_event.event_type);
        assert_eq!(expected.code, written_event.code);
        assert_eq!(expected.value, written_event.value);
    }

    /// `ReadsInputEventsFromFd`: valid input events are read and each one
    /// triggers `ProcessEvent`.
    #[test]
    fn reads_input_events_from_fd() {
        let pipe = Rc::new(FakePipe::default());
        let environment: Rc<dyn EvdevEnvironment> = Rc::new(FakeEnvironment::default());
        let events = Rc::new(RefCell::new(Vec::new()));
        let watcher = InputDataEventWatcher::new_with_fd(
            FAKE_EVDEV_PATH,
            Box::new(FakeFd(pipe.clone())),
            environment,
            RecordingProcessor {
                events: events.clone(),
            },
        );

        watcher.start();
        for (write_count, event) in FAKE_KEY_CAPL_PRESS_AND_RELEASE.iter().enumerate() {
            // Wait for the read to trigger `ProcessEvent`.
            pipe.write(*event);
            pipe.fire_readable();
            // Ensure the expected event is passed to ProcessEvent.
            verify_input_event(&events, event, write_count);
        }
        watcher.stop();
    }

    /// A device that cannot be opened is not started, and its logs say so.
    #[test]
    fn device_that_cannot_be_opened_is_not_watched() {
        let environment = Rc::new(FakeEnvironment::default());
        let events = Rc::new(RefCell::new(Vec::new()));
        let watcher = InputDataEventWatcher::new(
            FAKE_EVDEV_ID,
            environment.clone(),
            RecordingProcessor {
                events: events.clone(),
            },
        );
        watcher.start();
        watcher.on_file_can_read_without_blocking();
        assert!(events.borrow().is_empty());
        assert_eq!(1, environment.opened.get());
        assert_eq!(1, environment.logs.borrow().len());
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/usb_context.h` and `.cc`.
//!
//! The C++ runs `libusb_handle_events` on a thread. libusb is not in the tree,
//! so the calls it makes are the `LibUsb` trait, which the caller supplies. A
//! `PlatformUsbContext` is the opaque value of a `libusb_context*`.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

/// `PlatformUsbContext`: an opaque handle for a `libusb_context*`.
pub type PlatformUsbContext = usize;

/// `LIBUSB_SUCCESS`.
pub const LIBUSB_SUCCESS: i32 = 0;

/// The libusb calls that `UsbContext` and the usb error conversion use.
pub trait LibUsb: Send + Sync {
    /// `libusb_strerror()` for an error code.
    fn strerror(&self, errcode: i32) -> String;

    /// `libusb_handle_events()`. It blocks until there are events or the
    /// handling is interrupted, and returns a libusb error code.
    fn handle_events(&self, context: PlatformUsbContext) -> i32;

    /// `libusb_interrupt_handle_event()`.
    fn interrupt_handle_event(&self, context: PlatformUsbContext);

    /// `libusb_exit()`.
    fn exit(&self, context: PlatformUsbContext);
}

/// `UsbContext::UsbEventHandler`: a thread that handles the libusb events of a
/// context until it is stopped.
struct UsbEventHandler {
    lib: Arc<dyn LibUsb>,
    context: PlatformUsbContext,
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl UsbEventHandler {
    fn start(lib: Arc<dyn LibUsb>, context: PlatformUsbContext) -> io::Result<Self> {
        let running = Arc::new(AtomicBool::new(true));
        let thread_lib = Arc::clone(&lib);
        let thread_running = Arc::clone(&running);
        let thread = thread::Builder::new()
            .name("UsbEventHandler".to_owned())
            .spawn(move || run(thread_lib.as_ref(), context, &thread_running))?;
        Ok(Self {
            lib,
            context,
            running,
            thread: Some(thread),
        })
    }

    /// `Stop()`: clears the running flag and interrupts the blocked event
    /// handling, so the thread can see the flag.
    fn stop(&self) {
        self.running.store(false, Ordering::Release);
        self.lib.interrupt_handle_event(self.context);
    }

    fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            // A panicked event thread has nothing left to clean up here.
            let _ = thread.join();
        }
    }
}

impl Drop for UsbEventHandler {
    /// `~UsbEventHandler()`: `libusb_exit()`. `UsbContext` joins the thread
    /// before this runs.
    fn drop(&mut self) {
        self.lib.exit(self.context);
    }
}

/// `UsbEventHandler::Run()`. Logging of failed event handling is not ported.
fn run(lib: &dyn LibUsb, context: PlatformUsbContext, running: &AtomicBool) {
    while running.load(Ordering::Acquire) {
        // The C++ only logs a failure here, and the loop goes on.
        let _result_code = lib.handle_events(context);
    }
}

/// `device::UsbContext`: owns a libusb context and the thread that handles its
/// events. Dropping it stops the thread, then exits the context.
pub struct UsbContext {
    context: PlatformUsbContext,
    event_handler: UsbEventHandler,
}

impl UsbContext {
    /// Takes ownership of `context`, and starts its event thread. If the thread
    /// cannot start, the error is returned and the context is not exited here.
    pub fn new(lib: Arc<dyn LibUsb>, context: PlatformUsbContext) -> io::Result<Arc<Self>> {
        let event_handler = UsbEventHandler::start(lib, context)?;
        Ok(Arc::new(Self {
            context,
            event_handler,
        }))
    }

    /// `context()`: the libusb context.
    pub fn context(&self) -> PlatformUsbContext {
        self.context
    }
}

impl Drop for UsbContext {
    /// `~UsbContext()`: stops the event thread and waits for it. The context is
    /// exited when the event handler is dropped afterwards.
    fn drop(&mut self) {
        self.event_handler.stop();
        self.event_handler.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    /// A libusb that waits briefly for events, and counts its calls.
    #[derive(Default)]
    struct FakeLibUsb {
        handled: AtomicUsize,
        exits: AtomicUsize,
        interrupts: AtomicUsize,
    }

    impl LibUsb for FakeLibUsb {
        fn strerror(&self, errcode: i32) -> String {
            format!("error {errcode}")
        }
        fn handle_events(&self, _context: PlatformUsbContext) -> i32 {
            thread::sleep(Duration::from_millis(1));
            self.handled.fetch_add(1, Ordering::Relaxed);
            LIBUSB_SUCCESS
        }
        fn interrupt_handle_event(&self, _context: PlatformUsbContext) {
            self.interrupts.fetch_add(1, Ordering::Relaxed);
        }
        fn exit(&self, _context: PlatformUsbContext) {
            self.exits.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn graceful_shutdown() {
        let lib = Arc::new(FakeLibUsb::default());
        let start = Instant::now();
        {
            let context = UsbContext::new(lib.clone(), 7);
            assert!(context.as_ref().is_ok_and(|context| context.context() == 7));
        }
        assert!(start.elapsed() <= Duration::from_secs(2));
        assert_eq!(lib.exits.load(Ordering::Relaxed), 1);
        assert_eq!(lib.interrupts.load(Ordering::Relaxed), 1);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/data_channel_manager.{h,cc}`.
//!
//! `P` is the message pipe type. The C++ class uses `MessagePipe`, which takes a
//! buffer type, so a pipe is usually `dyn MessagePipe<Buffer>`.

use std::rc::Rc;

/// Creates the handler of a new data channel. It gets the channel name and
/// the pipe. The C++ type is a `RepeatingCallback`, which is shared here.
pub type CreateHandlerCallback<P> = Rc<dyn Fn(&str, Box<P>)>;

/// Hands out incoming data channels to the handlers that match their names.
pub struct DataChannelManager<P: ?Sized> {
    constructors: Vec<(String, CreateHandlerCallback<P>)>,
    pending_data_channels: Vec<(String, Box<P>)>,
    is_registration_complete: bool,
}

impl<P: ?Sized> Default for DataChannelManager<P> {
    fn default() -> Self {
        Self {
            constructors: Vec::new(),
            pending_data_channels: Vec::new(),
            is_registration_complete: false,
        }
    }
}

impl<P: ?Sized> DataChannelManager<P> {
    /// Creates a manager with no handlers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a factory function to handle a new incoming data channel with a
    /// name matching `prefix`. Both `constructor` and `prefix` cannot be empty.
    /// Must be called before [`Self::on_registration_complete`] is called.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `prefix` is empty or the registration is complete.
    pub fn register_create_handler_callback(
        &mut self,
        prefix: &str,
        constructor: CreateHandlerCallback<P>,
    ) {
        debug_assert!(!prefix.is_empty());
        debug_assert!(!self.is_registration_complete);
        self.constructors.push((prefix.to_string(), constructor));
    }

    /// Handles all pending data channels and drops those without a matching
    /// handler. After this method is called, future incoming data channels without
    /// a matching handler are silently dropped. Must be called exactly once.
    ///
    /// # Panics
    ///
    /// Debug builds panic when it is called twice.
    pub fn on_registration_complete(&mut self) {
        debug_assert!(!self.is_registration_complete);
        self.is_registration_complete = true;
        let pending = std::mem::take(&mut self.pending_data_channels);
        for (name, pipe) in pending {
            self.on_incoming_data_channel(&name, pipe);
        }
    }

    /// Runs the registered callback that matches `name` to handle the new
    /// incoming data channel. If no matching handler is found, and
    /// [`Self::on_registration_complete`] has not been called, the data channel
    /// is held and handled later. Otherwise it is silently dropped.
    pub fn on_incoming_data_channel(&mut self, name: &str, pipe: Box<P>) {
        let matching = self
            .constructors
            .iter()
            .find(|(prefix, _)| name.starts_with(prefix.as_str()))
            .map(|(_, constructor)| constructor.clone());
        if let Some(constructor) = matching {
            constructor(name, pipe);
            return;
        }
        if !self.is_registration_complete {
            // The C++ logs that the handler will be tried again later.
            self.pending_data_channels.push((name.to_string(), pipe));
        }
        // Otherwise the C++ logs a warning and the pipe is dropped.
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// A pipe that is only identified by a number. The C++ tests use
    /// `FakeMessagePipe` and `NamedMessagePipeHandler`, which are not ported.
    #[derive(Debug, PartialEq, Eq)]
    struct FakePipe(u32);

    /// The names of the channels that a handler received, with the pipe number.
    type Log = Rc<RefCell<Vec<(String, u32)>>>;

    /// A handler that records the channel names and pipes that it receives.
    fn recording_handler(log: &Log) -> CreateHandlerCallback<FakePipe> {
        let log = log.clone();
        Rc::new(move |name: &str, pipe: Box<FakePipe>| {
            log.borrow_mut().push((name.to_string(), pipe.0));
        })
    }

    #[test]
    fn full_match_with_registration_complete() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let mut manager = DataChannelManager::<FakePipe>::new();
        manager.register_create_handler_callback("FullMatch", recording_handler(&log));
        manager.register_create_handler_callback("AnotherFullMatch", recording_handler(&log));
        manager.on_registration_complete();

        manager.on_incoming_data_channel("FullMatch", Box::new(FakePipe(1)));
        manager.on_incoming_data_channel("AnotherFullMatch", Box::new(FakePipe(2)));
        assert_eq!(
            *log.borrow(),
            vec![
                ("FullMatch".to_string(), 1),
                ("AnotherFullMatch".to_string(), 2)
            ]
        );
    }

    #[test]
    fn multiple_registrations() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let mut manager = DataChannelManager::<FakePipe>::new();
        manager.register_create_handler_callback("FullMatch", recording_handler(&log));
        manager.register_create_handler_callback("Prefix-", recording_handler(&log));
        manager.on_registration_complete();

        manager.on_incoming_data_channel("Prefix-1", Box::new(FakePipe(1)));
        manager.on_incoming_data_channel("Prefix-2", Box::new(FakePipe(2)));
        // "PrefixShouldNotMatch" does not start with "Prefix-", so it is dropped.
        manager.on_incoming_data_channel("PrefixShouldNotMatch", Box::new(FakePipe(3)));
        manager.on_incoming_data_channel("FullMatch", Box::new(FakePipe(4)));
        assert_eq!(
            *log.borrow(),
            vec![
                ("Prefix-1".to_string(), 1),
                ("Prefix-2".to_string(), 2),
                ("FullMatch".to_string(), 4),
            ]
        );
    }

    #[test]
    fn pending_data_channels() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let mut manager = DataChannelManager::<FakePipe>::new();
        // No handler is registered yet, so the channels are held.
        manager.on_incoming_data_channel("FullMatch", Box::new(FakePipe(1)));
        manager.on_incoming_data_channel("AnotherFullMatch", Box::new(FakePipe(2)));
        manager.on_incoming_data_channel("NoMatch", Box::new(FakePipe(3)));
        assert!(log.borrow().is_empty());

        manager.register_create_handler_callback("FullMatch", recording_handler(&log));
        manager.register_create_handler_callback("AnotherFullMatch", recording_handler(&log));
        manager.on_registration_complete();
        // The held channels are handled once the registration is complete. The one
        // without a handler is dropped.
        assert_eq!(
            *log.borrow(),
            vec![
                ("FullMatch".to_string(), 1),
                ("AnotherFullMatch".to_string(), 2)
            ]
        );
    }
}

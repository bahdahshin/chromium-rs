// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/decoder/system_engine.cc`.
//!
//! The C++ class calls the entry points of the IME shared library. Those
//! functions are the [`DecoderEntryPoints`] trait here. `H` is the handle of a
//! mojo pipe and `P` is the platform object, which the C++ passes as pointers.

/// The entry points of the IME decoder shared library that the engine calls.
pub trait DecoderEntryPoints<H, P> {
    /// `init_mojo_mode(platform)`.
    fn init_mojo_mode(&self, platform: &P);
    /// `close_mojo_mode()`.
    fn close_mojo_mode(&self);
    /// `mojo_mode_initialize_connection_factory(receiver_pipe_handle)`.
    fn mojo_mode_initialize_connection_factory(&self, receiver_pipe_handle: H) -> bool;
    /// `mojo_mode_is_input_method_connected()`.
    fn mojo_mode_is_input_method_connected(&self) -> bool;
}

/// Connects to the IME decoder that is loaded from a shared library.
pub struct SystemEngine<H, P, E: DecoderEntryPoints<H, P>> {
    /// `None` when the library could not be loaded, as in the C++.
    decoder_entry_points: Option<E>,
    _marker: std::marker::PhantomData<(H, P)>,
}

impl<H, P, E: DecoderEntryPoints<H, P>> SystemEngine<H, P, E> {
    /// Starts the decoder in mojo mode if the entry points are given.
    pub fn new(platform: &P, entry_points: Option<E>) -> Self {
        if let Some(entry_points) = &entry_points {
            entry_points.init_mojo_mode(platform);
        }
        Self {
            decoder_entry_points: entry_points,
            _marker: std::marker::PhantomData,
        }
    }

    /// Binds the `mojom::ConnectionFactory` interface in the shared library.
    /// `receiver_pipe_handle` is the pipe of the pending receiver, which the
    /// caller takes out of it. Returns false when the entry points are missing.
    pub fn bind_connection_factory(&self, receiver_pipe_handle: H) -> bool {
        match &self.decoder_entry_points {
            None => false,
            Some(entry_points) => {
                entry_points.mojo_mode_initialize_connection_factory(receiver_pipe_handle)
            }
        }
    }

    /// True if the input method of the decoder is connected.
    pub fn is_connected(&self) -> bool {
        self.decoder_entry_points
            .as_ref()
            .is_some_and(|entry_points| entry_points.mojo_mode_is_input_method_connected())
    }
}

impl<H, P, E: DecoderEntryPoints<H, P>> Drop for SystemEngine<H, P, E> {
    fn drop(&mut self) {
        if let Some(entry_points) = &self.decoder_entry_points {
            entry_points.close_mojo_mode();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Records the calls, as the shared library would be called.
    #[derive(Clone, Default)]
    struct FakeEntryPoints {
        calls: Rc<RefCell<Vec<String>>>,
        connected: bool,
        bind_result: bool,
    }

    impl DecoderEntryPoints<u32, &'static str> for FakeEntryPoints {
        fn init_mojo_mode(&self, platform: &&'static str) {
            self.calls.borrow_mut().push(format!("init {platform}"));
        }
        fn close_mojo_mode(&self) {
            self.calls.borrow_mut().push("close".to_string());
        }
        fn mojo_mode_initialize_connection_factory(&self, handle: u32) -> bool {
            self.calls.borrow_mut().push(format!("bind {handle}"));
            self.bind_result
        }
        fn mojo_mode_is_input_method_connected(&self) -> bool {
            self.connected
        }
    }

    #[test]
    fn missing_entry_points_make_the_engine_inert() {
        let engine: SystemEngine<u32, &str, FakeEntryPoints> = SystemEngine::new(&"platform", None);
        assert!(!engine.bind_connection_factory(7));
        assert!(!engine.is_connected());
    }

    #[test]
    fn engine_initializes_binds_and_closes() {
        let entry_points = FakeEntryPoints {
            connected: true,
            bind_result: true,
            ..Default::default()
        };
        let calls = Rc::clone(&entry_points.calls);
        {
            let engine = SystemEngine::new(&"platform", Some(entry_points));
            assert!(engine.bind_connection_factory(7));
            assert!(engine.is_connected());
        }
        assert_eq!(
            *calls.borrow(),
            vec![
                "init platform".to_string(),
                "bind 7".to_string(),
                "close".to_string()
            ]
        );
    }
}

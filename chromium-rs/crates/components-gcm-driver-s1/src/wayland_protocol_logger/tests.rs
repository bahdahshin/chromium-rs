// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `wayland_protocol_logger`.
//!
//! The C++ tests run a Wayland server and clients, and record what the server's
//! logger sees. libwayland is not in the tree, so each test builds the message
//! that the server would dispatch, with the object IDs that the C++ test got
//! from its clients, and passes it to the logger's formatting, as the C++
//! handler does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{
    format_message, set_handler_func_for_testing, ProtocolLoggerHandler, ProtocolLoggerType,
    WaylandProtocolLogger, WlArgument, WlDisplayLibrary, WlInterface, WlMessage, WlObject,
    WlProtocolLoggerMessage, WlResource,
};

/// `XDG_TOPLEVEL_STATE_FULLSCREEN` and `XDG_TOPLEVEL_STATE_ACTIVATED`. The
/// xdg-shell XML is not in the tree. These values are the ones that the C++
/// expected output encodes (`0400000002000000`: ACTIVATED, then FULLSCREEN).
const XDG_TOPLEVEL_STATE_FULLSCREEN: u32 = 2;
const XDG_TOPLEVEL_STATE_ACTIVATED: u32 = 4;

fn interface(name: &str) -> Option<WlInterface> {
    Some(WlInterface {
        name: name.to_owned(),
    })
}

fn resource(class: &str, id: u32) -> WlResource {
    WlResource {
        class: class.to_owned(),
        id,
    }
}

fn message(name: &str, signature: &str, types: Vec<Option<WlInterface>>) -> WlMessage {
    WlMessage {
        name: name.to_owned(),
        signature: signature.to_owned(),
        types,
    }
}

fn logger_message(
    resource: WlResource,
    message: WlMessage,
    arguments: Vec<WlArgument>,
) -> WlProtocolLoggerMessage {
    WlProtocolLoggerMessage {
        resource,
        message_opcode: 0,
        message,
        arguments,
    }
}

/// The recording of the C++ fixture: the handler appends what `FormatMessage`
/// returns for each message.
struct Recorder {
    messages: Vec<Vec<Vec<u8>>>,
}

impl Recorder {
    fn new() -> Self {
        Self {
            messages: Vec::new(),
        }
    }

    fn record(&mut self, message_type: ProtocolLoggerType, message: &WlProtocolLoggerMessage) {
        self.messages.push(format_message(message_type, message));
    }

    /// `::testing::Contains(::testing::ElementsAre(...))`.
    fn contains_exactly(&self, expected: &[&[u8]]) -> bool {
        self.messages
            .iter()
            .any(|m| m.len() == expected.len() && m.iter().zip(expected).all(|(a, b)| a == b))
    }
}

#[test]
fn logs_basic_request() {
    let mut recorder = Recorder::new();
    let compositor_id = 3;
    let surface_id = 7;

    recorder.record(
        ProtocolLoggerType::Request,
        &logger_message(
            resource("wl_compositor", compositor_id),
            message("create_surface", "n", vec![interface("wl_surface")]),
            vec![WlArgument::NewId(surface_id)],
        ),
    );

    assert!(recorder.contains_exactly(&[
        b"Received request: wl_compositor@3.create_surface",
        b"new id wl_surface@7",
    ]));
}

#[test]
fn logs_basic_event() {
    let mut recorder = Recorder::new();
    let callback_id = 5;

    assert!(recorder.messages.is_empty());

    recorder.record(
        ProtocolLoggerType::Event,
        &logger_message(
            resource("wl_callback", callback_id),
            message("done", "u", vec![None]),
            vec![WlArgument::Uint(0)],
        ),
    );

    assert!(recorder.messages.iter().any(
        |m| m.first().map(Vec::as_slice) == Some(b"Sent event: wl_callback@5.done".as_slice())
    ));
}

#[test]
fn logs_objects() {
    let mut recorder = Recorder::new();
    let xdg_wm_base_id = 4;
    let xdg_surface_id = 9;
    let surface_id = 8;

    recorder.record(
        ProtocolLoggerType::Request,
        &logger_message(
            resource("xdg_wm_base", xdg_wm_base_id),
            message(
                "get_xdg_surface",
                "no",
                vec![interface("xdg_surface"), interface("wl_surface")],
            ),
            vec![
                WlArgument::NewId(xdg_surface_id),
                WlArgument::Object(Some(WlObject {
                    interface: interface("wl_surface"),
                    id: surface_id,
                })),
            ],
        ),
    );

    assert!(recorder.contains_exactly(&[
        b"Received request: xdg_wm_base@4.get_xdg_surface",
        b"new id xdg_surface@9",
        b"wl_surface@8",
    ]));
}

#[test]
fn logs_strings() {
    let mut recorder = Recorder::new();
    let window_title = "🦄🌈 I ♥️ UTF-8 😋";
    let xdg_toplevel_id = 11;

    recorder.record(
        ProtocolLoggerType::Request,
        &logger_message(
            resource("xdg_toplevel", xdg_toplevel_id),
            message("set_title", "s", vec![None]),
            vec![WlArgument::String(Some(window_title.as_bytes().to_vec()))],
        ),
    );

    assert!(recorder.contains_exactly(&[
        b"Received request: xdg_toplevel@11.set_title",
        window_title.as_bytes(),
    ]));
}

#[test]
fn logs_file_descriptors() {
    let data_source_id = 6;
    let logger_message = logger_message(
        resource("wl_data_source", data_source_id),
        message("send", "sh", vec![None, None]),
        vec![
            WlArgument::String(Some(b"text/plain".to_vec())),
            WlArgument::Fd(12345),
        ],
    );

    let result = format_message(ProtocolLoggerType::Event, &logger_message);
    assert_eq!(
        result,
        vec![
            b"Sent event: wl_data_source@6.send".to_vec(),
            b"text/plain".to_vec(),
            b"fd 12345".to_vec(),
        ]
    );
}

#[test]
fn logs_fixed_point_numbers() {
    let mut recorder = Recorder::new();
    let pointer_id = 10;

    // `wl_fixed_from_double(1234.5)` is 1234.5 * 256.
    recorder.record(
        ProtocolLoggerType::Event,
        &logger_message(
            resource("wl_pointer", pointer_id),
            message("motion", "uff", vec![None, None, None]),
            vec![
                WlArgument::Uint(123),
                WlArgument::Fixed(316_032),
                WlArgument::Fixed(0),
            ],
        ),
    );

    assert!(recorder.contains_exactly(&[
        b"Sent event: wl_pointer@10.motion",
        b"123",
        b"1234.5",
        b"0",
    ]));
}

#[test]
fn logs_arrays() {
    let mut recorder = Recorder::new();
    let xdg_toplevel_id = 12;
    let configure = message("configure", "iiau", vec![None, None, None]);

    // A typical configure event: two states, each a 32-bit little-endian value.
    let mut states = Vec::new();
    for state in [XDG_TOPLEVEL_STATE_ACTIVATED, XDG_TOPLEVEL_STATE_FULLSCREEN] {
        states.extend_from_slice(&state.to_le_bytes());
    }
    recorder.record(
        ProtocolLoggerType::Event,
        &logger_message(
            resource("xdg_toplevel", xdg_toplevel_id),
            configure.clone(),
            vec![
                WlArgument::Int(1024),
                WlArgument::Int(768),
                WlArgument::Array(states),
            ],
        ),
    );

    // Short arrays print in full.
    assert!(recorder.contains_exactly(&[
        b"Sent event: xdg_toplevel@12.configure",
        b"1024",
        b"768",
        b"array[8 bytes]{0400000002000000}",
    ]));

    // A very long array is printed up to 48 bytes, and then an ellipsis.
    let mut long_states = Vec::new();
    for _ in 0..14 {
        long_states.extend_from_slice(&XDG_TOPLEVEL_STATE_ACTIVATED.to_le_bytes());
    }
    let mut long_recorder = Recorder::new();
    long_recorder.record(
        ProtocolLoggerType::Event,
        &logger_message(
            resource("xdg_toplevel", xdg_toplevel_id),
            configure,
            vec![
                WlArgument::Int(1024),
                WlArgument::Int(768),
                WlArgument::Array(long_states),
            ],
        ),
    );
    let expected_array = format!("array[56 bytes]{{{}...}}", "04000000".repeat(12));
    assert!(long_recorder.contains_exactly(&[
        b"Sent event: xdg_toplevel@12.configure",
        b"1024",
        b"768",
        expected_array.as_bytes(),
    ]));
}

#[test]
fn formats_null_and_unknown_values() {
    // A null object, a null string and a null new ID are `nil`. An object or a
    // new ID whose interface is unknown is `[unknown]`.
    let result = format_message(
        ProtocolLoggerType::Request,
        &logger_message(
            resource("wl_display", 1),
            message("x", "oonns", vec![None, None, None, None, None]),
            vec![
                WlArgument::Object(None),
                WlArgument::Object(Some(WlObject {
                    interface: None,
                    id: 2,
                })),
                WlArgument::NewId(0),
                WlArgument::NewId(5),
                WlArgument::String(None),
            ],
        ),
    );
    assert_eq!(
        result,
        vec![
            b"Received request: wl_display@1.x".to_vec(),
            b"nil".to_vec(),
            b"[unknown]@2".to_vec(),
            b"nil".to_vec(),
            b"new id [unknown]@5".to_vec(),
            b"nil".to_vec(),
        ]
    );
}

#[test]
fn signature_without_arguments_gives_only_the_first_string() {
    let result = format_message(
        ProtocolLoggerType::Request,
        &logger_message(
            resource("wl_display", 1),
            message("sync", "n", vec![interface("wl_callback")]),
            vec![],
        ),
    );
    assert_eq!(
        result,
        vec![b"Received request: wl_display@1.sync".to_vec()]
    );
}

/// The display of the fake library, which records the handlers it gets and
/// counts the loggers that are destroyed.
struct FakeDisplayLibrary {
    handlers: RefCell<Vec<ProtocolLoggerHandler>>,
    destroyed: Rc<Cell<u32>>,
}

struct FakeLogger {
    destroyed: Rc<Cell<u32>>,
}

impl Drop for FakeLogger {
    fn drop(&mut self) {
        self.destroyed.set(self.destroyed.get() + 1);
    }
}

impl WlDisplayLibrary for FakeDisplayLibrary {
    type Display = ();
    type Logger = FakeLogger;

    fn add_protocol_logger(
        &self,
        _display: &(),
        handler: ProtocolLoggerHandler,
    ) -> Option<FakeLogger> {
        self.handlers.borrow_mut().push(handler);
        Some(FakeLogger {
            destroyed: Rc::clone(&self.destroyed),
        })
    }
}

thread_local! {
    static HANDLED: RefCell<Vec<Vec<Vec<u8>>>> = const { RefCell::new(Vec::new()) };
}

/// A handler that records like the C++ test fixture.
fn recording_handler(message_type: ProtocolLoggerType, message: &WlProtocolLoggerMessage) {
    HANDLED.with(|handled| {
        handled
            .borrow_mut()
            .push(format_message(message_type, message))
    });
}

#[test]
fn logger_passes_the_handler_and_removes_the_logger_on_drop() {
    // The handler is a process global, and only this test makes a logger.
    set_handler_func_for_testing(recording_handler);
    let library = FakeDisplayLibrary {
        handlers: RefCell::new(Vec::new()),
        destroyed: Rc::new(Cell::new(0)),
    };

    let logger = WaylandProtocolLogger::new(&library, &());
    assert!(logger.has_logger());
    assert_eq!(library.handlers.borrow().len(), 1);
    assert_eq!(library.destroyed.get(), 0);

    // The handler the display got formats and records messages.
    let handler = library.handlers.borrow()[0];
    handler(
        ProtocolLoggerType::Request,
        &logger_message(
            resource("wl_compositor", 3),
            message("create_surface", "n", vec![interface("wl_surface")]),
            vec![WlArgument::NewId(7)],
        ),
    );
    HANDLED.with(|handled| {
        assert_eq!(
            handled.borrow().last(),
            Some(&vec![
                b"Received request: wl_compositor@3.create_surface".to_vec(),
                b"new id wl_surface@7".to_vec(),
            ])
        );
    });

    drop(logger);
    assert_eq!(library.destroyed.get(), 1);
}

// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/exo/wayland/wayland_protocol_logger.h` and `.cc`: formats the
//! messages of a Wayland display's protocol logger as strings.
//!
//! libwayland is not in the tree. The calls of the C++ that reach it are the
//! plain data of [`WlProtocolLoggerMessage`], and the calls that install and
//! remove a logger, which are the trait [`WlDisplayLibrary`] that the caller
//! supplies. The C++ default handler writes to tracing, which is not in the
//! tree, so [`default_handler`] does nothing.

use std::sync::Mutex;

use chromium_base::strings::hex_encode;

/// `wl_protocol_logger_type`: a message the server sends, or one it receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolLoggerType {
    /// `WL_PROTOCOL_LOGGER_REQUEST`.
    Request,
    /// `WL_PROTOCOL_LOGGER_EVENT`.
    Event,
}

/// `wl_interface`, which has the name of an interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WlInterface {
    pub name: String,
}

/// `wl_object`, which is the value of an object argument: its interface, which
/// may be unknown, and its ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WlObject {
    pub interface: Option<WlInterface>,
    pub id: u32,
}

/// `wl_resource`, as far as formatting needs it: the class of its interface and
/// its ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WlResource {
    pub class: String,
    pub id: u32,
}

/// `wl_message`: the name and the signature of a message, and the interface of
/// each argument (null where there is none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WlMessage {
    pub name: String,
    pub signature: String,
    pub types: Vec<Option<WlInterface>>,
}

/// One `wl_argument`. The C++ union has one member in use for each signature
/// character, and this enum has the same choice: the variant must match the
/// character of the signature at the same position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WlArgument {
    /// `i`: `arg.i`.
    Int(i32),
    /// `u`: `arg.u`.
    Uint(u32),
    /// `f`: `arg.f`, a 24.8 fixed-point number.
    Fixed(i32),
    /// `s`: `arg.s`, a string, which is null or a byte string.
    String(Option<Vec<u8>>),
    /// `o`: `arg.o`, an object, which is null or an object.
    Object(Option<WlObject>),
    /// `n`: `arg.n`, a new object ID. Zero is null.
    NewId(u32),
    /// `a`: `arg.a`, the bytes of an array.
    Array(Vec<u8>),
    /// `h`: `arg.h`, a file descriptor.
    Fd(i32),
}

/// `wl_protocol_logger_message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WlProtocolLoggerMessage {
    pub resource: WlResource,
    pub message_opcode: u32,
    pub message: WlMessage,
    /// The arguments. The C++ has `arguments_count` with this slice's length.
    pub arguments: Vec<WlArgument>,
}

/// `wl_protocol_logger_func_t`: the handler that gets each message.
pub type ProtocolLoggerHandler = fn(ProtocolLoggerType, &WlProtocolLoggerMessage);

/// The handler of the C++ `handler_`. The C++ writes the message to a trace
/// event, and tracing is left out, so this handler does nothing.
fn default_handler(_message_type: ProtocolLoggerType, _message: &WlProtocolLoggerMessage) {}

/// `WaylandProtocolLogger::handler_`: the handler that the next logger gets. It
/// is one per process, like the C++ static.
static HANDLER: Mutex<ProtocolLoggerHandler> = Mutex::new(default_handler);

/// The libwayland calls that a logger needs.
pub trait WlDisplayLibrary {
    /// `wl_display`.
    type Display;
    /// `wl_protocol_logger`. Its `Drop` is the `Deleter` of the C++, which calls
    /// `wl_protocol_logger_destroy`.
    type Logger;

    /// `wl_display_add_protocol_logger`. Returns `None` where it returns null.
    fn add_protocol_logger(
        &self,
        display: &Self::Display,
        handler: ProtocolLoggerHandler,
    ) -> Option<Self::Logger>;
}

/// `exo::wayland::WaylandProtocolLogger`: a protocol logger of one display. The
/// logger is removed when this value is dropped.
pub struct WaylandProtocolLogger<L: WlDisplayLibrary> {
    logger: Option<L::Logger>,
}

impl<L: WlDisplayLibrary> WaylandProtocolLogger<L> {
    /// `WaylandProtocolLogger(wl_display*)`. Reads the handler at this time.
    pub fn new(lib: &L, display: &L::Display) -> Self {
        let handler = handler_now();
        Self {
            logger: lib.add_protocol_logger(display, handler),
        }
    }

    /// Whether this logger holds a libwayland logger.
    pub fn has_logger(&self) -> bool {
        self.logger.is_some()
    }
}

fn handler_now() -> ProtocolLoggerHandler {
    match HANDLER.lock() {
        Ok(handler) => *handler,
        Err(poisoned) => *poisoned.into_inner(),
    }
}

/// `WaylandProtocolLogger::SetHandlerFuncForTesting`. Must be called before the
/// loggers are made.
pub fn set_handler_func_for_testing(handler: ProtocolLoggerHandler) {
    match HANDLER.lock() {
        Ok(mut current) => *current = handler,
        Err(poisoned) => *poisoned.into_inner() = handler,
    }
}

/// `WaylandProtocolLogger::FormatMessage`: one or more strings that describe a
/// Wayland message. The first says whether it is an event or a request, and the
/// class and ID of the receiving object. The others are the values of the
/// arguments. The strings are bytes, since a Wayland string is a byte string.
pub fn format_message(
    message_type: ProtocolLoggerType,
    message: &WlProtocolLoggerMessage,
) -> Vec<Vec<u8>> {
    let prefix = match message_type {
        ProtocolLoggerType::Event => "Sent event: ",
        ProtocolLoggerType::Request => "Received request: ",
    };
    let mut return_value = vec![format!(
        "{prefix}{}@{}.{}",
        message.resource.class, message.resource.id, message.message.name
    )
    .into_bytes()];

    let mut signature: &[u8] = message.message.signature.as_bytes();
    for (i, argument) in message.arguments.iter().enumerate() {
        if signature.is_empty() {
            break;
        }
        let interface = message.message.types.get(i).and_then(Option::as_ref);
        return_value.push(stringify_argument(interface, argument, &mut signature));
    }
    return_value
}

/// `StringifyWaylandArgument`. Reads the signature up to the next type
/// character, advancing `signature` past it, and formats `arg` by that
/// character.
fn stringify_argument(
    type_: Option<&WlInterface>,
    arg: &WlArgument,
    signature: &mut &[u8],
) -> Vec<u8> {
    while let Some((&s, rest)) = signature.split_first() {
        // Always advance before returning, so that the next call looks at the
        // next argument's signature.
        *signature = rest;

        // The type of `arg` is indicated by this character of the signature.
        let text: Option<Vec<u8>> = match (s, arg) {
            (b'i', WlArgument::Int(value)) => Some(value.to_string().into_bytes()),
            (b'u', WlArgument::Uint(value)) => Some(value.to_string().into_bytes()),
            (b'f', WlArgument::Fixed(value)) => Some(
                chromium_base::value::double_to_string(wl_fixed_to_double(*value)).into_bytes(),
            ),
            (b's', WlArgument::String(value)) => {
                Some(value.clone().unwrap_or_else(|| b"nil".to_vec()))
            }
            (b'o', WlArgument::Object(value)) => Some(match value {
                Some(object) => {
                    let name = object
                        .interface
                        .as_ref()
                        .map_or("[unknown]", |interface| interface.name.as_str());
                    format!("{name}@{}", object.id).into_bytes()
                }
                None => b"nil".to_vec(),
            }),
            (b'n', WlArgument::NewId(id)) => Some(if *id != 0 {
                let name = type_.map_or("[unknown]", |interface| interface.name.as_str());
                format!("new id {name}@{id}").into_bytes()
            } else {
                b"nil".to_vec()
            }),
            (b'a', WlArgument::Array(bytes)) => {
                // Print the array contents as hex data. If the array is too
                // long, truncate it, and end with an ellipsis.
                const MAX_PRINTED_BYTES: usize = 48;
                let shown = bytes.len().min(MAX_PRINTED_BYTES);
                let ellipsis = if MAX_PRINTED_BYTES < bytes.len() {
                    "...}"
                } else {
                    "}"
                };
                Some(
                    format!(
                        "array[{} bytes]{{{}{ellipsis}",
                        bytes.len(),
                        hex_encode(&wayland_array_as_span(bytes)[..shown])
                    )
                    .into_bytes(),
                )
            }
            (b'h', WlArgument::Fd(fd)) => Some(format!("fd {fd}").into_bytes()),
            // `?` says that the next argument is optional, and a digit is a
            // protocol version. Both pass to the next character.
            (b'?' | b'0'..=b'9', _) => None,
            // Any other character is skipped, as the C++ switch does.
            (_, _) if !is_known_type_char(s) => None,
            // A character that does not match the argument's kind.
            (_, _) => Some(b"<Wayland argument mismatch>".to_vec()),
        };
        if let Some(text) = text {
            return text;
        }
    }
    // Reached the end of the signature. This shouldn't happen.
    b"<Wayland signature parse error>".to_vec()
}

/// Whether `s` is one of the type characters of a Wayland signature.
fn is_known_type_char(s: u8) -> bool {
    matches!(s, b'i' | b'u' | b'f' | b's' | b'o' | b'n' | b'a' | b'h')
}

/// `WaylandArrayAsSpan`: the bytes of a `wl_array`. `WlArgument::Array` holds
/// them, so this is the bytes as they are.
fn wayland_array_as_span(bytes: &[u8]) -> &[u8] {
    bytes
}

/// `wl_fixed_to_double`: a 24.8 fixed-point number as a double.
fn wl_fixed_to_double(value: i32) -> f64 {
    f64::from(value) / 256.0
}

#[cfg(test)]
mod tests;

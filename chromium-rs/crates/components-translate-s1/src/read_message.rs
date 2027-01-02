// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/read_message.h`.
//!
//! The C++ reads each value with `dbus_utils::ReadValue` and the reader of
//! `dbus::Message`. Here the values are read with [`ReadValue`] and
//! [`MessageReader`], for the types that this slice reads.

use crate::dbus_message::{Message, MessageReader};

/// `dbus_utils::MessageFormatError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageFormatError {
    /// The message format is invalid, for example a type does not match.
    InvalidMessageFormat,
    /// There is extra data in the message after reading all expected values.
    ExtraDataInMessage,
}

/// `dbus_utils::ReadValue<T>`: reads one value of type `Self` from a reader.
pub trait ReadValue: Sized {
    /// Returns `None` if the next value is not of this type.
    fn read_value(reader: &mut MessageReader<'_>) -> Option<Self>;
}

impl ReadValue for bool {
    fn read_value(reader: &mut MessageReader<'_>) -> Option<Self> {
        let mut value = false;
        reader.pop_bool(&mut value).then_some(value)
    }
}

impl ReadValue for u32 {
    fn read_value(reader: &mut MessageReader<'_>) -> Option<Self> {
        let mut value = 0;
        reader.pop_uint32(&mut value).then_some(value)
    }
}

impl ReadValue for String {
    fn read_value(reader: &mut MessageReader<'_>) -> Option<Self> {
        let mut value = String::new();
        reader.pop_string(&mut value).then_some(value)
    }
}

impl ReadValue for Vec<String> {
    fn read_value(reader: &mut MessageReader<'_>) -> Option<Self> {
        let mut value = Vec::new();
        reader.pop_array_of_strings(&mut value).then_some(value)
    }
}

/// A tuple of values that [`read_message`] reads in order. It is the
/// `ArgsTuple` of the C++ template.
pub trait ReadMessageArgs: Sized {
    fn read_args(reader: &mut MessageReader<'_>) -> Option<Self>;
}

macro_rules! impl_read_message_args {
    ($($name:ident),+) => {
        impl<$($name: ReadValue),+> ReadMessageArgs for ($($name,)+) {
            fn read_args(reader: &mut MessageReader<'_>) -> Option<Self> {
                // Reads in order and stops at the first value that does not match,
                // as the `&&` fold of the C++ does.
                Some(($($name::read_value(reader)?,)+))
            }
        }
    };
}

impl_read_message_args!(A);
impl_read_message_args!(A, B);
impl_read_message_args!(A, B, C);
impl_read_message_args!(A, B, C, D);
impl_read_message_args!(A, B, C, D, E);
impl_read_message_args!(A, B, C, D, E, F);
impl_read_message_args!(A, B, C, D, E, F, G);
impl_read_message_args!(A, B, C, D, E, F, G, H);

/// `dbus_utils::internal::ReadMessage<ArgsTuple>`: reads the values of
/// `message` as the tuple `Args`. The message must hold exactly those values.
pub fn read_message<Args: ReadMessageArgs>(message: &Message) -> Result<Args, MessageFormatError> {
    let mut reader = MessageReader::new(message);
    let args = Args::read_args(&mut reader).ok_or(MessageFormatError::InvalidMessageFormat)?;
    if reader.has_more_data() {
        return Err(MessageFormatError::ExtraDataInMessage);
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dbus_message::MessageWriter;

    #[test]
    fn reads_a_tuple_of_five_values_in_order() {
        let mut message = Message::empty_response();
        {
            let mut writer = MessageWriter::new(&mut message);
            writer.append_bool(true);
            writer.append_uint32(7);
            writer.append_string("org.example.Service");
            writer.append_array_of_strings(&["a".to_string(), "b".to_string()]);
            writer.append_bool(false);
        }
        let args: (bool, u32, String, Vec<String>, bool) =
            read_message(&message).expect("the values match the tuple");
        assert_eq!(
            args,
            (
                true,
                7,
                "org.example.Service".to_string(),
                vec!["a".to_string(), "b".to_string()],
                false
            )
        );
    }

    #[test]
    fn a_wrong_type_is_an_invalid_format() {
        let mut message = Message::empty_response();
        MessageWriter::new(&mut message).append_string("text");
        let result: Result<(u32,), MessageFormatError> = read_message(&message);
        assert_eq!(result, Err(MessageFormatError::InvalidMessageFormat));
    }

    #[test]
    fn extra_data_after_the_tuple_is_refused() {
        let mut message = Message::empty_response();
        {
            let mut writer = MessageWriter::new(&mut message);
            writer.append_uint32(1);
            writer.append_uint32(2);
        }
        let result: Result<(u32,), MessageFormatError> = read_message(&message);
        assert_eq!(result, Err(MessageFormatError::ExtraDataInMessage));
    }
}

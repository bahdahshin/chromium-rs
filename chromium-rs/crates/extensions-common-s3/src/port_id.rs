// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/common/api/messaging/port_id.{h,cc}`.

use chromium_base::token::UnguessableToken;
use extensions_common_s1::mojom::SerializationFormat;
use std::cmp::Ordering;

/// `extensions::ChannelId`: the context ID and the port number.
///
/// The context ID is `None` when the C++ token is empty.
pub type ChannelId = (Option<UnguessableToken>, i32);

/// `extensions::PortId`.
///
/// `context_id` is `None` for the empty `base::UnguessableToken` that the
/// default constructor of the C++ gives, since no token of the crate is zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PortId {
    /// The context that the port belongs to. `None` is the empty token.
    pub context_id: Option<UnguessableToken>,
    pub port_number: i32,
    pub is_opener: bool,
    pub serialization_format: SerializationFormat,
}

impl Default for PortId {
    /// `PortId()`: an empty token, port 0, not an opener, and JSON.
    fn default() -> Self {
        Self::new(None, 0, false, SerializationFormat::Json)
    }
}

impl PortId {
    /// `PortId(context_id, port_number, is_opener, format)`.
    pub fn new(
        context_id: Option<UnguessableToken>,
        port_number: i32,
        is_opener: bool,
        format: SerializationFormat,
    ) -> Self {
        Self {
            context_id,
            port_number,
            is_opener,
            serialization_format: format,
        }
    }

    /// `GetChannelId()`.
    pub fn get_channel_id(&self) -> ChannelId {
        (self.context_id, self.port_number)
    }

    /// `GetOppositePortId()`: the same port with the other `is_opener`.
    pub fn get_opposite_port_id(&self) -> PortId {
        PortId::new(
            self.context_id,
            self.port_number,
            !self.is_opener,
            self.serialization_format,
        )
    }
}

/// The rank of a serialization format, which is the order of its mojom values.
fn format_rank(format: SerializationFormat) -> u8 {
    match format {
        SerializationFormat::StructuredClone => 0,
        SerializationFormat::Json => 1,
    }
}

/// `operator<=>` of the defaulted comparison: the fields in declaration order.
impl PartialOrd for PortId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PortId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.context_id
            .cmp(&other.context_id)
            .then(self.port_number.cmp(&other.port_number))
            .then(self.is_opener.cmp(&other.is_opener))
            .then(
                format_rank(self.serialization_format)
                    .cmp(&format_rank(other.serialization_format)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(high: u64, low: u64) -> UnguessableToken {
        UnguessableToken::deserialize(high, low).expect("non-zero token")
    }

    #[test]
    fn default_has_empty_token_and_json() {
        let id = PortId::default();
        assert_eq!(None, id.context_id);
        assert_eq!(0, id.port_number);
        assert!(!id.is_opener);
        assert_eq!(SerializationFormat::Json, id.serialization_format);
    }

    #[test]
    fn constructor_sets_fields() {
        let context = token(1, 2);
        let id = PortId::new(Some(context), 7, true, SerializationFormat::StructuredClone);
        assert_eq!(Some(context), id.context_id);
        assert_eq!(7, id.port_number);
        assert!(id.is_opener);
        assert_eq!(
            SerializationFormat::StructuredClone,
            id.serialization_format
        );
    }

    #[test]
    fn channel_id_is_context_and_port() {
        let context = token(3, 4);
        let id = PortId::new(Some(context), 9, false, SerializationFormat::Json);
        assert_eq!((Some(context), 9), id.get_channel_id());
    }

    #[test]
    fn opposite_port_flips_only_is_opener() {
        let context = token(5, 6);
        let id = PortId::new(
            Some(context),
            2,
            false,
            SerializationFormat::StructuredClone,
        );
        let opposite = id.get_opposite_port_id();
        assert_eq!(Some(context), opposite.context_id);
        assert_eq!(2, opposite.port_number);
        assert!(opposite.is_opener);
        assert_eq!(
            SerializationFormat::StructuredClone,
            opposite.serialization_format
        );
        assert_eq!(id, opposite.get_opposite_port_id());
    }

    #[test]
    fn ordering_compares_fields_in_order() {
        let low = PortId::new(Some(token(0, 1)), 5, true, SerializationFormat::Json);
        let high = PortId::new(Some(token(0, 2)), 0, false, SerializationFormat::Json);
        assert!(low < high);
        let by_port = PortId::new(Some(token(0, 1)), 6, false, SerializationFormat::Json);
        assert!(low < by_port);
        let by_opener = PortId::new(Some(token(0, 1)), 5, false, SerializationFormat::Json);
        assert!(by_opener < low);
        let empty = PortId::default();
        assert!(empty < low);
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/common/fast_pair/fast_pair_service_data_creator.h`
//! and `.cc`.

/// `base::HexStringToBytes`, with the partial output that the C++ keeps.
///
/// The C++ writes each byte as soon as both of its digits are read. It stops at
/// the first invalid pair, and keeps the bytes before it. An odd length or an
/// empty input gives no bytes. Callers in this file ignore the C++ result, so
/// the partial bytes are used.
fn hex_string_to_bytes_partial(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
        return Vec::new();
    }
    let mut output = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let digit = |b: u8| (b as char).to_digit(16);
        let (Some(msb), Some(lsb)) = (
            pair.first().copied().and_then(digit),
            pair.get(1).copied().and_then(digit),
        ) else {
            break;
        };
        // Both digits are below 16, so the byte fits in a u8.
        output.push(((msb << 4) | lsb) as u8);
    }
    output
}

/// `FastPairServiceDataCreator::Builder`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FastPairServiceDataCreatorBuilder {
    header: Option<u8>,
    model_id: Option<String>,
    extra_field_headers: Vec<u8>,
    extra_fields: Vec<String>,
}

impl FastPairServiceDataCreatorBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_header(&mut self, byte: u8) -> &mut Self {
        self.header = Some(byte);
        self
    }

    pub fn set_model_id(&mut self, model_id: String) -> &mut Self {
        self.model_id = Some(model_id);
        self
    }

    pub fn add_extra_field_header(&mut self, header: u8) -> &mut Self {
        self.extra_field_headers.push(header);
        self
    }

    pub fn add_extra_field(&mut self, field: String) -> &mut Self {
        self.extra_fields.push(field);
        self
    }

    /// `Build()`. The creator gets a copy of the builder's values.
    pub fn build(&self) -> FastPairServiceDataCreator {
        FastPairServiceDataCreator::new(
            self.header,
            self.model_id.clone(),
            self.extra_field_headers.clone(),
            self.extra_fields.clone(),
        )
    }
}

/// `FastPairServiceDataCreator`: builds the bytes of Fast Pair service data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPairServiceDataCreator {
    header: Option<u8>,
    model_id: Option<String>,
    extra_field_headers: Vec<u8>,
    extra_fields: Vec<String>,
}

impl FastPairServiceDataCreator {
    pub fn new(
        header: Option<u8>,
        model_id: Option<String>,
        extra_field_headers: Vec<u8>,
        extra_fields: Vec<String>,
    ) -> Self {
        Self {
            header,
            model_id,
            extra_field_headers,
            extra_fields,
        }
    }

    /// `CreateServiceData()`: the header byte, the model ID bytes, then each
    /// extra field header byte followed by its field bytes.
    ///
    /// The two extra lists must have the same length. That is a DCHECK: debug
    /// builds panic when they differ. Release builds go through the pairs that
    /// both lists have.
    pub fn create_service_data(&self) -> Vec<u8> {
        debug_assert_eq!(self.extra_field_headers.len(), self.extra_fields.len());
        let mut service_data = Vec::new();
        if let Some(header) = self.header {
            service_data.push(header);
        }
        if let Some(model_id) = &self.model_id {
            service_data.extend(hex_string_to_bytes_partial(model_id));
        }
        for (header, field) in self
            .extra_field_headers
            .iter()
            .zip(self.extra_fields.iter())
        {
            service_data.push(*header);
            service_data.extend(hex_string_to_bytes_partial(field));
        }
        service_data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_partial_hex_bytes() {
        // "0a0g" decodes its first byte, then stops at the invalid digit.
        assert_eq!(hex_string_to_bytes_partial("0a0g"), vec![0x0a]);
        assert_eq!(hex_string_to_bytes_partial("abc"), Vec::<u8>::new());
        assert_eq!(hex_string_to_bytes_partial(""), Vec::<u8>::new());
        assert_eq!(hex_string_to_bytes_partial("0aFF"), vec![0x0a, 0xff]);
    }

    #[test]
    fn creates_service_data() {
        let mut builder = FastPairServiceDataCreatorBuilder::new();
        builder
            .set_header(0x10)
            .set_model_id("0102".to_owned())
            .add_extra_field_header(0x20)
            .add_extra_field("ab".to_owned())
            .add_extra_field_header(0x30)
            .add_extra_field("".to_owned());
        let creator = builder.build();
        assert_eq!(
            creator.create_service_data(),
            vec![0x10, 0x01, 0x02, 0x20, 0xab, 0x30]
        );
    }

    #[test]
    fn creates_empty_service_data_without_fields() {
        let creator = FastPairServiceDataCreatorBuilder::new().build();
        assert!(creator.create_service_data().is_empty());
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/source_type_mojom_traits.h` and `.cc`:
//! the `EnumTraits` of `net::SourceStreamType`.

use chromium_mojom::services::network::public::mojom::source_type as wire;
use net_http_s1::source_stream_type::SourceStreamType;

/// `EnumTraits<SourceType, SourceStreamType>::ToMojom`.
pub fn source_type_to_mojom(stream_type: SourceStreamType) -> wire::SourceType {
    match stream_type {
        SourceStreamType::Brotli => wire::SourceType::kBrotli,
        SourceStreamType::Deflate => wire::SourceType::kDeflate,
        SourceStreamType::Gzip => wire::SourceType::kGzip,
        SourceStreamType::Zstd => wire::SourceType::kZstd,
        SourceStreamType::None => wire::SourceType::kNone,
        SourceStreamType::Unknown => wire::SourceType::kUnknown,
    }
}

/// `EnumTraits<SourceType, SourceStreamType>::FromMojom`.
pub fn source_type_from_mojom(input: wire::SourceType) -> SourceStreamType {
    match input {
        wire::SourceType::kBrotli => SourceStreamType::Brotli,
        wire::SourceType::kDeflate => SourceStreamType::Deflate,
        wire::SourceType::kGzip => SourceStreamType::Gzip,
        wire::SourceType::kZstd => SourceStreamType::Zstd,
        wire::SourceType::kNone => SourceStreamType::None,
        wire::SourceType::kUnknown => SourceStreamType::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_type_round_trips() {
        for stream_type in [
            SourceStreamType::Brotli,
            SourceStreamType::Deflate,
            SourceStreamType::Gzip,
            SourceStreamType::Zstd,
            SourceStreamType::None,
            SourceStreamType::Unknown,
        ] {
            assert_eq!(
                source_type_from_mojom(source_type_to_mojom(stream_type)),
                stream_type
            );
        }
    }
}

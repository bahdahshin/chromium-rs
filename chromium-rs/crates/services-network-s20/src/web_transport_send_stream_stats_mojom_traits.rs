// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/web_transport_send_stream_stats_mojom_traits.{h,cc}`:
//! the `StructTraits` of `net::WebTransportSendStreamStats`.

use chromium_mojom::services::network::public::mojom::web_transport::WebTransportSendStreamStats as Wire;
use net_disk_cache_s5::web_transport_send_stream_stats::WebTransportSendStreamStats;

/// `StructTraits::Read`. Every field of the mojom struct is copied.
pub fn read(data: Wire) -> WebTransportSendStreamStats {
    WebTransportSendStreamStats {
        bytes_sent: data.bytes_sent,
        bytes_acknowledged: data.bytes_acknowledged,
    }
}

/// The mojom form of the stats, as the serializer writes it.
pub fn to_mojom(stats: &WebTransportSendStreamStats) -> Wire {
    Wire {
        bytes_sent: stats.bytes_sent,
        bytes_acknowledged: stats.bytes_acknowledged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_stats() {
        let stats = WebTransportSendStreamStats {
            bytes_sent: 7,
            bytes_acknowledged: 5,
        };
        assert_eq!(read(to_mojom(&stats)), stats);
    }
}

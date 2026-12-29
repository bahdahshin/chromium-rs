// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/system_profile_user_stream.{h,cc}`.

use chromium_base::metrics::Histograms;

/// Minidump user stream type that carries the serialized `SystemProfileProto`.
/// Must match the stream ID expected by the crash server.
pub const SYSTEM_PROFILE_USER_STREAM_TYPE: u32 = 0x4B6B_0003;

/// Maximum payload capacity of the SystemProfile user stream. Stream owners must
/// allocate at least this much; larger payloads are never passed to the writer.
pub const SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES: usize = 32 * 1024;

/// Name of the histogram that counts overflowing payloads.
pub const USER_STREAM_OVERFLOW_HISTOGRAM: &str = "UMA.SystemProfile.UserStreamOverflow";

/// Callback that delivers `data` to the minidump user stream with
/// `user_stream_type`. Returns `false` if no such stream exists.
pub type UserStreamWriter<'a> = dyn FnMut(u32, &[u8]) -> bool + 'a;

/// Records `UMA.SystemProfile.UserStreamOverflow` and, if the serialized
/// `SystemProfileProto` `payload` fits in
/// `SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES`, writes it using `writer`. Larger
/// payloads are not written, so the stream keeps its previous payload.
///
/// The histogram is passed in as `Histograms`, which stands in for
/// `UmaHistogramCounts100000`. The sample is saturated at `i32::MAX`, as
/// `saturated_cast<int>` does.
pub fn write_system_profile_user_stream(
    histograms: &Histograms,
    payload: &[u8],
    writer: &mut UserStreamWriter<'_>,
) {
    if payload.len() > SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES {
        let bytes_over = payload.len() - SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES;
        record_user_stream_overflow(histograms, bytes_over);
        // Not written: partially written protobufs are discarded by the crash
        // server, so the stream keeps its previous payload.
        return;
    }
    record_user_stream_overflow(histograms, 0);
    writer(SYSTEM_PROFILE_USER_STREAM_TYPE, payload);
}

fn record_user_stream_overflow(histograms: &Histograms, bytes_over: usize) {
    let sample = i32::try_from(bytes_over).unwrap_or(i32::MAX);
    histograms.record(USER_STREAM_OVERFLOW_HISTOGRAM, i64::from(sample));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Case {
        payload_size: usize,
        expect_writer_called: bool,
        expected_overflow_bytes: i64,
    }

    #[test]
    fn scenarios() {
        let cases = [
            Case {
                payload_size: 0,
                expect_writer_called: true,
                expected_overflow_bytes: 0,
            },
            Case {
                payload_size: 256,
                expect_writer_called: true,
                expected_overflow_bytes: 0,
            },
            Case {
                payload_size: SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES,
                expect_writer_called: true,
                expected_overflow_bytes: 0,
            },
            Case {
                payload_size: SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES + 1,
                expect_writer_called: false,
                expected_overflow_bytes: 1,
            },
            Case {
                payload_size: SYSTEM_PROFILE_USER_STREAM_CAPACITY_BYTES + 7232,
                expect_writer_called: false,
                expected_overflow_bytes: 7232,
            },
        ];
        for case in cases {
            let histograms = Histograms::default();
            let payload = vec![b'A'; case.payload_size];
            let mut calls: Vec<(u32, Vec<u8>)> = Vec::new();
            let mut writer = |stream_type: u32, data: &[u8]| {
                calls.push((stream_type, data.to_vec()));
                true
            };
            write_system_profile_user_stream(&histograms, &payload, &mut writer);
            if case.expect_writer_called {
                assert_eq!(calls, vec![(SYSTEM_PROFILE_USER_STREAM_TYPE, payload)]);
            } else {
                assert!(calls.is_empty());
            }
            assert_eq!(
                histograms.samples(USER_STREAM_OVERFLOW_HISTOGRAM),
                vec![case.expected_overflow_bytes]
            );
        }
    }
}

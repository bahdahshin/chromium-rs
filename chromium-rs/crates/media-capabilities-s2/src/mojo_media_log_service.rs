// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/clients/mojo_media_log_service.{h,cc}`.
//!
//! The mojom `MediaLogRecord` holds the native `media::MediaLogRecord` that the
//! type mapping gives, as a [`NativeValue`]. A record whose native value is
//! missing or of another type cannot have been converted, and it is dropped
//! here. The C++ never sees such a value, since the message is rejected.

use chromium_mojom::bindings::NativeValue;
use chromium_mojom::media::mojo::mojom::media_log::MediaLog as MediaLogMojom;
use chromium_mojom::media::mojo::mojom::media_types::MediaLogRecord as MojomMediaLogRecord;
use media_base_s4::media_log_record::MediaLogRecord;
use media_base_s6::media_log::MediaLog;

/// `media::MojoMediaLogService`: the `media.mojom.MediaLog` implementation that
/// hands each record to a [`MediaLog`].
pub struct MojoMediaLogService {
    /// `media_log_`: the log that receives the records.
    media_log: MediaLog,
}

impl MojoMediaLogService {
    /// `MojoMediaLogService::MojoMediaLogService`. The log is required, as the
    /// C++ `DCHECK(media_log_)` asserts.
    pub fn new(media_log: MediaLog) -> Self {
        Self { media_log }
    }
}

impl MediaLogMojom for MojoMediaLogService {
    /// `MojoMediaLogService::AddLogRecord`: copies the record and passes it on.
    fn add_log_record(&self, event: MojomMediaLogRecord) {
        let native: &NativeValue = &event.native;
        if let Some(record) = native.get::<MediaLogRecord>() {
            self.media_log.add_log_record(record.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s4::media_log_record::MediaLogRecordType;
    use media_base_s6::media_log::MediaLogBackend;
    use std::sync::{Arc, Mutex};

    /// Records the records that reach the root log.
    struct RecordingBackend(Arc<Mutex<Vec<MediaLogRecord>>>);

    impl MediaLogBackend for RecordingBackend {
        fn add_log_record_locked(&mut self, record: MediaLogRecord) {
            self.0.lock().expect("lock").push(record);
        }
    }

    #[test]
    fn add_log_record_passes_the_record_on() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let log = MediaLog::with_backend(Box::new(RecordingBackend(Arc::clone(&records))));
        let service = MojoMediaLogService::new(log);

        let record = MediaLogRecord {
            record_type: MediaLogRecordType::MediaStatus,
            ..Default::default()
        };
        service.add_log_record(MojomMediaLogRecord {
            native: NativeValue::new(record.clone()),
        });

        let got = records.lock().expect("lock");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0], record);
    }

    #[test]
    fn record_without_native_value_is_dropped() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let log = MediaLog::with_backend(Box::new(RecordingBackend(Arc::clone(&records))));
        let service = MojoMediaLogService::new(log);

        service.add_log_record(MojomMediaLogRecord::default());

        assert!(records.lock().expect("lock").is_empty());
    }
}

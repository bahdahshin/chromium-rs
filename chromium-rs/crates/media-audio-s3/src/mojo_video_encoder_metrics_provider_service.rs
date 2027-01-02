// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/services/mojo_video_encoder_metrics_provider_service.h`
//! and `.cc`.
//!
//! The service keeps one metrics handler for each encoder id. When a handler
//! is replaced, removed, or the service is dropped, the handler reports a UKM
//! entry through the global recorder (`services_network_s8`'s
//! `ukm_recorder::get`) and UMA samples into the given [`Histograms`].
//!
//! The mojom interface `media.mojom.VideoEncoderMetricsProvider` is not in
//! `chromium-mojom`, so it is the trait [`VideoEncoderMetricsProvider`] here,
//! and `media.mojom.VideoEncoderUseCase` is [`VideoEncoderUseCase`].
//!
//! Where the C++ calls `mojo::ReportBadMessage`, the methods return
//! `Err(BadMessage)`. The binding must then close the pipe. The C++
//! `CHECK(mojo::IsInMessageDispatch())` is not repeated: these methods are
//! only called through the receiver.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s5::encoder_status::{EncoderStatus, EncoderStatusCodes};
use media_base_s8::svc_scalability_mode::SVCScalabilityMode;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;
use ui_gfx_s1::geometry::Size;

/// `media.mojom.VideoEncoderUseCase`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoEncoderUseCase {
    kCastMirroring = 0,
    kMediaRecorder = 1,
    kWebCodecs = 2,
    kWebRTC = 3,
}

/// The message of `mojo::ReportBadMessage`. The binding closes the pipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadMessage(pub String);

/// `media.mojom.VideoEncoderMetricsProvider`. Methods that the C++ reports as a
/// bad message on an unknown encoder id return `Err`.
pub trait VideoEncoderMetricsProvider {
    /// `Initialize`. Replaces any earlier encoder with the same id, and reports
    /// that encoder's metrics.
    fn initialize(
        &self,
        encoder_id: u64,
        encoder_use_case: VideoEncoderUseCase,
        codec_profile: VideoCodecProfile,
        encode_size: Size,
        is_hardware_encoder: bool,
        svc_mode: SVCScalabilityMode,
    );
    /// `SetEncodedFrameCount`.
    fn set_encoded_frame_count(
        &self,
        encoder_id: u64,
        num_encoded_frames: u64,
    ) -> Result<(), BadMessage>;
    /// `SetError`. A status that is OK is ignored.
    fn set_error(&self, encoder_id: u64, status: &EncoderStatus) -> Result<(), BadMessage>;
    /// `Complete`. Reports the encoder's metrics and forgets the encoder.
    fn complete(&self, encoder_id: u64) -> Result<(), BadMessage>;
}

/// The maximum width and height that UKM reports, and the cap of the area.
const K_MAX_RESOLUTION_BUCKET: i32 = 8200;

/// `EncoderMetricsHandler`. Reports its metrics when it is dropped.
struct EncoderMetricsHandler {
    source_id: SourceId,
    encoder_use_case: VideoEncoderUseCase,
    codec_profile: VideoCodecProfile,
    encode_size: Size,
    is_hardware_encoder: bool,
    svc_mode: SVCScalabilityMode,
    encoder_status: EncoderStatus,
    num_encoded_frames: u64,
    histograms: Histograms,
}

impl EncoderMetricsHandler {
    fn new(
        source_id: SourceId,
        encoder_use_case: VideoEncoderUseCase,
        codec_profile: VideoCodecProfile,
        encode_size: Size,
        is_hardware_encoder: bool,
        svc_mode: SVCScalabilityMode,
        histograms: Histograms,
    ) -> Self {
        Self {
            source_id,
            encoder_use_case,
            codec_profile,
            encode_size,
            is_hardware_encoder,
            svc_mode,
            encoder_status: EncoderStatus::default(),
            num_encoded_frames: 0,
            histograms,
        }
    }

    fn set_encoded_frame_count(&mut self, num_encoded_frames: u64) {
        self.num_encoded_frames = num_encoded_frames;
    }

    /// `SetError`. Keeps the first error.
    fn set_error(&mut self, status: &EncoderStatus) {
        assert!(!status.is_ok(), "SetError with an OK status");
        if self.encoder_status.is_ok() {
            self.encoder_status = status.clone();
        }
    }

    /// The value of the status code for the histograms and UKM. An OK status
    /// has the OK code.
    fn status_code(&self) -> i64 {
        // `code()` is `None` only if the traits have no code for the status,
        // which does not happen for `EncoderStatusCodes`.
        self.encoder_status
            .code()
            .map_or(-1, |code: EncoderStatusCodes| i64::from(code as u16))
    }

    fn report_ukm(&self) {
        let Some(recorder) = ukm_recorder::get() else {
            return;
        };
        let mut builder = UkmEntryBuilder::new(self.source_id, "Media.VideoEncoderMetrics");
        builder.set_metric("UseCase", self.encoder_use_case as i64);
        builder.set_metric("Profile", i64::from(self.codec_profile as i32));
        builder.set_metric("SVCMode", self.svc_mode as i64);
        builder.set_metric("IsHardware", i64::from(self.is_hardware_encoder));
        builder.set_metric(
            "Width",
            i64::from((self.encode_size.width() / 100 * 100).min(K_MAX_RESOLUTION_BUCKET)),
        );
        builder.set_metric(
            "Height",
            i64::from((self.encode_size.height() / 100 * 100).min(K_MAX_RESOLUTION_BUCKET)),
        );
        builder.set_metric("Status", self.status_code());

        // The number of encoded frames is bucketed per 100. Any count from 1 to
        // 99 is reported as 1, so that it differs from "Initialize() only".
        let num_encoded_frames = if self.num_encoded_frames == 0 {
            0
        } else {
            (self.num_encoded_frames / 100 * 100).max(1)
        };
        builder.set_metric("NumEncodedFrames", num_encoded_frames as i64);
        builder.record(Some(recorder.as_ref()));
    }

    /// `UseCaseStr`. Every enum value has a name.
    fn use_case_str(&self) -> &'static str {
        match self.encoder_use_case {
            VideoEncoderUseCase::kCastMirroring => "CastMirroring",
            VideoEncoderUseCase::kMediaRecorder => "MediaRecorder",
            VideoEncoderUseCase::kWebCodecs => "WebCodecs",
            VideoEncoderUseCase::kWebRTC => "WebRTC",
        }
    }

    fn report_uma(&self) {
        let uma_prefix = format!(
            "Media.VideoEncoder.{}.{}.",
            self.use_case_str(),
            if self.is_hardware_encoder { "HW" } else { "SW" }
        );
        let h = &self.histograms;
        h.record(
            &format!("{uma_prefix}Profile"),
            i64::from(self.codec_profile as i32),
        );
        h.record(&format!("{uma_prefix}SVC"), self.svc_mode as i64);
        h.record(
            &format!("{uma_prefix}Width"),
            i64::from(self.encode_size.width()),
        );
        h.record(
            &format!("{uma_prefix}Height"),
            i64::from(self.encode_size.height()),
        );

        // The area is limited to the square of the bucket, and divided by 100.
        let max_area = K_MAX_RESOLUTION_BUCKET * K_MAX_RESOLUTION_BUCKET;
        let area = self.encode_size.get_checked_area().unwrap_or(max_area);
        let reported_area = area.min(max_area) / 100;
        h.record(&format!("{uma_prefix}Area"), i64::from(reported_area));
        h.record(&format!("{uma_prefix}Status"), self.status_code());
        // The C++ passes the uint64 count as an `int`, so it is truncated.
        let frames = i64::from(self.num_encoded_frames as i32);
        h.record(&format!("{uma_prefix}Frames"), frames);
    }
}

impl Drop for EncoderMetricsHandler {
    fn drop(&mut self) {
        self.report_ukm();
        self.report_uma();
    }
}

/// `MojoVideoEncoderMetricsProviderService`.
pub struct MojoVideoEncoderMetricsProviderService {
    source_id: SourceId,
    histograms: Histograms,
    encoders: RefCell<BTreeMap<u64, EncoderMetricsHandler>>,
}

impl MojoVideoEncoderMetricsProviderService {
    /// `Create`. Binds a new service to `receiver`. The service lives as long
    /// as the returned [`Receiver`], which plays the part of the self-owned
    /// receiver. Its UMA samples go to `histograms`.
    pub fn create(
        source_id: SourceId,
        histograms: Histograms,
        receiver: PendingReceiver<dyn VideoEncoderMetricsProvider>,
    ) -> Receiver<dyn VideoEncoderMetricsProvider> {
        let service: Rc<dyn VideoEncoderMetricsProvider> =
            Rc::new(Self::new(source_id, histograms));
        receiver.bind(service)
    }

    fn new(source_id: SourceId, histograms: Histograms) -> Self {
        Self {
            source_id,
            histograms,
            encoders: RefCell::new(BTreeMap::new()),
        }
    }

    /// The number of encoders that have not completed.
    pub fn encoder_count(&self) -> usize {
        self.encoders.borrow().len()
    }
}

fn unknown_encoder(encoder_id: u64) -> BadMessage {
    BadMessage(format!("Unknown encoder id: {encoder_id}"))
}

impl VideoEncoderMetricsProvider for MojoVideoEncoderMetricsProviderService {
    fn initialize(
        &self,
        encoder_id: u64,
        encoder_use_case: VideoEncoderUseCase,
        codec_profile: VideoCodecProfile,
        encode_size: Size,
        is_hardware_encoder: bool,
        svc_mode: SVCScalabilityMode,
    ) {
        let handler = EncoderMetricsHandler::new(
            self.source_id,
            encoder_use_case,
            codec_profile,
            encode_size,
            is_hardware_encoder,
            svc_mode,
            self.histograms.clone(),
        );
        // The C++ erases the old handler first, which reports its metrics. The
        // returned old handler is dropped after the borrow ends.
        let old = self.encoders.borrow_mut().insert(encoder_id, handler);
        drop(old);
    }

    fn set_encoded_frame_count(
        &self,
        encoder_id: u64,
        num_encoded_frames: u64,
    ) -> Result<(), BadMessage> {
        let mut encoders = self.encoders.borrow_mut();
        let handler = encoders
            .get_mut(&encoder_id)
            .ok_or_else(|| unknown_encoder(encoder_id))?;
        handler.set_encoded_frame_count(num_encoded_frames);
        Ok(())
    }

    fn set_error(&self, encoder_id: u64, status: &EncoderStatus) -> Result<(), BadMessage> {
        if status.is_ok() {
            // Nothing to do. Success is reported by `complete`.
            return Ok(());
        }
        let mut encoders = self.encoders.borrow_mut();
        let handler = encoders
            .get_mut(&encoder_id)
            .ok_or_else(|| unknown_encoder(encoder_id))?;
        handler.set_error(status);
        Ok(())
    }

    fn complete(&self, encoder_id: u64) -> Result<(), BadMessage> {
        let removed = self.encoders.borrow_mut().remove(&encoder_id);
        match removed {
            // Dropping the handler reports its metrics.
            Some(handler) => {
                drop(handler);
                Ok(())
            }
            None => Err(unknown_encoder(encoder_id)),
        }
    }
}

#[cfg(test)]
mod tests;

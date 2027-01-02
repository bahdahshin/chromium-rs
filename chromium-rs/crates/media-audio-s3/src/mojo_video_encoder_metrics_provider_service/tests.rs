// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `mojo_video_encoder_metrics_provider_service_unittest.cc`.
//!
//! The C++ tests bind a `mojo::Remote` and run the message loop. Most tests
//! here call the service directly, which is the same code, with the same
//! results. The test `create_binds_receiver_and_reports_on_disconnect` uses the
//! pipe and the task queue as well.

use super::*;

use std::collections::BTreeSet;

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::pipe;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry as RecordedEntry;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_recorder::{
    get_new_source_id, set_delegating_recorder, AppType, Observer, UkmRecorder,
};
use services_tracing_s4::ukm_source::NavigationData;
use url_s2::gurl::GURL;

const ENTRY_NAME: &str = "Media.VideoEncoderMetrics";

/// Stands in for `ukm::TestAutoSetUkmRecorder`: it keeps the entries that the
/// service adds, and is the recorder of this thread while it lives.
#[derive(Default)]
struct FakeUkmRecorder {
    observers: ObserverList<dyn Observer>,
    entries: RefCell<Vec<RecordedEntry>>,
}

impl FakeUkmRecorder {
    /// `GetEntriesByName`.
    fn entries_by_name(&self, name: &str) -> Vec<RecordedEntry> {
        let hash = hash_metric_name(name);
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.event_hash == hash)
            .cloned()
            .collect()
    }
}

impl UkmRecorder for FakeUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn add_entry(&self, entry: Box<RecordedEntry>) {
        self.entries.borrow_mut().push(*entry);
    }

    fn record_web_dx_features(
        &self,
        _source_id: SourceId,
        _features: &BTreeSet<i32>,
        _max_feature_value: usize,
    ) {
    }

    fn update_source_url(&self, _source_id: SourceId, _url: &GURL) {}

    fn update_app_url(&self, _source_id: SourceId, _url: &GURL, _app_type: AppType) {}

    fn record_navigation(&self, _source_id: SourceId, _navigation_data: &NavigationData) {}

    fn mark_source_for_deletion(&self, _source_id: SourceId) {}
}

/// The test fixture: a recorder that is set for this thread, and the UMA
/// samples of the service.
struct Fixture {
    recorder: Rc<FakeUkmRecorder>,
    histograms: Histograms,
    source_id: SourceId,
}

impl Fixture {
    fn new() -> Self {
        let recorder = Rc::new(FakeUkmRecorder::default());
        set_delegating_recorder(Some(recorder.clone() as Rc<dyn UkmRecorder>));
        // The C++ test also calls `UpdateSourceURL` with `K_TEST_URL`. The
        // fake ignores URLs, so that call is left out.
        let source_id = get_new_source_id();
        Self {
            recorder,
            histograms: Histograms::default(),
            source_id,
        }
    }

    /// `Create(kTestURL)` of the C++ test, without the pipe.
    fn service(&self) -> MojoVideoEncoderMetricsProviderService {
        MojoVideoEncoderMetricsProviderService::new(self.source_id, self.histograms.clone())
    }

    fn entries(&self) -> Vec<RecordedEntry> {
        self.recorder.entries_by_name(ENTRY_NAME)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        set_delegating_recorder(None);
    }
}

fn metric(entry: &RecordedEntry, name: &str) -> Option<i64> {
    entry.metrics.get(&hash_metric_name(name)).copied()
}

/// `EXPECT_UKM(name, value)`.
fn expect_ukm(entry: &RecordedEntry, name: &str, value: i64) {
    assert_eq!(Some(value), metric(entry, name), "metric {name}");
}

/// `EXPECT_UMA(name, value)`: the histogram has exactly one sample, `value`.
fn expect_uma(histograms: &Histograms, name: &str, value: i64) {
    assert_eq!(vec![value], histograms.samples(name), "histogram {name}");
}

fn status(code: EncoderStatusCodes) -> EncoderStatus {
    EncoderStatus::from_code(code)
}

/// The arguments of `Initialize` that most tests pass.
#[derive(Clone, Copy)]
struct InitArgs {
    encoder_id: u64,
    use_case: VideoEncoderUseCase,
    profile: VideoCodecProfile,
    size: Size,
    is_hardware: bool,
    svc_mode: SVCScalabilityMode,
}

fn default_init(encoder_id: u64) -> InitArgs {
    InitArgs {
        encoder_id,
        use_case: VideoEncoderUseCase::kWebRTC,
        profile: VideoCodecProfile::Vp9Profile0,
        size: Size::new(1200, 700),
        is_hardware: true,
        svc_mode: SVCScalabilityMode::L1T3,
    }
}

fn initialize(service: &MojoVideoEncoderMetricsProviderService, args: InitArgs) {
    service.initialize(
        args.encoder_id,
        args.use_case,
        args.profile,
        args.size,
        args.is_hardware,
        args.svc_mode,
    );
}

/// Checks the UKM entry that the default `Initialize` makes, with the size of
/// `size`, and the given status and frame count.
fn expect_default_entry(
    entry: &RecordedEntry,
    args: InitArgs,
    num_encoded_frames: i64,
    status_code: EncoderStatusCodes,
) {
    expect_ukm(entry, "Height", i64::from(args.size.height() / 100 * 100));
    expect_ukm(entry, "IsHardware", i64::from(args.is_hardware));
    expect_ukm(entry, "NumEncodedFrames", num_encoded_frames);
    expect_ukm(entry, "Profile", args.profile as i64);
    expect_ukm(entry, "Status", status_code as i64);
    expect_ukm(entry, "SVCMode", args.svc_mode as i64);
    expect_ukm(entry, "UseCase", args.use_case as i64);
    expect_ukm(entry, "Width", i64::from(args.size.width() / 100 * 100));
}

#[test]
fn create_no_ukm_report() {
    let fixture = Fixture::new();
    let service = fixture.service();
    drop(service);
    assert!(fixture.entries().is_empty());
}

#[test]
fn create_and_initialize_report_ukm() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = default_init(0);
    initialize(&service, args);
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    let entry = &entries[0];
    expect_ukm(entry, "Height", 700);
    expect_ukm(entry, "IsHardware", 1);
    expect_ukm(entry, "NumEncodedFrames", 0);
    expect_ukm(entry, "Profile", VideoCodecProfile::Vp9Profile0 as i64);
    expect_ukm(entry, "Status", EncoderStatusCodes::Ok as i64);
    expect_ukm(entry, "SVCMode", SVCScalabilityMode::L1T3 as i64);
    expect_ukm(entry, "UseCase", VideoEncoderUseCase::kWebRTC as i64);
    expect_ukm(entry, "Width", 1200);
}

#[test]
fn create_and_initialize_and_complete_report_ukm() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = default_init(0);
    initialize(&service, args);
    assert_eq!(Ok(()), service.complete(0));
    // The entry is reported by `complete`, before the service is dropped.
    assert_eq!(1, fixture.entries().len());
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(&entries[0], args, 0, EncoderStatusCodes::Ok);
}

#[test]
fn create_and_initialize_and_set_small_number_encoded_frame_count_report_ukm_with_one_bucket() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = default_init(0);
    initialize(&service, args);
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 10));
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(&entries[0], args, 1, EncoderStatusCodes::Ok);
}

/// The combinations of the `INSTANTIATE_TEST_SUITE_P` of the C++ test.
fn parameter_cases() -> Vec<(
    u64,
    VideoEncoderUseCase,
    VideoCodecProfile,
    Size,
    bool,
    SVCScalabilityMode,
    EncoderStatusCodes,
)> {
    let mut cases = Vec::new();
    for encoder_id in [12u64, 100] {
        for use_case in [
            VideoEncoderUseCase::kCastMirroring,
            VideoEncoderUseCase::kMediaRecorder,
            VideoEncoderUseCase::kWebCodecs,
            VideoEncoderUseCase::kWebRTC,
        ] {
            for profile in [
                VideoCodecProfile::H264Main,
                VideoCodecProfile::Vp8Any,
                VideoCodecProfile::Vp9Profile0,
                VideoCodecProfile::Av1ProfileHigh,
            ] {
                for size in [Size::new(640, 360), Size::new(1280, 720)] {
                    for is_hardware in [false, true] {
                        for svc_mode in [SVCScalabilityMode::L1T1, SVCScalabilityMode::L3T3Key] {
                            for code in [
                                EncoderStatusCodes::Ok,
                                EncoderStatusCodes::EncoderFailedEncode,
                            ] {
                                cases.push((
                                    encoder_id,
                                    use_case,
                                    profile,
                                    size,
                                    is_hardware,
                                    svc_mode,
                                    code,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    cases
}

#[test]
fn create_and_initialize_and_set_encoded_frame_count_report_ukm() {
    for (encoder_id, use_case, profile, size, is_hardware, svc_mode, code) in parameter_cases() {
        let fixture = Fixture::new();
        let service = fixture.service();
        let args = InitArgs {
            encoder_id,
            use_case,
            profile,
            size,
            is_hardware,
            svc_mode,
        };
        initialize(&service, args);
        assert_eq!(Ok(()), service.set_encoded_frame_count(encoder_id, 100));
        if code != EncoderStatusCodes::Ok {
            assert_eq!(Ok(()), service.set_error(encoder_id, &status(code)));
        }
        drop(service);

        let entries = fixture.entries();
        assert_eq!(1, entries.len());
        expect_default_entry(&entries[0], args, 100, code);
    }
}

#[test]
fn create_and_initialize_and_set_encoded_frame_count_report_uma() {
    for (encoder_id, use_case, profile, size, is_hardware, svc_mode, code) in parameter_cases() {
        let fixture = Fixture::new();
        let service = fixture.service();
        initialize(
            &service,
            InitArgs {
                encoder_id,
                use_case,
                profile,
                size,
                is_hardware,
                svc_mode,
            },
        );
        assert_eq!(Ok(()), service.set_encoded_frame_count(encoder_id, 100));
        if code != EncoderStatusCodes::Ok {
            assert_eq!(Ok(()), service.set_error(encoder_id, &status(code)));
        }
        drop(service);

        let mut uma_prefix = String::from("Media.VideoEncoder.");
        uma_prefix += match use_case {
            VideoEncoderUseCase::kCastMirroring => "CastMirroring.",
            VideoEncoderUseCase::kMediaRecorder => "MediaRecorder.",
            VideoEncoderUseCase::kWebCodecs => "WebCodecs.",
            VideoEncoderUseCase::kWebRTC => "WebRTC.",
        };
        uma_prefix += if is_hardware { "HW." } else { "SW." };
        let h = &fixture.histograms;
        expect_uma(h, &format!("{uma_prefix}Profile"), profile as i64);
        expect_uma(h, &format!("{uma_prefix}SVC"), svc_mode as i64);
        expect_uma(h, &format!("{uma_prefix}Width"), i64::from(size.width()));
        expect_uma(h, &format!("{uma_prefix}Height"), i64::from(size.height()));

        let max_resolution_bucket = 8200;
        let max_area = max_resolution_bucket * max_resolution_bucket;
        let expected_area = size.get_checked_area().unwrap_or(max_area).min(max_area) / 100;
        expect_uma(h, &format!("{uma_prefix}Area"), i64::from(expected_area));
        expect_uma(h, &format!("{uma_prefix}Status"), code as i64);
    }
}

#[test]
fn initialize_with_verify_large_resolution_report_capped_resolution_ukm() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = InitArgs {
        size: Size::new(15360, 8640),
        ..default_init(0)
    };
    initialize(&service, args);
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 100));
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    let entry = &entries[0];
    expect_ukm(entry, "Height", 8200);
    expect_ukm(entry, "IsHardware", 1);
    expect_ukm(entry, "NumEncodedFrames", 100);
    expect_ukm(entry, "Profile", VideoCodecProfile::Vp9Profile0 as i64);
    expect_ukm(entry, "Status", EncoderStatusCodes::Ok as i64);
    expect_ukm(entry, "SVCMode", SVCScalabilityMode::L1T3 as i64);
    expect_ukm(entry, "UseCase", VideoEncoderUseCase::kWebRTC as i64);
    expect_ukm(entry, "Width", 8200);
    expect_uma(
        &fixture.histograms,
        "Media.VideoEncoder.WebRTC.HW.Area",
        672_400,
    );
}

#[test]
fn initialize_with_very_large_resolution_report_capped_area_uma() {
    let fixture = Fixture::new();
    let service = fixture.service();
    // 100000 * 100000 does not fit in an `int`.
    initialize(
        &service,
        InitArgs {
            size: Size::new(100_000, 100_000),
            ..default_init(0)
        },
    );
    drop(service);

    // The C++ computes `kMaxResolutionBucket * kMaxResolutionBucket / 100`.
    let max_area = 8200 * 8200 / 100;
    expect_uma(
        &fixture.histograms,
        "Media.VideoEncoder.WebRTC.HW.Area",
        i64::from(max_area),
    );
}

#[test]
fn call_set_encoded_frame_counts_report_ukm_with_the_last_encoded_frame_count() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = InitArgs {
        size: Size::new(1920, 1080),
        ..default_init(0)
    };
    initialize(&service, args);
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 100));
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 200));
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 300));
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(&entries[0], args, 300, EncoderStatusCodes::Ok);
}

#[test]
fn create_and_initialize_and_call_set_errors_report_ukm_with_the_first_error() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = InitArgs {
        size: Size::new(1920, 1080),
        ..default_init(0)
    };
    initialize(&service, args);
    let mojo_error = status(EncoderStatusCodes::EncoderMojoConnectionError);
    assert_eq!(Ok(()), service.set_error(0, &mojo_error));
    assert_eq!(
        Ok(()),
        service.set_error(0, &status(EncoderStatusCodes::EncoderFailedEncode))
    );
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(
        &entries[0],
        args,
        0,
        EncoderStatusCodes::EncoderMojoConnectionError,
    );
}

#[test]
fn call_error_and_no_call_set_encoded_frames_count_report_ukm_with_the_first_error() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = InitArgs {
        size: Size::new(1920, 1080),
        ..default_init(0)
    };
    initialize(&service, args);
    assert_eq!(
        Ok(()),
        service.set_error(0, &status(EncoderStatusCodes::EncoderMojoConnectionError))
    );
    assert_eq!(
        Ok(()),
        service.set_error(0, &status(EncoderStatusCodes::EncoderFailedEncode))
    );
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(
        &entries[0],
        args,
        0,
        EncoderStatusCodes::EncoderMojoConnectionError,
    );
}

#[test]
fn call_set_encoded_frame_counts_and_set_error_report_ukm_with_the_first_error_and_the_last_encoded_frame_count(
) {
    let fixture = Fixture::new();
    let service = fixture.service();
    let args = InitArgs {
        size: Size::new(1920, 1080),
        ..default_init(0)
    };
    initialize(&service, args);
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 100));
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 200));
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 300));
    assert_eq!(
        Ok(()),
        service.set_error(0, &status(EncoderStatusCodes::EncoderFailedEncode))
    );
    assert_eq!(
        Ok(()),
        service.set_error(0, &status(EncoderStatusCodes::EncoderIllegalState))
    );
    assert_eq!(Ok(()), service.set_encoded_frame_count(0, 400));
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(
        &entries[0],
        args,
        400,
        EncoderStatusCodes::EncoderFailedEncode,
    );
}

#[test]
fn create_and_two_initialize_and_set_encoded_frame_counts_report_two_ukms() {
    struct MetricsCase {
        use_case: VideoEncoderUseCase,
        profile: VideoCodecProfile,
        size: Size,
        is_hardware: bool,
        svc_mode: SVCScalabilityMode,
        code: EncoderStatusCodes,
        num_encoded_frames: u64,
    }
    let metrics_cases = [
        MetricsCase {
            use_case: VideoEncoderUseCase::kWebRTC,
            profile: VideoCodecProfile::Vp9Profile0,
            size: Size::new(600, 300),
            is_hardware: true,
            svc_mode: SVCScalabilityMode::L2T3Key,
            code: EncoderStatusCodes::EncoderIllegalState,
            num_encoded_frames: 100,
        },
        MetricsCase {
            use_case: VideoEncoderUseCase::kMediaRecorder,
            profile: VideoCodecProfile::H264High,
            size: Size::new(1200, 700),
            is_hardware: true,
            svc_mode: SVCScalabilityMode::L2T3Key,
            code: EncoderStatusCodes::Ok,
            num_encoded_frames: 300,
        },
    ];

    let fixture = Fixture::new();
    let service = fixture.service();
    for metrics in &metrics_cases {
        initialize(
            &service,
            InitArgs {
                encoder_id: 0,
                use_case: metrics.use_case,
                profile: metrics.profile,
                size: metrics.size,
                is_hardware: metrics.is_hardware,
                svc_mode: metrics.svc_mode,
            },
        );
        assert_eq!(
            Ok(()),
            service.set_encoded_frame_count(0, metrics.num_encoded_frames)
        );
        if metrics.code != EncoderStatusCodes::Ok {
            assert_eq!(Ok(()), service.set_error(0, &status(metrics.code)));
        }
    }
    drop(service);

    let entries = fixture.entries();
    assert_eq!(metrics_cases.len(), entries.len());
    for (entry, metrics) in entries.iter().zip(&metrics_cases) {
        expect_ukm(entry, "Height", i64::from(metrics.size.height()));
        expect_ukm(entry, "IsHardware", i64::from(metrics.is_hardware));
        expect_ukm(entry, "NumEncodedFrames", metrics.num_encoded_frames as i64);
        expect_ukm(entry, "Profile", metrics.profile as i64);
        expect_ukm(entry, "Status", metrics.code as i64);
        expect_ukm(entry, "SVCMode", metrics.svc_mode as i64);
        expect_ukm(entry, "UseCase", metrics.use_case as i64);
        expect_ukm(entry, "Width", i64::from(metrics.size.width()));
    }
}

#[test]
fn handle_two_encoders() {
    struct MetricsCase {
        encoder_id: u64,
        use_case: VideoEncoderUseCase,
        profile: VideoCodecProfile,
        size: Size,
        is_hardware: bool,
        svc_mode: SVCScalabilityMode,
        code: EncoderStatusCodes,
        num_encoded_frames: u64,
    }
    let metrics_cases = [
        MetricsCase {
            encoder_id: 0,
            use_case: VideoEncoderUseCase::kWebRTC,
            profile: VideoCodecProfile::Vp9Profile0,
            size: Size::new(600, 300),
            is_hardware: true,
            svc_mode: SVCScalabilityMode::L2T3Key,
            code: EncoderStatusCodes::EncoderIllegalState,
            num_encoded_frames: 100,
        },
        MetricsCase {
            encoder_id: 1,
            use_case: VideoEncoderUseCase::kMediaRecorder,
            profile: VideoCodecProfile::H264High,
            size: Size::new(1200, 700),
            is_hardware: true,
            svc_mode: SVCScalabilityMode::L2T3Key,
            code: EncoderStatusCodes::Ok,
            num_encoded_frames: 300,
        },
    ];

    let fixture = Fixture::new();
    let service = fixture.service();
    for metrics in &metrics_cases {
        initialize(
            &service,
            InitArgs {
                encoder_id: metrics.encoder_id,
                use_case: metrics.use_case,
                profile: metrics.profile,
                size: metrics.size,
                is_hardware: metrics.is_hardware,
                svc_mode: metrics.svc_mode,
            },
        );
    }
    for metrics in &metrics_cases {
        assert_eq!(
            Ok(()),
            service.set_encoded_frame_count(metrics.encoder_id, metrics.num_encoded_frames)
        );
    }
    for metrics in &metrics_cases {
        if metrics.code != EncoderStatusCodes::Ok {
            assert_eq!(
                Ok(()),
                service.set_error(metrics.encoder_id, &status(metrics.code))
            );
        }
    }
    for metrics in &metrics_cases {
        assert_eq!(Ok(()), service.complete(metrics.encoder_id));
    }
    drop(service);

    let entries = fixture.entries();
    assert_eq!(metrics_cases.len(), entries.len());
    for (entry, metrics) in entries.iter().zip(&metrics_cases) {
        expect_ukm(entry, "Height", i64::from(metrics.size.height()));
        expect_ukm(entry, "IsHardware", i64::from(metrics.is_hardware));
        expect_ukm(entry, "NumEncodedFrames", metrics.num_encoded_frames as i64);
        expect_ukm(entry, "Profile", metrics.profile as i64);
        expect_ukm(entry, "Status", metrics.code as i64);
        expect_ukm(entry, "SVCMode", metrics.svc_mode as i64);
        expect_ukm(entry, "UseCase", metrics.use_case as i64);
        expect_ukm(entry, "Width", i64::from(metrics.size.width()));
    }
}

#[test]
fn ignore_unknown_encoder_ids() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let known_encoder_id = 123;
    let unknown_encoder_id = 321;
    let args = InitArgs {
        encoder_id: known_encoder_id,
        size: Size::new(1200, 700),
        ..default_init(known_encoder_id)
    };
    initialize(&service, args);

    // The C++ reports a bad message for each of these. The binding closes
    // the pipe on it, and the metrics are not changed.
    let unknown = BadMessage(format!("Unknown encoder id: {unknown_encoder_id}"));
    assert_eq!(
        Err(unknown.clone()),
        service.set_encoded_frame_count(unknown_encoder_id, 100)
    );
    assert_eq!(
        Err(unknown.clone()),
        service.set_error(
            unknown_encoder_id,
            &status(EncoderStatusCodes::EncoderFailedEncode)
        )
    );
    assert_eq!(Err(unknown), service.complete(unknown_encoder_id));
    assert_eq!(Ok(()), service.complete(known_encoder_id));

    // The encoder is gone after `complete`, so this is a bad message too.
    let gone = BadMessage(format!("Unknown encoder id: {known_encoder_id}"));
    assert_eq!(
        Err(gone),
        service.set_error(
            known_encoder_id,
            &status(EncoderStatusCodes::EncoderFailedEncode)
        )
    );
    drop(service);

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(&entries[0], args, 0, EncoderStatusCodes::Ok);
}

#[test]
fn create_binds_receiver_and_reports_on_disconnect() {
    let fixture = Fixture::new();
    let queue = TaskQueue::default();
    let (remote, receiver) = pipe::<dyn VideoEncoderMetricsProvider>(&queue);
    let bound = MojoVideoEncoderMetricsProviderService::create(
        fixture.source_id,
        fixture.histograms.clone(),
        receiver,
    );
    let remote = remote.bind();
    let args = default_init(0);
    remote.call(move |provider| {
        provider.initialize(
            args.encoder_id,
            args.use_case,
            args.profile,
            args.size,
            args.is_hardware,
            args.svc_mode,
        );
    });
    queue.run_until_idle();
    assert!(fixture.entries().is_empty());

    // Dropping the remote is the disconnect, as in `provider.reset()`. The
    // receiver ends when the pipe does.
    drop(remote);
    queue.run_until_idle();
    drop(bound);
    queue.run_until_idle();

    let entries = fixture.entries();
    assert_eq!(1, entries.len());
    expect_default_entry(&entries[0], args, 0, EncoderStatusCodes::Ok);
}

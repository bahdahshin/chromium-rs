// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/url_request`, and of the media files
//! that it uses: the audio device names, the video encoder information and the
//! video encode accelerator interface.
//!
//! C++ files covered:
//!
//! - `media/audio/audio_device_description.h` and
//!   `media/audio/audio_device_description.cc` as [`audio_device_description`]
//! - `media/video/video_encoder_info.h` and `media/video/video_encoder_info.cc`
//!   as [`video_encoder_info`]
//! - `media/video/video_encode_accelerator.h` and
//!   `media/video/video_encode_accelerator.cc` as [`video_encode_accelerator`],
//!   for the Linux side
//! - `net/url_request/url_request_http_transaction_factory_override.h` and
//!   `net/url_request/url_request_http_transaction_factory_override.cc` as
//!   [`url_request_http_transaction_factory_override`]
//! - `net/url_request/url_request_context_builder.h` and
//!   `net/url_request/url_request_context_builder.cc` as
//!   [`url_request_context_builder`], only in part. See "Not ported".
//!
//! ## Not ported
//!
//! - `URLRequestContextBuilder::Build()`, `CreateProxyResolutionService()`
//!   and `SetHttpNetworkSessionComponents()`. They build a `URLRequestContext`,
//!   and the Rust `URLRequestContext` is not ported. The file
//!   `url_request_context_builder.cc` is therefore not ported.
//! - The builder's setters for components that have no Rust type yet:
//!   `set_network_quality_estimator`, `SetHttpAuthHandlerFactory` (the trait
//!   has a lifetime), `SetCookieStore` (no `CookieStore` trait),
//!   `SetProtocolHandler` (the handler type is generic over the request and
//!   the job), `set_reporting_policy` (`ReportingPolicy` is not ported),
//!   `set_reporting_service`, `set_persistent_reporting_and_nel_store`,
//!   `set_prepare_upload_request_callback`, `set_network_error_logging_enabled`,
//!   `SetNetworkErrorLoggingServiceForTesting`, `SetHttpTransactionFactoryForTesting`,
//!   `SetWrapHttpNetworkLayerCallback` (the factory types are generic),
//!   the device-bound session setters, `set_unexportable_key_service`,
//!   `set_host_resolver_manager`, `set_host_resolver_factory`, and
//!   `BindToNetwork` (its options type is generic over the DNS configuration).
//!   Each of them is marked `missing` in `PORTED.tsv`.
//! - `HttpCacheParams::file_operations_factory` and
//!   `HttpCacheParams::app_status_listener_getter` (Android). The other fields
//!   of `HttpCacheParams` are ported.
//! - `set_network_delegate()` returns a raw pointer to the stored delegate in
//!   C++. The Rust version stores the delegate and returns nothing.
//! - The `DnsPlatformAttemptFactory` default. The Rust builder has no default.
//! - The `base::FeatureList` checks in `Build()` (`kHttpCacheNoVarySearch`).
//! - Tests: `net/url_request/url_request_context_builder_unittest.cc` builds
//!   contexts, so it is not ported.
//! - `media/audio/audio_device_description_unittest.cc`: the tests for
//!   `GetCommunicationsDeviceName` is only compiled on Windows, so it is not
//!   ported. The application loopback test is ported for the cases that are
//!   compiled on every system. Its Windows and macOS cases are not ported.
//!   The other tests are ported.
//!
//! ## Differences from the C++
//!
//! - The localized names of the default and communications audio devices come
//!   from `media/base/localized_strings.h`, which is not ported. Functions
//!   that need them take a [`audio_device_description::LocalizedAudioStrings`].
//! - `AudioDeviceDescription::GetCommunicationsDeviceName()` is `NOTREACHED()`
//!   on Linux in C++. The Rust version asks the `LocalizedAudioStrings`, and
//!   the caller decides what to return there.
//! - Device names are `&str` and `String`, not byte strings. C++ names may
//!   hold any bytes, so the Rust callers must pass UTF-8.
//! - `VideoEncodeAccelerator` takes `BitstreamBuffer`, `CommandBufferHelper`
//!   and the GPU task runner as associated types, since their files are not
//!   ported. `Initialize()` takes the client as an `Rc`. Encoder clients take
//!   `&self`, so they keep their own state behind a `RefCell` or `Cell`.
//! - `VideoEncodeAccelerator::IsGpuFrameResizeSupported()` returns the Linux
//!   answer, `false`, as the trait default. The C++ returns `true` on ChromeOS
//!   and Windows, and the ChromeOS side is not ported. The row is `missing` in
//!   `PORTED.tsv`.
//! - The C++ `default_delete<VideoEncodeAccelerator>` calls `Destroy()`. The
//!   Rust version is [`video_encode_accelerator::delete_video_encode_accelerator`].
//! - `VideoEncodeAccelerator::Encode` has two overloads in C++. The Rust trait
//!   has `encode` and `encode_with_options`. Likewise for
//!   `RequestEncodingParametersChange`, which has
//!   `request_encoding_parameters_change_allocation` for the allocation form.
//! - `HttpTransactionFactoryHandle` is an `Rc`. Its factory is a `Weak` pointer
//!   to a `RefCell`, because the owner keeps the factory alive. The
//!   `HttpTransactionFactoryOverride` is attached to a request through the
//!   [`url_request_http_transaction_factory_override::UserDataStore`] trait,
//!   since the Rust `URLRequest` has no user data yet.

pub mod audio_device_description;
pub mod url_request_context_builder;
pub mod url_request_http_transaction_factory_override;
pub mod video_encode_accelerator;
pub mod video_encoder_info;

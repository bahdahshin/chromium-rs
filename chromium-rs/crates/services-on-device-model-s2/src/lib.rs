// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of one slice of Chromium's on-device model,
//! WebNN ORT, Perfetto and serial code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/on_device_model/decision/laya_query_adapter.{h,cc}`: module
//!   [`laya_query_adapter`].
//! - `services/on_device_model/ml/performance_class.{h,cc}`: module
//!   [`performance_class`].
//! - `services/webnn/ort/logging.{h,cc}`: module [`logging`].
//! - `services/device/serial/serial_io_handler.{h,cc}`: module
//!   [`serial_io_handler`], the base class of the platform serial handlers.
//! - `services/tracing/perfetto/perfetto_service.{h,cc}`: module
//!   [`perfetto_service`].
//!
//! ## Not ported
//!
//! - `services/device/serial/serial_io_handler_posix.{h,cc}`: the Linux
//!   subclass of `SerialIoHandler`, with the file descriptor watcher and
//!   termios. Its `.cc` is in no slice. It supplies the trait
//!   [`serial_io_handler::SerialIoPlatform`]. `SerialIoHandler::Create`, which
//!   returns that subclass, is not here.
//! - `services/device/serial/serial_device_enumerator_android.h`: only
//!   included by `serial_io_handler.cc` for Android, which is not ported.
//! - `SerialIoHandler::KeepAliveUntilReadCompletes` and
//!   `KeepAliveUntilWriteCompletes`: only compiled for Windows.
//! - `chromeos/dbus/permission_broker/permission_broker_client.h`: no crate.
//!   The ChromeOS open calls it, and it is the trait
//!   [`serial_io_handler::SerialOs::permission_broker_open_path`].
//! - `services/tracing/perfetto/consumer_host.{h,cc}` and
//!   `producer_host.{h,cc}`: no crate. `ConsumerHost::TracingSession` is the
//!   trait [`perfetto_service::TracingSession`]. `ProducerHost` is made by the
//!   trait [`perfetto_service::ProducerHostFactory`], and its
//!   `InitializationResult` is [`perfetto_service::ProducerInitializationResult`].
//! - `perfetto::TracingService` (the Perfetto library): the trait
//!   [`perfetto_service::TracingService`]. Its factory is
//!   [`perfetto_service::TracingServiceFactory`].
//!
//! ## Tests not ported
//!
//! `services/on_device_model/decision/laya_model_unittest.cc` has the test
//! `LayaQueryAdapterTest.SanitizesMasksAndCapsPrefixLength`, which is not
//! ported. It builds a real SentencePiece model from a protobuf and runs
//! `LayaQueryAdapter` on token IDs from the SentencePiece encoder. The
//! encoder is a third-party library that is not in this crate, so the test
//! cannot run here. The adapter's logic is covered by this crate's tests of
//! the `laya_query_adapter` module through the `SentencePieceProcessor` trait.
//! The `LayaModelTest` test in the same file tests `LayaModel`. Its files
//! `laya_model.{h,cc}` are not listed in INDEX.tsv, so no slice contains them.
//!
//! The C++ files of `performance_class` and `logging` have no unit tests of
//! their own in the source tree.
//! `services/on_device_model/on_device_model_service_unittest.cc` tests
//! `OnDeviceModelService`, whose implementation is not in this crate.
//!
//! `services/tracing/perfetto/consumer_host_unittest.cc` has 16 tests, and
//! none is ported. They run the `ConsumerHost` class, and its implementation
//! `services/tracing/perfetto/consumer_host.cc` is in no slice. Its interface,
//! `consumer_host.h`, is not in any crate either, so the test fixture cannot be
//! written against this crate's traits. The tests are: `TracingConsumerTest.`
//! `EnableAndDisableTracing`, `ReceiveTestPackets`, `DeleteConsumerWhenReceiving`,
//! `FlushProducers`, `ConcurrentFlushes`, `FlushWithoutActivePerfettoSession`,
//! `DestroyConsumerWithPendingFlush`, `LargeDataSize`, `NotifiesOnTracingEnabled`,
//! `NotifiesOnTracingEnabledWaitsForProducer`,
//! `NotifiesOnTracingEnabledWaitsForFilteredProducer`,
//! `NotifiesOnTracingEnabledDoesNotWaitForUnfilteredProducer`,
//! `NotifiesOnTracingEnabledWaitsForProducerAndInitializedPids`,
//! `PrivacyFilterConfig`, `NoPrivacyFilterWithJsonConversion` and
//! `QueryServiceState`.
//!
//! `services/device/serial/serial_io_handler_posix_unittest.cc` has 52 tests,
//! and none is ported. They run `SerialIoHandlerPosix` (`new
//! SerialIoHandlerPosix` in the fixture), whose implementation
//! `services/device/serial/serial_io_handler_posix.cc` is in no slice. The
//! tests drive the file descriptor watcher and the termios of that class. They
//! are `SerialIoHandlerPosixTest.` `InheritedVminVtimeDoesNotCauseDeviceLost`,
//! `NoErrorReadOnce`, `NoErrorReadTwiceBytesReadTwoAndOne`,
//! `NoErrorReadTwiceBytesReadOneAndTwo`, `NoErrorReadThreeTimes`,
//! `BreakReadOnce`, `BreakReadOnceHasBytesBeforeAndAfterBreak`,
//! `BreakReadTwiceBytesReadTwoAndOne`,
//! `BreakReadTwiceBytesReadTwoAndOneHasBytesBeforeAndAfterBreak`,
//! `BreakReadTwiceBytesReadOneAndTwo`,
//! `BreakReadTwiceBytesReadOneAndTwoHasBytesBeforeAndAfterBreak`,
//! `BreakReadThreeTimes`, `BreakReadThreeTimesHasBytesBeforeAndAfterBreak`,
//! `ParityErrorReadOnce`, `ParityErrorReadOnceHasBytesBeforeAndAfterParityError`,
//! `ParityErrorReadTwiceBytesReadTwoAndOne`,
//! `ParityErrorReadTwiceBytesReadTwoAndOneHasBytesBeforeAndAfterParityError`,
//! `ParityErrorReadTwiceBytesReadOneAndTwo`,
//! `ParityErrorReadTwiceBytesReadOneAndTwoHasBytesBeforeAndAfterParityError`,
//! `ParityErrorReadThreeTimes`,
//! `ParityErrorReadThreeTimesHasBytesBeforeAndAfterParityError`,
//! `TwoEOFsReadOnce`, `TwoEOFsReadOnceHasBytesBeforeAndAfterEOF`,
//! `TwoEOFsReadTwice`, `TwoEOFsReadTwiceHasBytesBeforeAndAfterEOF`,
//! `ParityCheckDisabledReadOnce`,
//! `ParityCheckDisabledReadOnceHasBytesBeforeAndAfter`,
//! `ParityCheckDisabledReadTwiceBytesReadTwoAndOne`,
//! `ParityCheckDisabledReadTwiceBytesReadTwoAndOneHasBytesAfter`,
//! `ParityCheckDisabledReadTwiceBytesReadTwoAndOneLargerBufferLen`,
//! `ParityCheckDisabledReadTwiceBytesReadTwoAndOneBufferLenThreeHasBytesBeforeAndAfter`,
//! `ParityCheckDisabledReadTwiceBytesReadTwoAndOneLargerBufferLenHasBytesBeforeAndAfter`,
//! `ParityCheckDisabledReadTwiceBytesReadOneAndTwo`,
//! `ParityCheckDisabledReadTwiceBytesReadOneAndTwoHasBytesBefore`,
//! `ParityCheckDisabledReadTwiceBytesReadOneAndTwoLargerBufferLen`,
//! `ParityCheckDisabledReadTwiceBytesReadOneAndTwoBufferLenThreeHasBytesBeforeAndAfter`,
//! `ParityCheckDisabledReadTwiceBytesReadOneAndTwoLargerBufferLenHasBytesBeforeAndAfter`,
//! `ParityCheckDisabledReadThreeTimesBufferLenOne`,
//! `ParityCheckDisabledReadThreeTimesBufferLenTwo`,
//! `ParityCheckDisabledReadThreeTimesLargerBufferLen`,
//! `ParityCheckDisabledReadThreeTimesBufferLenThreeByteBeforeAndAfter`,
//! `ParityCheckDisabledReadThreeTimesLargerBufferLenHasBytesBeforeAndAfter`,
//! `BytesReadZero`, `InvalidSequenceReadOnce`,
//! `InvalidSequenceReadTwiceBytesReadTwoAndOne`,
//! `InvalidSequenceReadTwiceBytesReadOneAndTwo`,
//! `InvalidSequenceReadTwiceBytesReadOneAndTwoLargerBufferLen`,
//! `InvalidSequenceReadThreeTimes`, `InvalidSequenceReadThreeTimesLargerBufferLen`,
//! `CharsStashedPreset`, `BreakAndEOFAndParityError` and
//! `BreakAndEOFAndParityErrorReadThreeTimes`.
//!
//! The tests of [`serial_io_handler`] and [`perfetto_service`] are in those
//! modules. They use fakes for the operating system calls, the task runners,
//! the tracing service and the producer hosts. They follow the control flow of
//! the C++ code. The fake port file is `/dev/null`, and no real serial port is
//! driven.
//!
//! ## Differences from the C++
//!
//! - `laya_query_adapter`: SentencePiece is a third-party library, taken as the
//!   traits `SentencePieceLoader` and `SentencePieceProcessor`. The loader is
//!   passed to `Tokenizer::initialize`. The C++ null checks on `DecisionQuery`
//!   questions and options are not needed, because the Rust mojom types hold
//!   them by value.
//! - `performance_class`: `ChromeML` is a trait with the one method this file
//!   uses, `get_estimated_performance`, because `chrome_ml.h` is not ported.
//!   The feature parameters are read from the `FeatureList` passed in, and the
//!   UMA samples are recorded in the `Histograms` passed in. The system RAM in
//!   bytes is passed in instead of `base::SysInfo`. The `DeviceInfo` of
//!   `gpu_blocklist.h` is a small struct here, and its GPU blocked reason is the
//!   mojom enum, which has the same value names.
//! - `logging`: the OrtApi is a trait with associated types, and `LOG` output
//!   goes to a callback. Pointers that ORT may return as null are `Option`.
//!   `CHECK` on a null pointer panics. ORT strings are read as UTF-8 `String`s.
//!   The ONNX Runtime header is not in the source tree, so the values of the
//!   `OrtLoggingLevel` and `OrtHardwareDeviceType` enums were not compared with
//!   it. An unknown hardware device type panics, as the C++ `NOTREACHED` does.
//! - `serial_io_handler`: the platform subclass is the trait `SerialIoPlatform`,
//!   and the operating system calls are the trait `SerialOs`. The handler is an
//!   `Rc`, and a pending read or write holds a reference until it completes. The
//!   buffers are owned `Vec<u8>` values, given back to the callback with the
//!   result. Logging, the sequence checks and `Create` are not in this file.
//! - `perfetto_service`: the mojo receivers keep the process ID of each
//!   connection in a map, and `ReportBadMessage` is the trait
//!   `BadMessageReporter`. The singleton is per thread, and `get_instance`
//!   returns `None` until the dependencies are set. Sessions are called in
//!   registration order. Logging and `VLOG` are not in this file.

pub mod laya_query_adapter;
pub mod logging;
pub mod perfetto_service;
pub mod performance_class;
pub mod serial_io_handler;

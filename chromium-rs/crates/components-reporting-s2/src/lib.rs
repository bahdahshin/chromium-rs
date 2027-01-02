// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the reporting, breadcrumbs, unexportable keys, private AI,
//! language detection and feature engagement files of this slice.
//!
//! Files ported, with the C++ source they come from:
//!
//! - `components/reporting/util/status_macros.h`, `.cc`: [`status_macros`].
//! - `components/reporting/util/file.h`, `.cc`: [`reporting_file`].
//! - `components/reporting/util/disconnectable_client.h`, `.cc`:
//!   [`disconnectable_client`].
//! - `components/reporting/client/report_queue.h`, `.cc`: [`report_queue`].
//! - `components/reporting/storage/storage_uploader_interface.h`, `.cc`:
//!   [`storage_uploader_interface`].
//! - `components/reporting/storage/storage_module_interface.h`:
//!   [`storage_module_interface`].
//! - `components/reporting/health/health_module_delegate.h`, `.cc`:
//!   [`health_module_delegate`].
//! - `components/language_detection/core/quantization_utils.h`, `.cc`:
//!   [`quantization_utils`].
//! - `components/language_detection/content/browser/
//!   content_language_detection_driver.h`, `.cc`:
//!   [`content_language_detection_driver`].
//! - `components/private_ai/crypto/crypter.h`, `.cc`: [`private_ai_crypter`].
//! - `components/private_ai/status_code.h`: [`private_ai_status_code`].
//! - `components/page_content_annotations/core/page_embeddings_common.h`,
//!   `.cc`: [`page_embeddings_common`].
//! - `components/page_content_annotations/core/page_stability_event.h`:
//!   [`page_stability_event`].
//! - `components/page_content_annotations/core/web_state_wrapper.h`, `.cc`:
//!   [`web_state_wrapper`].
//! - `components/feature_engagement/internal/single_invalid_configuration.h`,
//!   `.cc`: [`single_invalid_configuration`].
//! - `components/feature_engagement/public/stats.h`, `.cc`:
//!   [`feature_engagement_stats`].
//! - `components/breadcrumbs/core/breadcrumb_persistent_storage_util.h`, `.cc`:
//!   [`breadcrumb_persistent_storage_util`].
//! - `components/breadcrumbs/core/breadcrumbs_status.h`, `.cc`:
//!   [`breadcrumbs_status`].
//! - `components/unexportable_keys/unexportable_key_loader.h`, `.cc`:
//!   [`unexportable_key_loader`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The mojom `language_detection::mojom::ContentLanguageDetectionDriver` is
//!   in the tree, but chromium-mojom does not generate it. The interface is the
//!   trait [`content_language_detection_driver::ContentLanguageDetectionDriverMojom`],
//!   and `AddReceiver` is `add_receiver` on the driver.
//! - The `LOG` and `DLOG` output in the C++ is not ported. The failures they
//!   report are returned as statuses, or reported through [`Histograms`].
//! - `SEQUENCE_CHECKER`, `WeakPtrFactory` and `base::WrapUnique` are replaced as
//!   described below, not ported as such.
//! - The real AES-256-GCM is not in the tree. `private_ai_crypter::Crypter` is
//!   generic over `AeadLibrary`, and the library is supplied by the caller.
//! - The real `UnexportableKeyServiceImpl` is not ported. The loader is tested
//!   against a fake service.
//!
//! ## Tests not ported
//!
//! - `unexportable_key_loader_unittest.cc`: all seven tests are ported against
//!   a fake service. The fake does not generate keys: the wrapped key is a
//!   fixed byte string, and its signature is the data itself. The real
//!   `UnexportableKeyServiceImpl` is not ported.
//! - `reporting_file` has a permission test that is skipped when the process
//!   bypasses file permissions (for example as root), because the file then
//!   stays writable. The skip is noted in the test.
//! - `content_language_detection_driver_unittest.cc`: all five tests are ported
//!   with the real `LanguageDetectionModelProvider`. The test data file
//!   `valid_model.tflite` is not in the tree, so a file with some bytes stands
//!   in for it. The provider checks only that the file opens.
//!
//! ## Differences from the C++
//!
//! - Every `base::HistogramTester`-visible metric goes through a
//!   [`Histograms`] argument, not a global. The C++ `base::UmaHistogram*` calls
//!   become calls on it.
//! - `base::SequencedTaskRunner` is a [`chromium_base::task::TaskQueue`], and
//!   `base::test::TaskEnvironment` is the queue's `run_until_idle`.
//! - Features are read from an explicit `FeatureList`, not a global one.
//! - `base::WeakPtr` is `Rc` and `Weak`. A callback holds a `Weak`, and does
//!   nothing once the owner is dropped. Callbacks are run without a `RefCell`
//!   borrow held, so they may use the owner.
//! - Byte data is `Vec<u8>` or `&[u8]`, not `base::span`.
//! - `EXPECT_OK` in `status_macros` is a fatal assertion: it panics. The C++
//!   macro is a non-fatal `EXPECT_TRUE`, which Rust has no equivalent of, so a
//!   failing check stops the test.
//! - `base::FileEnumerator` is [`reporting_file::FileEnumerator`], an iterator
//!   over `std::fs` entries.
//! - `NOTREACHED` on a padded message size that overflows in the crypter is a
//!   documented panic.
//! - `DeleteBreadcrumbFiles` runs the deletion on a `std::thread`, not the
//!   thread pool, and does not wait for it.
//! - `ContentLanguageDetectionDriver` holds its model provider as a `Weak`,
//!   since the C++ provider is not owned by the driver. Once the provider is
//!   dropped, the driver answers as it does for a null provider.
//! - `value_to_json` never returns the INVALID_ARGUMENT status of the C++:
//!   `Value::to_json` writes a non-finite double as `null`.
//! - The write count in the message of a failed write is -1 here, whenever
//!   the write fails, also when some bytes were written.
//! - For more than 16 bits, a rounded zero point above 65535 is saturated by
//!   [`quantization_utils`].
//! - A protobuf record is serialized only if its `is_initialized()` holds, as
//!   `SerializeToString` fails on unset required fields. The messages of
//!   `chromium-proto` do not check required fields yet, so this never fails for
//!   them.
//! - `DisconnectableClient::Delegate::DoCall` takes its callback as
//!   `Box<dyn FnOnce()>`, and the callback runs on the queue of the client.

pub mod breadcrumb_persistent_storage_util;
pub mod breadcrumbs_status;
pub mod content_language_detection_driver;
pub mod disconnectable_client;
pub mod feature_engagement_stats;
pub mod health_module_delegate;
pub mod page_embeddings_common;
pub mod page_stability_event;
pub mod private_ai_crypter;
pub mod private_ai_status_code;
pub mod quantization_utils;
pub mod report_queue;
pub mod reporting_file;
pub mod single_invalid_configuration;
pub mod status_macros;
pub mod storage_module_interface;
pub mod storage_uploader_interface;
pub mod unexportable_key_loader;
pub mod web_state_wrapper;

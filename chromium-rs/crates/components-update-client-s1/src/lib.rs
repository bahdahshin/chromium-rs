// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/update_client`: the protocol, the error
//! types, the network and patcher interfaces, cancellation, and the query
//! parameters.
//!
//! ## State
//!
//! The ChromeOS operating system name is behind the `chromeos` feature, and the
//! product version is behind a trait. See "Differences from the C++" below.
//!
//! ## C++ files covered
//!
//! - `activity_data_service.h`: [`activity_data_service`].
//! - `update_client_errors.h`: [`update_client_errors`].
//! - `network.h`, `network.cc`: [`network`].
//! - `net/resumable_file_writer.h`, `net/resumable_file_writer.cc`:
//!   [`net::resumable_file_writer`].
//! - `cancellation.h`, `cancellation.cc`: [`cancellation`].
//! - `command_line_config_policy.h`, `.cc`: [`command_line_config_policy`].
//! - `protocol_definition.h`: [`protocol_definition`].
//! - `protocol_parser.h`, `protocol_parser.cc`: [`protocol_parser`].
//! - `protocol_parser_json.h`, `.cc`: [`protocol_parser_json`].
//! - `pipeline_util.h`, `.cc`: [`pipeline_util`].
//! - `patcher.h`: [`patcher`]. `unzipper.h`: [`unzipper`].
//! - `task.h`: [`task`]. `task_traits.h`: [`task_traits`].
//! - `update_query_params.h`, `.cc`: [`update_query_params`].
//! - `update_query_params_delegate.h`, `.cc`: [`update_query_params_delegate`].
//! - `configurator.h`: [`configurator`], without the methods that need types
//!   of other slices (see below).
//! - `visitedlink/browser/visitedlink_delegate.h`: [`visitedlink_delegate`].
//! - `cbor/constants.h`: [`cbor_constants`]. `cbor/experiment_metrics.h`:
//!   [`cbor_experiment_metrics`]. `cbor/cbor_export.h` only defines the export
//!   macro, which has no use in Rust.
//!
//! ## Not ported
//!
//! - `configurator.h`: `GetCrxDownloaderFactory` (`CrxDownloaderFactory` has no
//!   crate), `GetPersistedData` (`PersistedData`), `GetProtocolHandlerFactory`
//!   (`ProtocolHandlerFactory`), and `GetCrxCache` (`CrxCache`). No crate has
//!   these types.
//! - `net/network_chromium.h`: `NetworkFetcherChromiumFactory::Create` returns
//!   a `NetworkFetcherChromium`, whose code is in `net/network_impl.cc`. That
//!   file is not in any crate, so the factory cannot be ported yet.
//! - `UpdateQueryParams::GetProdVersion` is ported as
//!   `UpdateQueryParams::get_prod_version`, which takes the version from a
//!   [`update_query_params::VersionInfo`] trait. `version_info::GetVersionNumber`
//!   is in `base/version_info`, which has no crate.
//!
//! ## Tests not ported
//!
//! - `update_query_params_unittest.cc`, `GetParams`: the first step compares
//!   `version_info::GetVersionNumber()` with `GetProdVersion()`. `version_info`
//!   has no crate, so this step is not ported. The rest of the test is ported.
//!
//! ## Differences from the C++
//!
//! - The ChromeOS OS name `cros` needs the `chromeos` feature, and the Google
//!   Chrome names need the `google-chrome-branding` feature. Without them the
//!   build uses the Linux and Chromium names.
//! - The protocol parser takes a `&str`, while the C++ takes bytes. The caller
//!   must decode the response before parsing it, so the handling of bytes that
//!   are not UTF-8 is up to the caller.
//! - `base::Version` is [`version::Version`], a small type with the parts that
//!   are used here. No crate has `base::Version`.
//! - Without the `chromeos` feature, `os=` is `linux` on ChromeOS builds. With
//!   the feature it is `cros`, as in C++.
//! - The product names are the non-branded values (`chromium`, `chromiumcrx`,
//!   `androidwebview`, `ioswebview`). The C++ gives the `chrome` and `chromecrx`
//!   names in Google Chrome builds.
//! - `Configurator::get_required_components` is always present. The C++ method
//!   exists only in Chrome for Testing builds.
//! - `os=` and `arch=` values that are not listed give `unknown`. The C++ build
//!   stops with `#error` on those systems. LoongArch32 is also not listed, so it
//!   gives `unknown`.
//! - `base::FilePath` is `std::path::Path`, and `base::File` is
//!   `std::fs::File`.
//! - `UpdateQueryParamsDelegate::GetExtraParams` takes `&self`. The delegate
//!   is per thread, not a global.
//! - The file error mapping follows `base::File::OSErrorToFileError`, from the
//!   errno of the I/O error. An error without an errno gives `FAILED`.
//! - `ResumableFileWriter` uses `O_NOFOLLOW` only on Linux, where the value
//!   depends on the processor architecture. Other systems open without it.
//! - Callbacks are `Box<dyn FnOnce>` for `OnceCallback`, and `Rc<dyn Fn>` for
//!   `RepeatingCallback`. A cancellation callback is run with no borrow held.

pub mod activity_data_service;
pub mod cancellation;
pub mod cbor_constants;
pub mod cbor_experiment_metrics;
pub mod command_line_config_policy;
pub mod configurator;
pub mod net;
pub mod network;
pub mod patcher;
pub mod pipeline_util;
pub mod protocol_definition;
pub mod protocol_parser;
pub mod protocol_parser_json;
pub mod task;
pub mod task_traits;
pub mod unzipper;
pub mod update_client_errors;
pub mod update_query_params;
pub mod update_query_params_delegate;
pub mod version;
pub mod visitedlink_delegate;

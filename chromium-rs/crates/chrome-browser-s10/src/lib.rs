// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/` tree: web app management and
//! filters, WebAuthn metrics, the install path policy parser, the extension
//! constants, and the Windows helpers of the Credential Provider for GCP.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chrome/browser/web_applications/web_app_management_type.{h,cc}` and
//!   `web_app_management_type_unittest.cc`: [`web_app_management_type`].
//! - `chrome/browser/web_applications/web_app_filter.{h,cc}`:
//!   [`web_app_filter`].
//! - `chrome/browser/webauthn/webauthn_metrics_util.{h,cc}`:
//!   [`webauthn_metrics_util`].
//! - `chrome/install_static/policy_path_parser.{h,cc}`:
//!   [`policy_path_parser`].
//! - `chrome/common/extensions/extension_constants.h`: [`extension_constants`].
//! - `chrome/credential_provider/common/gcp_strings.{h,cc}`: [`gcp_strings`].
//! - `chrome/credential_provider/gaiacp/event_logging_api_manager.{h,cc}`:
//!   [`event_logging_api_manager`].
//! - `chrome/credential_provider/gaiacp/os_device_manager.{h,cc}`:
//!   [`os_device_manager`].
//! - `chrome/credential_provider/gaiacp/scoped_handle.h`: [`scoped_handle`].
//! - `chrome/common/actor/action_result.{h,cc}`: [`action_result`].
//! - `chrome/common/importer/pstore_declarations.h`: [`pstore_declarations`].
//!
//! ## Not ported
//!
//! - `chrome/common/importer/pstore_declarations.h`: the `IID_IPStore` and
//!   `IID_IEnumPStoreItems` values. The header declares them, but they are
//!   defined outside it, and their values are not in the source tree. The two
//!   COM interfaces `IEnumPStoreItems` and `IPStore` are traits in
//!   [`pstore_declarations`]. Their `PST_*` structs come from `pstore.h`, which
//!   is not in the tree, so they are associated types of `IPStore`. The
//!   `IUnknown` methods are not ported: ownership is `Rc`.

//! ## Tests not ported
//!
//! None. The unit test file of the slice,
//! `web_app_management_type_unittest.cc`, is ported in
//! [`web_app_management_type`]. The other files have no unit tests in the
//! source tree, and their tests were written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `web_app_filter`: `proto::InstallState` is written here from
//!   `web_app_install_state.proto`, because no crate has the generated type.
//!   `WebAppRegistrar`, which evaluates the filter, is not in this crate. The
//!   tree is public through `WebAppFilter::data`. `InstalledInOperatingSystemForTesting`
//!   takes an `is_test` argument and asserts it, in place of `CHECK_IS_TEST()`.
//! - `webauthn_metrics_util`: UMA samples go to a `Histograms` passed in, and
//!   UKM entries go to an `Option<&dyn UkmRecorder>`, in place of the global
//!   recorders. Time is recorded in whole milliseconds, as in C++.
//! - `policy_path_parser`: the Win32 calls of `ExpandPathVariables` are the
//!   `PathVariableSource` trait. The policy strings are UTF-16 (`Vec<u16>`), as
//!   `std::wstring` is. The `CSIDL_*` values are left to the OS layer, which
//!   maps each `SpecialFolder`. `ScopedFunctionHelper` loads a DLL function by
//!   name through the `DllLoader` trait: `LoadLibrary`, `GetProcAddress` and
//!   `FreeLibrary` are the OS layer's. The function is returned as `Option`,
//!   and the caller makes the call; the C++ asserts that it was found.
//!   `strip_function_scope` is the `::` removal of its constructor.
//! - `action_result`: `mojom::ActionResult` is ported as the struct
//!   [`action_result::ActionResult`], with its fields in the C++ order. The
//!   `actor.mojom` structs `ScriptToolResponse` and `ExecuteJsResponse`, and the
//!   enums `ScreenshotPolicy`, `PageContentExtractionPolicy` and
//!   `AttemptLoginStatus`, are ported in the same module, because no crate has
//!   them. `blink.mojom.ScriptTool` comes from `chromium-mojom`. The C++ default
//!   arguments are parameters here: `MakeOkResult` takes
//!   `requires_page_stabilization`, and `MakeResult` takes the flag and the
//!   message. `base::TimeTicks::Now()` is the [`chromium_base::time::Clock`]
//!   passed to the functions that create a result. The enum names in
//!   `ToDebugString` are the Rust variant names.
//! - `extension_constants`: the ChromeOS extension IDs come from
//!   `ash_constants_s3`. The Linux and ChromeOS lists of built-in extensions
//!   are both ported, because the C++ switches between them with
//!   `BUILDFLAG(IS_CHROMEOS)` and `BUILDFLAG(IS_LINUX)`. The two branding
//!   values of `kRegHkcuAccountsPath` are both ported, and `gcp_strings` picks
//!   one with a parameter.
//! - `gcp_strings`: the `wchar_t` strings are ASCII, so they are `&str`.
//! - `event_logging_api_manager`, `os_device_manager` and `scoped_handle`: the
//!   Win32 calls are traits, and the OS layer implements them. The singletons
//!   are thread-local, and `get()` returns `None` until an instance is
//!   installed. `ERROR_SUCCESS` is 0, as `base/win/windows_types.h` defines
//!   it. The handle values (`INVALID_HANDLE_VALUE`, the device access flags
//!   and the `CSIDL` values) are the OS layer's, and are not typed here.

pub mod action_result;
pub mod event_logging_api_manager;
pub mod extension_constants;
pub mod gcp_strings;
pub mod os_device_manager;
pub mod policy_path_parser;
pub mod pstore_declarations;
pub mod scoped_handle;
pub mod web_app_filter;
pub mod web_app_management_type;
pub mod webauthn_metrics_util;

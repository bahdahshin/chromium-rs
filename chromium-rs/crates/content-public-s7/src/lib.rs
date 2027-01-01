// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the public browser headers of `content/public/browser` that are
//! listed in the slice: WebUI, the background fetch and sync types, the
//! audio stream broker, WebAuthn's common code, the ChildProcessSecurityPolicy
//! interface, the DevTools agent host interfaces, the File System Access
//! permission types, and the permission result and request types.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files
//! - `content/public/browser/web_ui.h`, `web_ui_message_handler.h`: `web_ui`,
//!   `web_ui_message_handler`.
//! - `background_fetch_delegate.h` and `.cc`: `background_fetch_delegate`.
//! - `background_fetch_description.h` and `.cc`: `background_fetch_description`.
//! - `background_fetch_response.h` and `.cc`: `background_fetch_response`.
//! - `background_sync_registration.h` and `.cc`: `background_sync_registration`.
//! - `audio_stream_broker.h` and `.cc`: `audio_stream_broker`.
//! - `authenticator_common.h`: `authenticator_common`.
//! - `bluetooth_chooser.h` and `.cc`: `bluetooth_chooser`.
//! - `child_process_security_policy.h`: `child_process_security_policy`.
//! - `console_message.h` and `.cc`: `console_message`.
//! - `devtools_agent_host_client.h` and `.cc`: `devtools_agent_host_client`.
//! - `devtools_agent_host_observer.h` and `.cc`: `devtools_agent_host_observer`.
//! - `devtools_agent_host.h`: `devtools_agent_host`.
//! - `devtools_background_services_context.h`: `devtools_background_services_context`.
//! - `file_system_access_permission_grant.h` and `.cc`: `file_system_access_permission_grant`.
//! - `file_system_access_write_item.h` and `.cc`: `file_system_access_write_item`.
//! - `file_system_access_permission_context.h`: `file_system_access_permission_context`.
//! - `installability_error.h` and `.cc`: `installability_error`.
//! - `mojo_binder_policy_map.h`: `mojo_binder_policy_map`.
//! - `page_manifest_manager.h`: `page_manifest_manager`.
//! - `permission_request_description.h` and `.cc`: `permission_request_description`.
//! - `permission_result.h` and `.cc`: `permission_result`.
//!
//! `stand_ins` holds the types that the C++ uses and no crate has.
//!
//! ## Not ported
//!
//! - `WebUI::GetJavascriptCall`, defined in a `.cc` file that is not in this
//!   slice, is not ported.
//! - The methods of `WebUIMessageHandler` that the C++ defines in
//!   `content/browser/webui/web_ui_message_handler.cc` (`AllowJavascript`,
//!   `DisallowJavascript`, `IsJavascriptAllowed`, and the two callback helpers)
//!   are default methods of the trait.
//! - The static functions of the interfaces, such as
//!   `ChildProcessSecurityPolicy::GetInstance`, `DevToolsAgentHost::GetForId`,
//!   `DevToolsAgentHost::StartRemoteDebuggingServer`,
//!   `AuthenticatorCommon::Create`, `AudioStreamBrokerFactory::CreateImpl`,
//!   `PageManifestManager::GetOrCreate`. They look up or start global objects
//!   that are defined outside this slice.
//! - The constants and static functions of `DevToolsAgentHost` that are defined
//!   in `devtools_agent_host_impl.cc`. The `kType*` strings are here, copied
//!   from that file.
//! - The `operator<<` overloads for tests of `PathInfo` are `Display`
//!   implementations, with the same fields and separators.
//!
//! ## Tests not ported
//!
//! The C++ files of this slice have no unit tests.
//!
//! ## Differences from the C++
//!
//! - Interfaces with only pure virtual methods are traits. Their default
//!   bodies are default trait methods. Methods of the singleton
//!   `ChildProcessSecurityPolicy` take `&self`; the implementation keeps its
//!   state behind its own locks.
//! - Weak pointers to objects that the C++ holds raw (`WebContents`, clients,
//!   observers, loopback sinks) are `Weak`. Owning pointers are `Rc`.
//! - `WebUI::CallJavascriptFunctionUnsafe` has all its overloads in one method
//!   that takes a slice of values. `WebUI::GetValue<T>` returns owned copies.
//! - `WebUI::RegisterHandlerCallback` takes a callback with up to eight
//!   arguments, as tuples of `WebUIArg` types. The C++ takes any number.
//! - `base::ListValue` and `base::DictValue` are `value::List` and `value::Dict`.
//!   `std::u16string` is `Vec<u16>`. `std::string` holding binary data is
//!   `Vec<u8>`. Other `std::string` values are `String`.
//! - `base::FilePath` is `net_base_s6::file_path::FilePath`. Its `BaseName` for
//!   `PathInfo` is computed in `file_system_access_permission_context`, for the
//!   POSIX form of the path.
//! - A CHECK on a value from the renderer panics, as the C++ process ends.
//! - `PermissionRequestDescription` with an embedded descriptor holds the
//!   descriptor by value: the C++ CHECK that it is set is the type.
//! - `PermissionRequestDescription::operator==` and `PermissionResult`
//!   comparisons follow the C++ fields: the device ID lists are not compared by
//!   `PermissionRequestDescription`.
//! - `blink` mojom types that `chromium-mojom` does not have are in `stand_ins`,
//!   with the values of their `.mojom` files.

pub mod audio_stream_broker;
pub mod authenticator_common;
pub mod background_fetch_delegate;
pub mod background_fetch_description;
pub mod background_fetch_response;
pub mod background_sync_registration;
pub mod bluetooth_chooser;
pub mod child_process_security_policy;
pub mod console_message;
pub mod devtools_agent_host;
pub mod devtools_agent_host_client;
pub mod devtools_agent_host_observer;
pub mod devtools_background_services_context;
pub mod file_system_access_permission_context;
pub mod file_system_access_permission_grant;
pub mod file_system_access_write_item;
pub mod installability_error;
pub mod mojo_binder_policy_map;
pub mod page_manifest_manager;
pub mod permission_request_description;
pub mod permission_result;
pub mod stand_ins;
pub mod web_ui;
pub mod web_ui_message_handler;

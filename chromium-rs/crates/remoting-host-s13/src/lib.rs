// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `remoting/host/linux/dbus_interfaces/gen_dbus_interface.cc` and
//!   `org_gnome_Mutter_DisplayConfig.h`: see [`linux::dbus_interfaces`].
//! - `remoting/host/linux/gnome_display_config_dbus_client.{h,cc}` and
//!   `gnome_display_config_monitor.{h,cc}`: see
//!   [`linux::gnome_display_config_dbus_client`] and
//!   [`linux::gnome_display_config_monitor`].
//! - `remoting/host/linux/systemd_user_env_setter.{h,cc}`: see
//!   [`linux::systemd_user_env_setter`].
//! - `remoting/host/security_key/security_key_message.{h,cc}` and
//!   `security_key_socket.{h,cc}`: see [`security_key`].
//! - `remoting/host/setup/daemon_controller_delegate_linux_single_process.{h,cc}`:
//!   see [`setup::daemon_controller_delegate_linux_single_process`].
//! - `remoting/signaling/iq_sender.{h,cc}`: see [`signaling::iq_sender`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The C++ logs with `LOG` and `HOST_LOG`. This port does not log. The
//!   generator writes its errors to standard error, as the C++ writes to
//!   `std::cerr`.
//! - The XML parser of `g_dbus_node_info_new_for_xml` is the trait
//!   `NodeParser`. GLib is not linked, so the caller supplies a parser.
//! - `systemd_user_env_setter`: `sd-bus` and `setenv` are the trait
//!   `UserSession`. A real implementation of that trait is not in this crate.
//! - `gnome_display_config_dbus_client`: the connection is a
//!   `GDBusConnectionRef` from `remoting-host-s9`. The C++ `GCancellable` is
//!   not used. In-flight replies are ignored after the client is dropped.
//! - `security_key_socket`: the stream socket is the trait `StreamSocket` of
//!   `net-socket-s1`, and the timer is the trait `OneShotTimer` of this crate.
//!   Those are supplied by the caller. The network traffic annotation is
//!   defined with its name only, and its policy text is not copied.
//! - `iq_sender`: the message and reply types are the traits `IqMessage` and
//!   `IqReply`. The types of `components-sync-s6` do not implement them in this
//!   tree.
//! - `daemon_controller_delegate_linux_single_process`: the command line
//!   (`--host-config`) and `GetHostHash()` are arguments of the constructor.
//!
//! ## Tests not ported
//!
//! The C++ tests are all ported: the four `TEST_F` of `iq_sender_unittest.cc`
//! and the three `TEST_F` of `gnome_display_config_dbus_client_unittest.cc`.
//! `security_key_message.cc`, `security_key_socket.cc`,
//! `systemd_user_env_setter.cc` and `daemon_controller_delegate_linux_single_process.cc`
//! have no C++ unit tests in the source tree. The Rust tests of
//! those files cover the pure functions, `parse_message` and the flags and
//! config helpers. No test drives `SecurityKeySocket` through a fake stream
//! socket, or `set_systemd_user_environment` through a fake user bus, and no
//! test runs the daemon script.
//!
//! The C++ tests of `iq_sender` and `gnome_display_config_dbus_client` use
//! GVariant text (`g_variant_parse`). The Rust tests build the same values
//! with the `GVariantRef` API. The expected values are the C++ ones.
//! The Rust `iq_sender` tests check the reply type and the error type of the
//! timeout reply on a fake reply. The implementation of `IqReply` is the
//! caller's, so the values are set by the fake.
//!
//! ## Differences from the C++
//!
//! - `gen_dbus_interface` `main` is [`linux::dbus_interfaces::gen_dbus_interface::run`].
//!   Its switches are read as `base::CommandLine` reads them on POSIX: `--name=value`
//!   or `-name=value`, with the arguments trimmed, and `--` ends the switches.
//!   The XML file is read with `std::fs::read_to_string`, so a file that is not
//!   UTF-8 is reported as unreadable.
//! - `IqRequest` is a handle that holds the request state through `Rc`. The
//!   reply callback gets `&IqRequest`, and a handle created for a callback does
//!   not remove the request when it is dropped. Dropping the owned request
//!   cancels its callback.
//! - `SecurityKeyMessage::parse_message` reads the control code as a signed
//!   `char`, as x86 does. On platforms where `char` is unsigned, the C++ also
//!   accepts 254 and 255 as control codes here, the port does not.
//!   The size is truncated to 32 bits, as the C++ `uint32_t` parameter does.
//! - `SecurityKeySocket::get_and_clear_request_data` takes `&mut Vec<u8>`
//!   for the output, since the data is binary. The write is done from a copy of
//!   the bytes that are left, so the offset is kept in the socket and no
//!   `DrainableIOBuffer` is used.
//! - The request length is computed in `u64`. The C++ `int` sum wraps when the
//!   first byte is 0x80 or more. Then the predicates `IsRequestComplete` and
//!   `IsRequestTooLarge` give the same results in both.
//! - A `request_received_callback` that is not set is not run.
//! - `SecurityKeySocket` is `Clone`, and the clones share the socket, its buffers
//!   and its timer.
//! - `GnomeDisplayConfigDBusClient::apply_monitors_config` sends nothing if the
//!   parameters can't be built, or if the connection is not ready.
//! - `VariantToString` (`variant_to_string`) prints booleans, integers,
//!   doubles, strings, object paths, signatures, maybes, arrays, dictionaries,
//!   tuples and variants. Bytes are printed in decimal, and doubles in their
//!   shortest form with `.0` for whole numbers. The text is used by the tests
//!   and by log messages only. A value of another type is printed by its type
//!   string.
//! - `GnomeDisplayConfigMonitor::current_config` returns a copy. The
//!   `layout-mode` property is stored in `LayoutMode` only for the values 1 and
//!   2, since this port has only those two modes. Other values keep the current
//!   mode. The C++ stores the value in its enum as it is.
//! - `G_DBUS_CALL_FLAGS_NO_AUTO_START` is 1 here. That value was not compared
//!   with a GIO header, because none is in the source tree.
//! - `DaemonControllerDelegateLinuxSingleProcess`: `getuid()` reads the `Uid:`
//!   line of `/proc/self/status`. If that line can't be read, the script is not
//!   run. `access(X_OK)` checks the file type and the execute bits.
//!   `base::GetAppOutputAndError` joins stdout and stderr, and does not
//!   interleave them. The status text is trimmed of ASCII whitespace, as
//!   `TrimWhitespaceASCII` does. `start_host_after_setup` is a thread-local.
//! - `DaemonControllerDelegateLinuxSingleProcess::get_script_path` looks at the
//!   development script only in debug builds, as the C++ does without `NDEBUG`.
//! - The callbacks of the GNOME display config client run on the
//!   [`chromium_base::task::TaskQueue`] that `init` gets. The C++ runs them on
//!   the sequence that calls `Init`. The monitor's pending callbacks run on the
//!   queue given to `GnomeDisplayConfigMonitor::new`.
//! - `GnomeDisplayConfigMonitor` notifies its callbacks as
//!   `RepeatingCallbackList::Notify` does: a callback removed during the
//!   notification is not called, and a callback added during it is.

pub mod linux;
pub mod security_key;
pub mod setup;
pub mod signaling;

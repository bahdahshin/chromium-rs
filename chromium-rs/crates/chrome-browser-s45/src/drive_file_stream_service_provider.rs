// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/dbus/drive_file_stream_service_provider.{h,cc}`.
//!
//! The C++ class exports one D-Bus method of the DriveFS interface. The
//! export and the D-Bus message reading are done by the caller through
//! [`DriveFsMethodExporter`] and [`OpenIpcChannelRequest`], because the
//! D-Bus message types are not used here. The handler logic is ported as is.

use chromeos_components_s2::pending_connection_manager::PendingConnectionManager;
use std::rc::Rc;

/// `drivefs::kDriveFileStreamInterface`.
pub const DRIVE_FILE_STREAM_INTERFACE: &str = "org.chromium.DriveFileStream";

/// `drivefs::kDriveFileStreamOpenIpcChannelMethod`.
pub const DRIVE_FILE_STREAM_OPEN_IPC_CHANNEL_METHOD: &str = "OpenIpcChannel";

/// `DBUS_ERROR_INVALID_ARGS`.
pub const DBUS_ERROR_INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";

/// `DBUS_ERROR_FAILED`.
pub const DBUS_ERROR_FAILED: &str = "org.freedesktop.DBus.Error.Failed";

/// The arguments of one `OpenIpcChannel` call, as read from the D-Bus message.
/// `None` stands for an argument that is missing or of the wrong type.
pub struct OpenIpcChannelRequest {
    /// The first argument: the token of the pending connection.
    pub id: Option<String>,
    /// The second argument: the file descriptor, as an owned handle.
    pub fd: Option<std::os::fd::OwnedFd>,
}

/// The error response of a D-Bus method call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodError {
    /// The D-Bus error name.
    pub name: &'static str,
    /// The message of the error.
    pub message: &'static str,
}

/// The handler of an exported method: it gets the call and returns the
/// response, or the error response.
pub type MethodHandler = Box<dyn Fn(OpenIpcChannelRequest) -> Result<(), MethodError>>;

/// The callback that is told whether an export succeeded.
pub type OnExported = Box<dyn FnOnce(&str, &str, bool)>;

/// The export of a D-Bus method, as `dbus::ExportedObject::ExportMethod`.
pub trait DriveFsMethodExporter {
    /// Exports `interface.method`. `handler` is called for each call, and
    /// `on_exported` with whether the export succeeded.
    fn export_method(
        &self,
        interface: &str,
        method: &str,
        handler: MethodHandler,
        on_exported: OnExported,
    );
}

/// `ash::DriveFileStreamServiceProvider`.
pub struct DriveFileStreamServiceProvider {
    /// The connection manager for DriveFS, `PendingConnectionManager::GetForDriveFs()`.
    connection_manager: Rc<PendingConnectionManager>,
}

impl Default for DriveFileStreamServiceProvider {
    fn default() -> Self {
        Self::new(PendingConnectionManager::get_for_drive_fs())
    }
}

impl DriveFileStreamServiceProvider {
    /// Creates the provider, which opens the channels of `connection_manager`.
    #[must_use]
    pub fn new(connection_manager: Rc<PendingConnectionManager>) -> Self {
        Self { connection_manager }
    }

    /// `Start`: exports `OpenIpcChannel`. A failed export is logged.
    pub fn start(self: &Rc<Self>, exporter: &dyn DriveFsMethodExporter) {
        let provider = Rc::clone(self);
        exporter.export_method(
            DRIVE_FILE_STREAM_INTERFACE,
            DRIVE_FILE_STREAM_OPEN_IPC_CHANNEL_METHOD,
            Box::new(move |request| provider.handle_open_ipc_channel(request)),
            Box::new(|interface_name, method_name, success| {
                if !success {
                    eprintln!("Failed to export {interface_name}.{method_name}");
                }
            }),
        );
    }

    /// `HandleOpenIpcChannel`: opens the channel for the token with the file
    /// descriptor. The result is the response of the call.
    pub fn handle_open_ipc_channel(
        &self,
        request: OpenIpcChannelRequest,
    ) -> Result<(), MethodError> {
        let Some(id) = request.id else {
            return Err(MethodError {
                name: DBUS_ERROR_INVALID_ARGS,
                message: "First argument is not string.",
            });
        };
        let Some(fd) = request.fd else {
            return Err(MethodError {
                name: DBUS_ERROR_INVALID_ARGS,
                message: "Second argument is not FD.",
            });
        };
        if !self.connection_manager.open_ipc_channel(&id, fd.into()) {
            return Err(MethodError {
                name: DBUS_ERROR_FAILED,
                message: "Failed to open IPC",
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the exported method and calls the handler from the test.
    #[derive(Default)]
    struct FakeExporter {
        exported: RefCell<Vec<(String, String)>>,
        handler: RefCell<Option<MethodHandler>>,
    }

    impl DriveFsMethodExporter for FakeExporter {
        fn export_method(
            &self,
            interface: &str,
            method: &str,
            handler: MethodHandler,
            on_exported: OnExported,
        ) {
            self.exported
                .borrow_mut()
                .push((interface.to_string(), method.to_string()));
            on_exported(interface, method, true);
            *self.handler.borrow_mut() = Some(handler);
        }
    }

    fn pipe_fd() -> std::os::fd::OwnedFd {
        let file = std::fs::File::open("/dev/null").expect("open /dev/null");
        file.into()
    }

    #[test]
    fn start_exports_open_ipc_channel() {
        let provider = Rc::new(DriveFileStreamServiceProvider::default());
        let exporter = FakeExporter::default();
        provider.start(&exporter);
        assert_eq!(
            exporter.exported.borrow().as_slice(),
            &[(
                DRIVE_FILE_STREAM_INTERFACE.to_string(),
                DRIVE_FILE_STREAM_OPEN_IPC_CHANNEL_METHOD.to_string()
            )]
        );
    }

    #[test]
    fn missing_string_argument_is_invalid_args() {
        let provider = DriveFileStreamServiceProvider::default();
        let result = provider.handle_open_ipc_channel(OpenIpcChannelRequest {
            id: None,
            fd: Some(pipe_fd()),
        });
        assert_eq!(
            result,
            Err(MethodError {
                name: DBUS_ERROR_INVALID_ARGS,
                message: "First argument is not string.",
            })
        );
    }

    #[test]
    fn missing_fd_argument_is_invalid_args() {
        let provider = DriveFileStreamServiceProvider::default();
        let result = provider.handle_open_ipc_channel(OpenIpcChannelRequest {
            id: Some("token".to_string()),
            fd: None,
        });
        assert_eq!(
            result,
            Err(MethodError {
                name: DBUS_ERROR_INVALID_ARGS,
                message: "Second argument is not FD.",
            })
        );
    }

    #[test]
    fn unknown_token_fails_to_open_ipc() {
        let provider = DriveFileStreamServiceProvider::default();
        let result = provider.handle_open_ipc_channel(OpenIpcChannelRequest {
            id: Some("no-such-token".to_string()),
            fd: Some(pipe_fd()),
        });
        assert_eq!(
            result,
            Err(MethodError {
                name: DBUS_ERROR_FAILED,
                message: "Failed to open IPC",
            })
        );
    }
}

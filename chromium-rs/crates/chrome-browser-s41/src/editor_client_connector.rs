// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/editor_client_connector.{h,cc}`.
//!
//! The C++ holds a `mojo::AssociatedRemote` of `orca::mojom::EditorClientConnector`.
//! No crate here has the orca mojom, so the remote is the
//! [`EditorClientConnectorRemote`] trait. The caller supplies it, and its
//! `bind_editor_client` forwards the receiver, as the mojom call does.

/// The calls of `orca::mojom::EditorClientConnector` that this class makes.
pub trait EditorClientConnectorRemote {
    /// `BindEditorClient`: passes the receiver of an `EditorClient` to the
    /// service, which binds it.
    fn bind_editor_client(&self, editor_client_receiver: EditorClientReceiver);
}

/// The receiver of an `orca::mojom::EditorClient`, as an opaque value that the
/// service binds.
pub type EditorClientReceiver = Box<dyn std::any::Any + Send>;

/// Holds the connector remote and passes on the binding of the editor client.
pub struct EditorClientConnector {
    editor_client_connector_remote: Box<dyn EditorClientConnectorRemote>,
}

impl EditorClientConnector {
    /// Takes the remote of the connector that the service sends.
    pub fn new(remote: Box<dyn EditorClientConnectorRemote>) -> Self {
        Self {
            editor_client_connector_remote: remote,
        }
    }

    /// Passes `editor_client` on to the service, which binds it.
    pub fn bind_editor_client(&self, editor_client: EditorClientReceiver) {
        self.editor_client_connector_remote
            .bind_editor_client(editor_client);
    }
}

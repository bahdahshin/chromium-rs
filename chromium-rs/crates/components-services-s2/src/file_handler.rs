// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/file_handler.{h,cc}`.

use std::collections::BTreeSet;

use chromium_base::value::{Dict, List, Value};
use url_s2::gurl::GURL;

/// `apps::FileHandler::AcceptEntry`: a MIME type and the file extensions that
/// the handler accepts for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AcceptEntry {
    /// A MIME type that can be handled by the file handler.
    pub mime_type: String,
    /// One or more file extensions for the MIME type.
    pub file_extensions: BTreeSet<String>,
}

impl AcceptEntry {
    /// `FileHandler::AcceptEntry::AsDebugValue`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        root.insert(
            "mime_type".to_owned(),
            Value::String(self.mime_type.clone()),
        );
        let file_extensions: List = self
            .file_extensions
            .iter()
            .map(|extension| Value::String(extension.clone()))
            .collect();
        root.insert("file_extensions".to_owned(), Value::List(file_extensions));
        Value::Dict(root)
    }
}

/// `apps::FileHandler::LaunchType`: how the app is launched when several files
/// are opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LaunchType {
    #[default]
    SingleClient,
    MultipleClients,
}

/// `apps::FileHandler`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileHandler {
    /// The URL that is navigated to when dispatching on a file with a matching
    /// MIME type or file extension.
    pub action: GURL,
    /// The user-visible name for the file type, such as "ACME Word Processor
    /// document file". May be empty. Kept as UTF-16, as in C++.
    pub display_name: Vec<u16>,
    /// The MIME type to file extensions mappings that the handler matches on.
    pub accept: Vec<AcceptEntry>,
    pub launch_type: LaunchType,
}

/// `apps::FileHandlers`.
pub type FileHandlers = Vec<FileHandler>;

impl FileHandler {
    /// `FileHandler::AsDebugValue`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        let accept_json: List = self
            .accept
            .iter()
            .map(AcceptEntry::as_debug_value)
            .collect();
        root.insert("accept".to_owned(), Value::List(accept_json));
        // The canonical spec of a GURL is ASCII, so the conversion is exact.
        root.insert(
            "action".to_owned(),
            Value::String(String::from_utf8_lossy(self.action.spec()).into_owned()),
        );
        root.insert(
            "name".to_owned(),
            Value::String(String::from_utf16_lossy(&self.display_name)),
        );
        let launch_type = match self.launch_type {
            LaunchType::SingleClient => "kSingleClient",
            LaunchType::MultipleClients => "kMultipleClients",
        };
        root.insert(
            "launch_type".to_owned(),
            Value::String(launch_type.to_owned()),
        );
        Value::Dict(root)
    }
}

/// `GetMimeTypesFromFileHandlers`: the MIME types of all handlers.
pub fn get_mime_types_from_file_handlers(file_handlers: &[FileHandler]) -> BTreeSet<String> {
    let mut mime_types = BTreeSet::new();
    for file_handler in file_handlers {
        mime_types.extend(get_mime_types_from_file_handler(file_handler));
    }
    mime_types
}

/// `GetMimeTypesFromFileHandler`: the MIME types of one handler.
pub fn get_mime_types_from_file_handler(file_handler: &FileHandler) -> BTreeSet<String> {
    file_handler
        .accept
        .iter()
        .map(|accept_entry| accept_entry.mime_type.clone())
        .collect()
}

/// `GetFileExtensionsFromFileHandlers`: the lower-case file extensions of all
/// handlers.
pub fn get_file_extensions_from_file_handlers(file_handlers: &[FileHandler]) -> BTreeSet<String> {
    let mut file_extensions = BTreeSet::new();
    for file_handler in file_handlers {
        file_extensions.extend(get_file_extensions_from_file_handler(file_handler));
    }
    file_extensions
}

/// `GetFileExtensionsFromFileHandler`: the lower-case file extensions of one
/// handler. Only ASCII letters are changed, as `base::ToLowerASCII` does.
pub fn get_file_extensions_from_file_handler(file_handler: &FileHandler) -> BTreeSet<String> {
    let mut file_extensions = BTreeSet::new();
    for accept_entry in &file_handler.accept {
        for extension in &accept_entry.file_extensions {
            file_extensions.insert(extension.to_ascii_lowercase());
        }
    }
    file_extensions
}

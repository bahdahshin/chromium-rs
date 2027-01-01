// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/child_process_data.{h,cc}`.

use chromium_mojom::sandbox::policy::mojom::sandbox::Sandbox;
use content_public_s1::child_process_id::ChildProcessId;

/// `content::ChildProcessData`: what the browser knows about a child process.
#[derive(Clone, Debug, PartialEq)]
pub struct ChildProcessData {
    /// The type of the process. See the `ProcessType` enum for the well-known
    /// process types.
    pub process_type: i32,
    /// The name of the process, as UTF-16 code units. It may hold unpaired
    /// surrogates, as `std::u16string` does.
    pub name: Vec<u16>,
    /// The non-localized name of the process used for metrics reporting.
    pub metrics_name: String,
    /// The sandbox that this process was launched with. It may be unset before
    /// the process is launched.
    pub sandbox_type: Option<Sandbox>,
    /// The unique identifier of this child process. It is not a process ID.
    child_process_id: ChildProcessId,
}

impl ChildProcessData {
    /// The constructor of the C++ class.
    pub fn new(process_type: i32, id: ChildProcessId) -> Self {
        Self {
            process_type,
            name: Vec::new(),
            metrics_name: String::new(),
            sandbox_type: None,
            child_process_id: id,
        }
    }

    /// `GetChildProcessId()`.
    pub fn get_child_process_id(&self) -> &ChildProcessId {
        &self.child_process_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_keeps_type_and_id() {
        let id = ChildProcessId::default();
        let data = ChildProcessData::new(3, id);
        assert_eq!(data.process_type, 3);
        assert_eq!(data.get_child_process_id(), &id);
        assert!(data.name.is_empty());
        assert!(data.metrics_name.is_empty());
        assert_eq!(data.sandbox_type, None);
    }

    #[test]
    fn clone_keeps_the_sandbox_and_name() {
        let mut data = ChildProcessData::new(1, ChildProcessId::default());
        data.name = "name".encode_utf16().collect();
        data.sandbox_type = Some(Sandbox::default());
        let copy = data.clone();
        assert_eq!(copy, data);
    }
}

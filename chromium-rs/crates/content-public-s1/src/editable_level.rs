// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/editable_level.h`.

/// `content::EditableLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditableLevel {
    NotEditable,
    PlaintextEditable,
    RichlyEditable,
}

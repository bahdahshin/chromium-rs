// Copyright (C) 2013 Google Inc. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/renderer/modules/indexeddb/indexed_db.h`: the kinds of
//! cursor of IndexedDB.

/// `blink::indexed_db::CursorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CursorType {
    /// `kCursorKeyAndValue = 0`.
    KeyAndValue = 0,
    /// `kCursorKeyOnly`.
    KeyOnly = 1,
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/originating_process_id.h` and `.cc`.

use std::hash::{Hash, Hasher};

use crate::renderer_process_id::RendererProcessId;

/// This is the magic legacy value for the browser process. It is kept for now
/// during the transition: the browser process is written and hashed as this
/// integer, as in C++. The hash values are not the same as C++ `std::hash`.
const BROWSER_PROCESS_ID: i32 = 0;

/// `network::OriginatingProcessId`: a process that a network context is owned
/// by. This is the browser process, or a specific untrusted renderer process.
///
/// The default value is a renderer process with an invalid ID, which is null.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OriginatingProcessId {
    /// `None` for the browser process, otherwise the renderer process.
    process_id: Option<RendererProcessId>,
}

impl Default for OriginatingProcessId {
    /// `OriginatingProcessId()`: an invalid renderer process.
    fn default() -> Self {
        Self {
            process_id: Some(RendererProcessId::default()),
        }
    }
}

impl OriginatingProcessId {
    /// `OriginatingProcessId(std::optional<RendererProcessId>&&)`.
    ///
    /// The ID of a renderer process is never the browser process ID 0.
    fn from_optional(maybe_process_id: Option<RendererProcessId>) -> Self {
        debug_assert!(
            maybe_process_id.is_none_or(|id| id.value() != BROWSER_PROCESS_ID),
            "a renderer process cannot have the browser process ID"
        );
        Self {
            process_id: maybe_process_id,
        }
    }

    /// `OriginatingProcessId::browser()`: the browser process.
    pub fn browser() -> Self {
        Self::from_optional(None)
    }

    /// `OriginatingProcessId::renderer(RendererProcessId&&)`: a child renderer
    /// process.
    pub fn renderer(process_id: RendererProcessId) -> Self {
        Self::from_optional(Some(process_id))
    }

    /// `OriginatingProcessId::is_browser()`.
    pub fn is_browser(&self) -> bool {
        self.process_id.is_none()
    }

    /// `OriginatingProcessId::renderer_process_id()`.
    ///
    /// # Panics
    ///
    /// The C++ code has a `CHECK` here: it is a bug to call this for the
    /// browser process.
    pub fn renderer_process_id(&self) -> &RendererProcessId {
        let Some(process_id) = &self.process_id else {
            panic!("renderer_process_id() called for the browser process");
        };
        process_id
    }

    /// `OriginatingProcessId::is_null()`: true for an invalid renderer process.
    pub fn is_null(&self) -> bool {
        self.process_id.is_some_and(|id| !id.is_valid())
    }

    /// `OriginatingProcessId::GetUnsafeValue()`.
    pub fn get_unsafe_value(&self) -> i32 {
        if self.is_browser() {
            BROWSER_PROCESS_ID
        } else {
            self.renderer_process_id().get_unsafe_value()
        }
    }

    /// `OriginatingProcessId::FromUnsafeValue(int32_t)`.
    pub fn from_unsafe_value(process_id: i32) -> Self {
        if process_id == BROWSER_PROCESS_ID {
            Self::browser()
        } else {
            Self::renderer(RendererProcessId::from_unsafe_value(process_id))
        }
    }

    /// `explicit operator bool()`: true if this is not null.
    pub fn is_valid(&self) -> bool {
        !self.is_null()
    }
}

/// The part of `perfetto::TracedValue` that [`write_into_traced_value`] uses.
pub trait TracedValue {
    /// `TracedValue::WriteInt64`.
    fn write_int64(&mut self, value: i64);
}

/// `network::WriteIntoTracedValue(TracedValue, const OriginatingProcessId&)`.
/// The browser process is written as the legacy value 0, and a renderer as its
/// process ID.
pub fn write_into_traced_value(context: &mut dyn TracedValue, process: &OriginatingProcessId) {
    if process.is_browser() {
        context.write_int64(i64::from(BROWSER_PROCESS_ID));
    } else {
        context.write_int64(i64::from(process.renderer_process_id().get_unsafe_value()));
    }
}

/// `std::hash<network::OriginatingProcessId>`. The browser process hashes as
/// the legacy value 0.
impl Hash for OriginatingProcessId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        if self.is_browser() {
            BROWSER_PROCESS_ID.hash(state);
        } else {
            self.renderer_process_id().hash(state);
        }
    }
}

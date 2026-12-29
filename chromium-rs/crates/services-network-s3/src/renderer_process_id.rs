// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/renderer_process_id.h`.

use content_public_s1::id_type::IdType;

/// The tag that tells renderer process IDs apart from other IDs. In C++ it is
/// `class RendererProcessTag`, which is never defined.
pub enum RendererProcessTag {}

/// `network::RendererProcessId`: an opaque ID that identifies a child renderer
/// process. It mirrors `content::ChildProcessId`, without the dependency on
/// content. It is `base::IdType<RendererProcessTag, int32_t, -1, 1, 0>`, so the
/// invalid value is -1. The ID generator starts at 1 and is not ported here.
pub type RendererProcessId = IdType<RendererProcessTag, -1>;

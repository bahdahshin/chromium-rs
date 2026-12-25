// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `content/public` and `content/common`
//! headers.
//!
//! ## Files ported
//!
//! - `content/public/browser/site_instance.h`, in [`site_instance`].
//! - `content/public/browser/browsing_instance_id.h`, in
//!   [`browsing_instance_id`].
//! - `content/public/browser/site_instance_process_assignment.h`, in
//!   [`site_instance_process_assignment`].
//!
//! ## Not ported
//!
//! - `content/common/content_export.h`: the `CONTENT_EXPORT` macro only sets
//!   symbol visibility, and has no meaning in Rust.
//! - `base/types/id_type.h`: only the parts that these headers use are in
//!   [`id_type`]. The generator and the extra invalid values are not ported.
//!
//! ## Tests not ported
//!
//! - None: the C++ directories have no unit tests for these headers.
//!
//! ## Differences from the C++
//!
//! - `SiteInstance` is a trait. Its non-const methods take `&self`. The
//!   `scoped_refptr` is an associated type, `Self::Ref`, which must `Deref`
//!   to the implementation.
//! - The types of other files are associated types: `BrowserContext`,
//!   `RenderProcessHost`, `SecurityPrincipal`, `StoragePartitionConfig`,
//!   `IsolatedOriginSource`, the pass key of `GetOrCreateProcess` and the
//!   trace context of `WriteIntoTrace`.
//! - `StartIsolatingSite` has no default for `should_persist`: callers pass
//!   `true` where C++ leaves the default.
//! - `GetProcess` returns `None` where the C++ pointer is null.

pub mod browsing_instance_id;
pub mod id_type;
pub mod site_instance;
pub mod site_instance_process_assignment;

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/loopback_source.h`.

use crate::muteable::Muteable;
use crate::snoopable::Snoopable;

/// `audio::LoopbackSource`: a source that can be snooped and muted. The C++
/// class adds nothing to its two bases.
pub trait LoopbackSource: Snoopable + Muteable {}

impl<T: Snoopable + Muteable + ?Sized> LoopbackSource for T {}

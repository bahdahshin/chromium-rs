// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The error codes of the protocol. Ports `remoting/protocol/errors.h`, which
//! only names the error codes of `remoting/base`.

pub use remoting_base_s1::errors::{error_code_to_string, parse_error_code, ErrorCode};

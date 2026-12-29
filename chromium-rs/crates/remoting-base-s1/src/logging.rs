// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Host logging. Ports `remoting/base/logging.{h,cc}`.
//!
//! `HOST_LOG` and `HOST_DLOG` are `LOG(INFO)` and `DLOG(INFO)`. The port does
//! not have `LOG`, so they are not ported. `kRemotingHostLogProviderGuid` is
//! only compiled for Windows.

use chromium_base::command_line::CommandLine;

/// Whether the build sets `WEBRTC_VERBOSE_LOGGING`. This port does not.
pub const WEBRTC_VERBOSE_LOGGING: bool = false;

/// Initializes the logging that is common to all host builds.
pub fn init_host_logging_common(command_line: &mut CommandLine) {
    if WEBRTC_VERBOSE_LOGGING {
        command_line.append_switch("vmodule", "*/webrtc/*=1");
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Command line tool of `components/safe_browsing/content/resources/real_time_url_checks_allowlist/v5_rice_decoder_tool.cc`.
//!
//! Reads a serialized `BatchGetHashListsResponse` from standard input, and
//! writes the 16-byte prefixes of the decoded `gca-32b` hashes to standard
//! output. On an error it prints the message to standard error and exits with
//! status 1. The decoding is [`decode_gca_32b_prefixes`].

use std::io::{self, Read, Write};
use std::process::ExitCode;

use components_safe_browsing_s1::v5_rice_decoder_tool::decode_gca_32b_prefixes;

fn main() -> ExitCode {
    // As the C++ tool does, read until the end of the stream, and do not check
    // the error: an input that fails halfway is decoded as far as it was read.
    let mut input = Vec::new();
    let _ = io::stdin().lock().read_to_end(&mut input);

    match decode_gca_32b_prefixes(&input) {
        Ok(prefixes) => {
            let mut stdout = io::stdout().lock();
            // The C++ tool does not check the write either.
            let _ = stdout.write_all(&prefixes);
            let _ = stdout.flush();
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

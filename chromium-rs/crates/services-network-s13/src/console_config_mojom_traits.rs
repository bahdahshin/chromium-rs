// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/tracing/public/mojom/console_config_mojom_traits.h` and `.cc`.
//!
//! The traits of `tracing::mojom::ConsoleConfig` and of its `ConsoleOutput`
//! enum, for the Perfetto `ConsoleConfig` of `services-tracing-s4`.

use chromium_mojom::services::tracing::public::mojom::perfetto_service::ConsoleOutput;
use services_tracing_s4::perfetto::gen::{ConsoleConfig, Output};

/// `EnumTraits<ConsoleOutput, perfetto::...::Output>::ToMojom()`.
pub fn output_to_mojom(input: Output) -> ConsoleOutput {
    match input {
        Output::OutputUnspecified => ConsoleOutput::kOutputUnspecified,
        Output::OutputStdout => ConsoleOutput::kOutputStdOut,
        Output::OutputStderr => ConsoleOutput::kOutputStdErr,
    }
}

/// `EnumTraits<ConsoleOutput, perfetto::...::Output>::FromMojom()`.
pub fn output_from_mojom(input: ConsoleOutput) -> Output {
    match input {
        ConsoleOutput::kOutputUnspecified => Output::OutputUnspecified,
        ConsoleOutput::kOutputStdOut => Output::OutputStdout,
        ConsoleOutput::kOutputStdErr => Output::OutputStderr,
    }
}

/// `StructTraits::output()`: the output of a config.
pub fn output(src: &ConsoleConfig) -> Output {
    src.output
}

/// `StructTraits::enable_colors()`: whether a config enables colors.
pub fn enable_colors(src: &ConsoleConfig) -> bool {
    src.enable_colors
}

/// `StructTraits::Read()`. The output comes as its wire number, which is what
/// `ReadOutput` reads. An unknown number makes the read fail, so `None` is
/// returned, and the whole message is rejected.
pub fn read(output_number: i32, enable_colors: bool) -> Option<ConsoleConfig> {
    let output = output_from_mojom(ConsoleOutput::from_i32(output_number)?);
    Some(ConsoleConfig {
        output,
        enable_colors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_numbers_round_trip() {
        for output in [
            Output::OutputUnspecified,
            Output::OutputStdout,
            Output::OutputStderr,
        ] {
            assert_eq!(output_from_mojom(output_to_mojom(output)), output);
        }
    }

    #[test]
    fn read_rejects_an_unknown_output_number() {
        assert_eq!(read(3, true), None);
        assert_eq!(
            read(2, true),
            Some(ConsoleConfig {
                output: Output::OutputStderr,
                enable_colors: true,
            })
        );
    }
}

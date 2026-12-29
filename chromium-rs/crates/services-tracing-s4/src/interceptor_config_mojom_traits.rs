// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/tracing/public/mojom/interceptor_config_mojom_traits.{h,cc}.
//!
//! The C++ getters are the fields of [`InterceptorConfig`]. The C++ `Read` is
//! [`interceptor_config_from_mojom`]. The `ConsoleConfig` conversions are here,
//! because the C++ `Read` uses `ConsoleConfig`'s `Read`, which is in
//! console_config_mojom_traits, a file outside this crate.

use chromium_mojom::services::tracing::public::mojom::perfetto_service as wire;

use crate::perfetto::gen::{ConsoleConfig, InterceptorConfig, Output};

/// The mojom form of a `ConsoleConfig::Output`.
fn output_to_mojom(output: Output) -> wire::ConsoleOutput {
    match output {
        Output::OutputUnspecified => wire::ConsoleOutput::kOutputUnspecified,
        Output::OutputStdout => wire::ConsoleOutput::kOutputStdOut,
        Output::OutputStderr => wire::ConsoleOutput::kOutputStdErr,
    }
}

/// The `ConsoleConfig::Output` of a mojom value.
fn output_from_mojom(output: wire::ConsoleOutput) -> Output {
    match output {
        wire::ConsoleOutput::kOutputUnspecified => Output::OutputUnspecified,
        wire::ConsoleOutput::kOutputStdOut => Output::OutputStdout,
        wire::ConsoleOutput::kOutputStdErr => Output::OutputStderr,
    }
}

/// The mojom form of a `perfetto::protos::gen::InterceptorConfig`.
pub(crate) fn interceptor_config_to_mojom(src: &InterceptorConfig) -> wire::InterceptorConfig {
    wire::InterceptorConfig {
        name: src.name.clone(),
        console_config: src.console_config.map(|console| wire::ConsoleConfig {
            output: output_to_mojom(console.output),
            enable_colors: console.enable_colors,
        }),
    }
}

/// `StructTraits<InterceptorConfigDataView, InterceptorConfig>::Read`. `None`
/// if the name is empty, or if a console config is present under a name other
/// than `console`.
pub(crate) fn interceptor_config_from_mojom(
    data: wire::InterceptorConfig,
) -> Option<InterceptorConfig> {
    if data.name.is_empty() {
        return None;
    }
    let console_config = data.console_config.map(|console| ConsoleConfig {
        output: output_from_mojom(console.output),
        enable_colors: console.enable_colors,
    });
    if console_config.is_some() && data.name != "console" {
        // Config present when it shouldn't be.
        return None;
    }
    Some(InterceptorConfig {
        name: data.name,
        console_config,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_name_is_rejected() {
        let data = wire::InterceptorConfig {
            name: String::new(),
            console_config: None,
        };
        assert_eq!(None, interceptor_config_from_mojom(data));
    }

    #[test]
    fn console_config_needs_the_console_name() {
        let console = Some(wire::ConsoleConfig {
            output: wire::ConsoleOutput::kOutputStdOut,
            enable_colors: false,
        });
        let other = wire::InterceptorConfig {
            name: "other".to_owned(),
            console_config: console.clone(),
        };
        assert_eq!(None, interceptor_config_from_mojom(other));
        let console_named = wire::InterceptorConfig {
            name: "console".to_owned(),
            console_config: console,
        };
        let config = interceptor_config_from_mojom(console_named).expect("reads");
        assert_eq!(
            Some(Output::OutputStdout),
            config.console_config.map(|c| c.output)
        );
    }

    #[test]
    fn name_without_console_config_reads() {
        let data = wire::InterceptorConfig {
            name: "other".to_owned(),
            console_config: None,
        };
        let config = interceptor_config_from_mojom(data).expect("reads");
        assert_eq!("other", config.name);
        assert_eq!(None, config.console_config);
    }
}

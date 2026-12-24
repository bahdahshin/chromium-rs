// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! One module per compared crate. Each has a `generate` function that makes an
//! input, and a `run` function that mirrors the C++ driver of the same name.

use crate::input::{In, Rng};
use crate::output::Out;

mod h264_parser;
mod http_chunked_decoder;
mod http_util;
mod mp2t_parser;
mod mp4_audio;
mod parsed_cookie;
mod query_parser;
mod substring_set_matcher;
mod vp8_parser;
mod vp9_parser;
mod webm_elements;
mod webm_parser;
mod websocket_frames;

pub struct Component {
    pub name: &'static str,
    /// Name of the C++ program.
    pub driver: &'static str,
    pub generate: fn(&mut Rng) -> Vec<u8>,
    pub run: fn(&mut In, &mut Out),
    /// Sanitizer messages for inputs on which the C++ has undefined behavior
    /// that the port documents. All parts of an entry must be in the message.
    pub undefined: &'static [&'static [&'static str]],
}

macro_rules! component {
    ($name:literal, $module:ident) => {
        component!($name, $name, $module::generate, $module)
    };
    ($name:literal, $driver:literal, $generate:expr, $module:ident) => {
        Component {
            name: $name,
            driver: $driver,
            generate: $generate,
            run: $module::run,
            undefined: &[],
        }
    };
}

pub const COMPONENTS: &[Component] = &[
    component!("substring-set-matcher", substring_set_matcher),
    component!("vp8-parser", vp8_parser),
    Component {
        undefined: &[&["media/parsers/h264_poc.cc", "signed integer overflow"]],
        ..component!("h264-parser", h264_parser)
    },
    component!("vp9-parser", vp9_parser),
    component!("webm-parser", webm_parser),
    component!("mp2t-parser", mp2t_parser),
    component!("websocket-frames", websocket_frames),
    component!("http-util", http_util),
    component!("parsed-cookie", parsed_cookie),
    component!("mp4-audio", mp4_audio),
    component!("http-chunked-decoder", http_chunked_decoder),
    component!(
        "query-parser-ascii",
        "query-parser",
        query_parser::generate_ascii,
        query_parser
    ),
    component!(
        "query-parser-european",
        "query-parser",
        query_parser::generate_european,
        query_parser
    ),
    component!(
        "query-parser-other",
        "query-parser",
        query_parser::generate_other,
        query_parser
    ),
];

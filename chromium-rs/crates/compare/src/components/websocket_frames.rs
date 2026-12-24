// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use websocket_frames::deflate_parameters::{ContextTakeOverMode, WebSocketDeflateParameters};
use websocket_frames::extension_parser::parse_websocket_extensions;
use websocket_frames::frame::{
    frame_header_size, mask_payload, parse_close_frame, write_frame_header, MaskingKey,
    WebSocketFrameHeader,
};
use websocket_frames::frame_parser::WebSocketFrameParser;

use crate::fields;
use crate::input::{put_split, In, Rng};
use crate::output::Out;

const EXTENSION_WORDS: &[&str] = &[
    "permessage-deflate",
    "permessage-deflate",
    "permessage-deflate",
    "permessage-foo",
    "; ",
    "; ",
    ";",
    ";",
    ", ",
    ",",
    "=",
    " ",
    "\t",
    "server_no_context_takeover",
    "client_no_context_takeover",
    "server_max_window_bits=8",
    "server_max_window_bits=15",
    "server_max_window_bits=\"10\"",
    "server_max_window_bits",
    "client_max_window_bits",
    "client_max_window_bits=9",
    "client_max_window_bits=16",
    "client_max_window_bits=08",
    "client_max_window_bits=\"1\\2\"",
    "\"",
    "\\",
    "x=\"a b\"",
    "foo",
    "bar=baz",
];

const PARAMETERS: &[&str] = &[
    "server_no_context_takeover",
    "client_no_context_takeover",
    "server_max_window_bits=8",
    "server_max_window_bits=15",
    "server_max_window_bits=\"10\"",
    "server_max_window_bits",
    "client_max_window_bits",
    "client_max_window_bits=9",
    "client_max_window_bits=\"1\\2\"",
    "client_max_window_bits=7",
    "foo",
    "bar=baz",
];

fn frame(rng: &mut Rng) -> Vec<u8> {
    let length = match rng.range(0, 9) {
        0 => rng.range(120, 130) as u64,
        1 => rng.range(65530, 65540) as u64,
        2 => rng.edge(),
        _ => rng.range(0, 20) as u64,
    };
    let shortest = match length {
        0..=125 => 0,
        126..=0xffff => 126,
        _ => 127,
    };
    let form = if rng.one_in(20) {
        *rng.pick(&[0, 126, 127])
    } else {
        shortest
    };
    let masked = rng.one_in(2);
    let mask = if masked { 0x80 } else { 0 };
    let mut out = vec![rng.u8()];
    match form {
        126 => {
            out.push(mask | 126);
            out.extend_from_slice(&(length as u16).to_be_bytes());
        }
        127 => {
            out.push(mask | 127);
            out.extend_from_slice(&length.to_be_bytes());
        }
        _ => out.push(mask | length.min(125) as u8),
    }
    if masked {
        out.extend(rng.bytes(4));
    }
    // Long payloads are cut, except for the ones that test the 16-bit form.
    let payload = if length < 200 || rng.one_in(40) {
        length.min(66_000)
    } else {
        50
    };
    out.extend(rng.bytes(payload as usize));
    out
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 1, 2, 3, 4, 4, 4]);
    let mut out = vec![mode];
    match mode {
        0 => {
            let mut data = Vec::new();
            for _ in 0..rng.range(1, 5) {
                data.extend(frame(rng));
            }
            if rng.one_in(5) {
                rng.mutate(&mut data);
            }
            put_split(rng, &mut out, &data);
        }
        1 => {
            out.extend(rng.bytes(2));
            out.extend_from_slice(&rng.edge().to_le_bytes());
            out.extend(rng.bytes(5));
        }
        2 => {
            out.extend(rng.bytes(4));
            out.extend_from_slice(&rng.edge().to_le_bytes());
            out.push(rng.u8());
            let len = if rng.one_in(4) {
                rng.range(0, 300)
            } else {
                rng.range(0, 40)
            };
            out.extend(rng.bytes(len));
        }
        3 => {
            let code = if rng.one_in(2) {
                rng.range(990, 5010) as u16
            } else {
                rng.u64() as u16
            };
            let mut data = code.to_be_bytes().to_vec();
            let words = [
                "bye",
                " ",
                "\u{e9}",
                "\u{20ac}",
                "\u{1f600}",
                "\u{ffff}",
                "\u{fdd0}",
                "\0",
            ];
            data.extend(rng.text(&words, 6));
            if rng.one_in(4) {
                data.extend_from_slice(rng.pick(&[
                    &b"\xed\xa0\x80"[..],
                    b"\xc0\x80",
                    b"\xf4\x90\x80\x80",
                    b"\xe2\x82",
                ]));
            }
            if rng.one_in(10) {
                data.truncate(rng.range(0, 3));
            }
            out.extend(data);
        }
        _ => {
            if rng.one_in(3) {
                out.extend(rng.text(EXTENSION_WORDS, 12));
            } else {
                for index in 0..rng.range(1, 4) {
                    if index > 0 {
                        out.extend_from_slice(b", ");
                    }
                    out.extend_from_slice(b"permessage-deflate");
                    for _ in 0..rng.range(0, 4) {
                        out.extend_from_slice(rng.pick(&["; ", ";", " ;\t"]).as_bytes());
                        out.extend_from_slice(rng.pick(PARAMETERS).as_bytes());
                    }
                }
            }
        }
    }
    out
}

fn key(input: &mut In) -> MaskingKey {
    MaskingKey::new([input.u8(), input.u8(), input.u8(), input.u8()])
}

fn decode(input: &mut In, out: &mut Out) {
    let mut parser = WebSocketFrameParser::new();
    while !input.is_empty() {
        let mut data = input.block().to_vec();
        let mut chunks = Vec::new();
        out.f("ok", parser.decode(&mut data, &mut chunks).is_ok());
        for chunk in &chunks {
            out.accept();
            if let Some(h) = &chunk.header {
                fields!(out, h, fin reserved1 reserved2 reserved3 opcode masked payload_length);
                out.f("key", h.masking_key.key);
            }
            out.f("final_chunk", chunk.final_chunk);
            out.hex("payload", &*chunk.payload);
        }
        out.f("error", parser.error().map_or(0, |e| e.close_code()));
    }
}

fn write(input: &mut In, out: &mut Out) {
    let flags = input.u8();
    let mut header = WebSocketFrameHeader::new(input.u8() % 16);
    header.fin = flags & 1 != 0;
    header.reserved1 = flags & 2 != 0;
    header.reserved2 = flags & 4 != 0;
    header.reserved3 = flags & 8 != 0;
    header.masked = flags & 16 != 0;
    header.payload_length = input.u64();
    let key = key(input);
    let mut buffer = vec![0; usize::from(input.u8() % 20)];
    out.f("size", frame_header_size(&header));
    match write_frame_header(&header, header.masked.then_some(&key), &mut buffer) {
        Ok(size) => {
            out.accept();
            out.f("result", size);
            out.hex("buffer", &buffer);
        }
        // net::ERR_INVALID_ARGUMENT
        Err(_) => out.f("result", -4),
    }
}

fn mask(input: &mut In, out: &mut Out) {
    let key = key(input);
    let offset = input.u64();
    let skip = usize::from(input.u8() % 16);
    let mut data = input.rest().to_vec();
    let skip = skip.min(data.len());
    mask_payload(&key, offset, &mut data[skip..]);
    out.accept();
    out.hex("data", &data);
}

fn close(input: &mut In, out: &mut Out) {
    let result = parse_close_frame(input.rest());
    if result.error.is_none() {
        out.accept();
    }
    out.f("code", result.code);
    out.hex("reason", result.reason.as_bytes());
    out.hex("error", result.error.unwrap_or("none").as_bytes());
}

fn extensions(input: &mut In, out: &mut Out) {
    let extensions = parse_websocket_extensions(input.rest());
    let mut all = Vec::new();
    for extension in &extensions {
        out.accept();
        out.hex("name", extension.name().as_bytes());
        for parameter in extension.parameters() {
            out.hex("parameter", parameter.name().as_bytes());
            out.f("has_value", parameter.has_value());
            out.hex("value", parameter.value().as_bytes());
        }
        out.hex("text", extension.to_string().as_bytes());
        for other in &extensions {
            out.f("equivalent", extension.equivalent(other));
        }
        let p = match WebSocketDeflateParameters::from_extension(extension) {
            Ok(p) => p,
            Err(error) => {
                out.hex("message", error.to_string().as_bytes());
                continue;
            }
        };
        out.hex("message", b"");
        let take_over = ContextTakeOverMode::TakeOver;
        out.f(
            "server_mode",
            p.server_context_take_over_mode() == take_over,
        );
        out.f(
            "client_mode",
            p.client_context_take_over_mode() == take_over,
        );
        out.f("server_specified", p.is_server_max_window_bits_specified());
        out.f("client_specified", p.is_client_max_window_bits_specified());
        out.f("server_bits", p.permissive_server_max_window_bits());
        out.f("client_bits", p.permissive_client_max_window_bits());
        out.f("request", p.is_valid_as_request());
        let response = p.is_valid_as_response();
        out.f("response", response.is_ok());
        let message = response.map_or_else(|e| e.to_string(), |()| String::new());
        out.hex("message", message.as_bytes());
        out.hex("extension", p.as_extension().to_string().as_bytes());
        all.push(p);
    }
    for request in &all {
        for response in &all {
            if response.is_valid_as_response().is_ok() {
                out.f("compatible", request.is_compatible_with(response));
            }
        }
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 5 {
        0 => decode(input, out),
        1 => write(input, out),
        2 => mask(input, out),
        3 => close(input, out),
        _ => extensions(input, out),
    }
}

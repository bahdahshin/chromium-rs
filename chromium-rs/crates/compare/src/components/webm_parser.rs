// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::time::UNIX_EPOCH;

use webm_parser::constants::{ID_COLOUR, ID_INFO, ID_PROJECTION};
use webm_parser::{
    parse_element_header, VideoRotation, WebMColourParser, WebMInfoParser, WebMListParser,
    WebMParserClient, WebMProjectionParser,
};

use super::webm_elements::{Kind, LISTS};
use crate::input::{put_block, put_split, In, Rng};
use crate::output::Out;

/// Seconds between 1601-01-01, where `base::Time` starts, and 1970-01-01.
const WINDOWS_TO_UNIX_SECONDS: i64 = 11_644_473_600;

fn put_id(out: &mut Vec<u8>, id: u32) {
    let bytes = id.to_be_bytes();
    let skip = bytes.iter().position(|&b| b != 0).unwrap_or(3);
    out.extend_from_slice(&bytes[skip..]);
}

/// Element size, in the shortest or a longer form.
fn put_size(rng: &mut Rng, out: &mut Vec<u8>, size: u64) {
    let shortest = (1..8).find(|n| size < (1 << (7 * n)) - 1).unwrap_or(8);
    let len = if rng.one_in(8) {
        rng.range(shortest, 8)
    } else {
        shortest
    };
    let value = size | 1 << (7 * len);
    out.extend_from_slice(&value.to_be_bytes()[8 - len..]);
}

fn value(rng: &mut Rng, kind: Kind) -> Vec<u8> {
    match kind {
        Kind::UInt => {
            let number = if rng.one_in(3) {
                rng.edge()
            } else {
                rng.range(0, 4) as u64
            };
            let bytes = number.to_be_bytes();
            let skip = bytes.iter().position(|&b| b != 0).unwrap_or(7);
            let len = if rng.one_in(20) {
                rng.range(0, 9)
            } else {
                8 - skip
            };
            [
                vec![0; len.saturating_sub(8)],
                bytes[8 - len.min(8)..].to_vec(),
            ]
            .concat()
        }
        Kind::Float => {
            let number = match rng.range(0, 5) {
                0 => f64::from_bits(rng.u64()),
                1 => *rng.pick(&[
                    -1.0,
                    180.0,
                    -180.0,
                    180.5,
                    f64::NAN,
                    0.0,
                    90.0,
                    -90.0,
                    270.0,
                ]),
                _ => rng.range(0, 3600) as f64 / 10.0 - 180.0,
            };
            match rng.range(0, 20) {
                0..=8 => (number as f32).to_be_bytes().to_vec(),
                9..=18 => number.to_be_bytes().to_vec(),
                _ => {
                    let len = rng.range(0, 9);
                    rng.bytes(len)
                }
            }
        }
        _ => {
            let len = if rng.one_in(3) { 8 } else { rng.range(0, 12) };
            let mut bytes = rng.bytes(len);
            if kind == Kind::String && rng.one_in(2) {
                bytes.iter_mut().for_each(|b| *b = b'a' + *b % 26);
            }
            bytes
        }
    }
}

fn put_list(rng: &mut Rng, out: &mut Vec<u8>, id: u32, depth: usize) {
    let children = LISTS
        .iter()
        .find(|(list, _)| *list == id)
        .map_or(&[][..], |(_, children)| children);
    let mut body = Vec::new();
    let max = if children.len() > 8 { 7 } else { 4 };
    for _ in 0..rng.range(0, max) {
        if children.is_empty() || rng.one_in(25) {
            // Void, CRC-32 or an element that does not belong here.
            let list = rng.pick(LISTS).1;
            let any = rng.pick(list).1;
            put_id(&mut body, *rng.pick(&[0xec, 0xbf, any]));
            let data = value(rng, Kind::Binary);
            put_size(rng, &mut body, data.len() as u64);
            body.extend(data);
            continue;
        }
        let &(kind, child) = rng.pick(children);
        if kind == Kind::List {
            if depth > 0 {
                put_list(rng, &mut body, child, depth - 1);
            }
            continue;
        }
        put_id(&mut body, child);
        let data = value(rng, kind);
        put_size(rng, &mut body, data.len() as u64);
        body.extend(data);
    }
    put_id(out, id);
    match rng.range(0, 40) {
        0..=2 => out.push(0xff), // Unknown size.
        3 => out.extend_from_slice(&[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
        4 => {
            let size = rng.edge();
            put_size(rng, out, size >> 8);
        }
        _ => put_size(rng, out, body.len() as u64),
    }
    out.extend(body);
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = *rng.pick(&[0, 0, 0, 0, 0, 0, 1, 2, 2]);
    let mut out = vec![mode];
    match mode {
        0 => {
            let root = if rng.one_in(3) {
                *rng.pick(&[ID_COLOUR, ID_PROJECTION, 0x1f43_b675, 0x1853_8067])
            } else {
                rng.pick(LISTS).0
            };
            out.extend_from_slice(&root.to_le_bytes());
            let reject = if rng.one_in(10) { rng.range(1, 12) } else { 0 };
            out.extend_from_slice(&(reject as u16).to_le_bytes());
            let mut data = Vec::new();
            put_list(rng, &mut data, root, 4);
            if rng.one_in(3) {
                rng.mutate(&mut data);
            }
            put_split(rng, &mut out, &data);
        }
        1 => {
            let len = rng.range(0, 14);
            let mut data = rng.bytes(len);
            if let Some(first) = data.first_mut() {
                *first = *first >> rng.range(0, 8) | if rng.one_in(2) { 0x80 } else { 0 };
            }
            if rng.one_in(4) {
                data.iter_mut().skip(1).for_each(|b| *b = 0xff);
            }
            out.extend(data);
        }
        _ => {
            for _ in 0..rng.range(1, 3) {
                let mut data = Vec::new();
                put_list(rng, &mut data, ID_INFO, 1);
                if rng.one_in(3) {
                    rng.mutate(&mut data);
                }
                put_block(&mut out, &data);
            }
        }
    }
    out
}

struct Client<'a> {
    out: &'a mut Out,
    reject: u16,
    events: u16,
    colour: WebMColourParser,
    projection: WebMProjectionParser,
}

impl Client<'_> {
    fn accept(&mut self) -> bool {
        self.events = self.events.wrapping_add(1);
        self.events != self.reject
    }

    fn dump(&mut self) {
        let v = self.colour.values();
        let values = [
            v.matrix_coefficients,
            v.bits_per_channel,
            v.chroma_subsampling_horz,
            v.chroma_subsampling_vert,
            v.cb_subsampling_horz,
            v.cb_subsampling_vert,
            v.chroma_siting_horz,
            v.chroma_siting_vert,
            v.range,
            v.transfer_characteristics,
            v.primaries,
            v.max_content_light_level,
            v.max_frame_average_light_level,
        ];
        self.out.f("colour", values.map(|v| v.unwrap_or(-1)));
        let volume = self.colour.color_volume_metadata();
        self.out.f("volume_parsed", volume.is_some());
        if let Some(m) = volume {
            let values = [
                m.primary_r_x,
                m.primary_r_y,
                m.primary_g_x,
                m.primary_g_y,
                m.primary_b_x,
                m.primary_b_y,
                m.white_point_x,
                m.white_point_y,
                m.luminance_max,
                m.luminance_min,
            ];
            // The C++ stores these as float, with 0 for missing values.
            self.out
                .f("volume", values.map(|v| f64::from(v.unwrap_or(0.0) as f32)));
        }
        self.out.f("projection_valid", self.projection.validate());
        self.out
            .f("projection_type", self.projection.projection_type() as u8);
        let transformation = self.projection.video_transformation();
        let degrees = match transformation.rotation {
            VideoRotation::Rotate0 => 0u16,
            VideoRotation::Rotate90 => 90,
            VideoRotation::Rotate180 => 180,
            VideoRotation::Rotate270 => 270,
        };
        self.out.f("rotation", degrees);
        self.out.f("mirrored", transformation.mirrored);
    }
}

impl WebMParserClient for Client<'_> {
    fn on_list_start(&mut self, id: u32) -> bool {
        self.out.f("start", id);
        self.accept()
    }
    fn on_list_end(&mut self, id: u32) -> bool {
        self.out.f("end", id);
        if id == ID_PROJECTION && !self.projection.on_list_end(id) {
            return false;
        }
        self.accept()
    }
    fn on_uint(&mut self, id: u32, value: i64) -> bool {
        self.out.f("uint", id);
        self.out.f("value", value);
        self.accept()
    }
    fn on_float(&mut self, id: u32, value: f64) -> bool {
        self.out.f("float", id);
        self.out.f("value", value);
        self.accept()
    }
    fn on_binary(&mut self, id: u32, data: &[u8]) -> bool {
        self.out.f("binary", id);
        self.out.hex("value", data);
        self.accept()
    }
    fn on_string(&mut self, id: u32, value: &[u8]) -> bool {
        self.out.f("string", id);
        self.out.hex("value", value);
        self.accept()
    }
    fn list_client(&mut self, id: u32) -> Option<&mut dyn WebMParserClient> {
        match id {
            ID_COLOUR => Some(&mut self.colour),
            ID_PROJECTION => Some(&mut self.projection),
            _ => None,
        }
    }
}

fn list(input: &mut In, out: &mut Out) {
    let root = input.u32();
    let mut client = Client {
        reject: input.u16(),
        events: 0,
        colour: WebMColourParser::new(),
        projection: WebMProjectionParser::new(),
        out,
    };
    // The parser borrows the client, so its results are written afterwards.
    // The C++ driver writes them in between, so both use a separate buffer.
    let mut results = Out::default();
    let mut complete = false;
    {
        let mut parser = WebMListParser::new(root, &mut client).expect("root is a list");
        let mut pending: Vec<u8> = Vec::new();
        while !input.is_empty() {
            pending.extend_from_slice(input.block());
            let result = parser.parse(&pending);
            results.f("result", result.map_or(-1, |n| n as i64));
            results.f("complete", parser.is_parsing_complete());
            complete = parser.is_parsing_complete();
            let Ok(used) = result else { break };
            if complete {
                break;
            }
            pending.drain(..used);
        }
    }
    client.dump();
    out.line(&results.into_parts().0);
    if complete {
        out.accept();
    }
}

fn header(input: &mut In, out: &mut Out) {
    match parse_element_header(input.rest()) {
        Err(_) => out.f("result", -1),
        Ok(None) => out.f("result", 0),
        Ok(Some(header)) => {
            out.accept();
            out.f("result", header.header_size);
            out.f("id", header.id);
            // kWebMUnknownSize
            out.f("size", header.size.unwrap_or(0x00ff_ffff_ffff_ffff));
        }
    }
}

fn info(input: &mut In, out: &mut Out) {
    let mut parser = WebMInfoParser::default();
    while !input.is_empty() {
        let result = parser.parse(input.block());
        out.f("result", result.map_or(-1, |n| n as i64));
        if result.is_ok_and(|n| n > 0) {
            out.accept();
        }
        out.f("timecode_scale", parser.timecode_scale_ns().unwrap_or(-1));
        out.f("duration", parser.duration().unwrap_or(-1.0));
        let date = parser.date_utc().map_or(0, |date| {
            let micros = match date.duration_since(UNIX_EPOCH) {
                Ok(after) => after.as_micros() as i64,
                Err(before) => -(before.duration().as_micros() as i64),
            };
            micros + WINDOWS_TO_UNIX_SECONDS * 1_000_000
        });
        out.f("date", date);
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    match input.u8() % 3 {
        0 => list(input, out),
        1 => header(input, out),
        _ => info(input, out),
    }
}

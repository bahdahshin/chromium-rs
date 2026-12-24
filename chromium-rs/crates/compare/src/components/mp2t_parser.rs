// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;

use mp2t_parser::{
    BitReader, CatTable, Descriptors, EncryptionScheme, PatTable, PmtTable, TimestampUnroller,
    TsPacket, TsSection, TsSectionPsi,
};

use crate::input::{put_block, put_split, BitWriter, In, Rng};
use crate::output::Out;

fn descriptor(rng: &mut Rng) -> Vec<u8> {
    let tag = *rng.pick(&[5, 9, 9, 15, 10, 0, 255]);
    let mut w = BitWriter::default();
    match tag {
        5 => {
            w.bits(32, *rng.pick(&[0x4341_4d46, 0x4843_4541, 0x7a61_6163]));
            (0..rng.range(0, 6)).for_each(|_| w.bits(8, rng.u64()));
        }
        9 => {
            w.bits(16, if rng.one_in(3) { rng.u64() } else { 0x6365 });
            w.bits(16, rng.u64());
            if rng.one_in(2) {
                // The CENC form: "cbcs", a scheme version and one PSSH PID.
                w.bits(
                    32,
                    if rng.one_in(6) {
                        0x6365_6e63
                    } else {
                        0x6362_6373
                    },
                );
                w.bits(32, *rng.pick(&[0x0001_0000, 0x0001_0000, 0]));
                w.bits(8, *rng.pick(&[1, 1, 1, 0, 2]));
                w.bits(4, 0);
            }
            (0..rng.range(0, 24)).for_each(|_| w.bits(8, rng.u64()));
        }
        15 => w.bits(32, *rng.pick(&[0x4150_4144, 0x4150_4143])),
        _ => (0..rng.range(0, 8)).for_each(|_| w.bits(8, rng.u64())),
    }
    let mut body = w.finish();
    if rng.one_in(12) {
        body.truncate(rng.range(0, body.len()));
    }
    let mut out = vec![tag, body.len() as u8];
    out.extend(body);
    out
}

fn descriptors(rng: &mut Rng) -> Vec<u8> {
    (0..rng.range(0, 3)).flat_map(|_| descriptor(rng)).collect()
}

/// A section with the given table ID and body. The CRC is random: the C++ only
/// logs a mismatch.
fn section(rng: &mut Rng, table: u64, body: &[u8]) -> Vec<u8> {
    let odd = |rng: &mut Rng, usual: u64| if rng.one_in(60) { rng.u64() } else { usual };
    let mut w = BitWriter::default();
    w.bits(8, odd(rng, table));
    w.bits(1, odd(rng, 1));
    w.bits(1, odd(rng, 0));
    w.bits(2, 3);
    w.bits(12, odd(rng, body.len() as u64 + 9));
    w.bits(16, rng.u64());
    w.bits(2, 3);
    w.bits(5, rng.range(0, 2) as u64);
    w.bits(1, odd(rng, 1));
    w.bits(8, odd(rng, 0));
    w.bits(8, odd(rng, 0));
    let mut out = w.finish();
    out.extend_from_slice(body);
    out.extend(rng.bytes(4));
    out
}

fn pat(rng: &mut Rng) -> Vec<u8> {
    let mut w = BitWriter::default();
    for _ in 0..rng.range(0, 5) {
        w.bits(16, rng.range(0, 3) as u64);
        w.bits(16, rng.u64());
    }
    if rng.one_in(20) {
        w.bits(8, rng.u64());
    }
    let body = w.finish();
    section(rng, 0, &body)
}

fn pmt(rng: &mut Rng) -> Vec<u8> {
    let info = descriptors(rng);
    let mut body = Vec::new();
    let length = |rng: &mut Rng, len: usize| -> [u8; 2] {
        let len = if rng.one_in(40) {
            rng.range(0, 4095)
        } else {
            len
        };
        (0xf000 | len as u16).to_be_bytes()
    };
    body.extend(rng.bytes(2));
    body.extend_from_slice(&length(rng, info.len()));
    body.extend(info);
    for _ in 0..rng.range(0, 4) {
        body.push(*rng.pick(&[0x1b, 0x0f, 0x03, 0xdb, 0xcf]));
        body.extend_from_slice(&(0xe000 | rng.range(0x100, 0x104) as u16).to_be_bytes());
        let info = descriptors(rng);
        body.extend_from_slice(&length(rng, info.len()));
        body.extend(info);
    }
    section(rng, 2, &body)
}

fn cat(rng: &mut Rng) -> Vec<u8> {
    let body = descriptors(rng);
    section(rng, 1, &body)
}

fn packet(rng: &mut Rng) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.bits(8, 0x47);
    w.bits(3, rng.u64());
    w.bits(13, rng.u64());
    w.bits(2, 0);
    let control = *rng.pick(&[0, 1, 1, 2, 3, 3, 3]);
    w.bits(2, control);
    w.bits(4, rng.u64());
    if control >= 2 {
        let usual = if control == 2 { 183 } else { 182 };
        let length = match rng.range(0, 5) {
            0 => rng.range(0, 255),
            1 => 0,
            2 => usual,
            _ => rng.range(1, usual),
        };
        w.bits(8, length as u64);
        // Any combination of the optional parts, sometimes too long to fit.
        let flags = if rng.one_in(2) {
            rng.u64()
        } else {
            rng.u64() & 0xe0
        };
        w.bits(8, flags);
    }
    let mut out = w.finish();
    let len = 188 - out.len();
    out.extend(rng.bytes(len));
    if control >= 2 && rng.one_in(2) {
        // Small values, so that the lengths inside the field are plausible.
        out[6..40].iter_mut().for_each(|b| *b %= 8);
    }
    out
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mode = rng.range(0, 5) as u8;
    let mut out = vec![mode];
    match mode {
        0 => {
            let len = if rng.one_in(2) { 0 } else { rng.range(0, 20) };
            let mut data = rng.bytes(len);
            for _ in 0..rng.range(1, 5) {
                data.extend(packet(rng));
            }
            if rng.one_in(3) {
                rng.mutate(&mut data);
            }
            out.extend(data);
        }
        1..=3 => {
            for _ in 0..rng.range(1, 4) {
                if rng.one_in(12) {
                    out.push(*rng.pick(&[0xff, 0xfe]));
                }
                let mut data = match mode {
                    1 => pat(rng),
                    2 => pmt(rng),
                    _ => cat(rng),
                };
                // The pointer field and the bytes it skips.
                let skip = if rng.one_in(4) { rng.range(0, 20) } else { 0 };
                let mut head = vec![skip as u8];
                head.extend(rng.bytes(skip));
                data.splice(0..0, head);
                if rng.one_in(3) {
                    data.resize(data.len() + rng.range(0, 60), 0xff);
                }
                if rng.one_in(4) {
                    rng.mutate(&mut data);
                }
                let mut blocks = Vec::new();
                if rng.one_in(2) {
                    put_block(&mut blocks, &data);
                } else {
                    put_split(rng, &mut blocks, &data);
                }
                let mut blocks = In::new(&blocks);
                let mut start = 1;
                while !blocks.is_empty() {
                    out.push(if rng.one_in(60) { 1 - start } else { start });
                    put_block(&mut out, blocks.block());
                    start = 0;
                }
            }
        }
        4 => {
            let data = descriptors(rng);
            let size = if rng.one_in(6) {
                rng.range(0, 255)
            } else {
                data.len()
            };
            out.push(size as u8);
            out.extend(data);
            if rng.one_in(3) {
                let len = rng.range(0, 5);
                out.extend(rng.bytes(len));
            }
        }
        _ => {
            let mut time = rng.u64();
            for _ in 0..rng.range(1, 12) {
                out.push(u8::from(!rng.one_in(20)));
                time = match rng.range(0, 3) {
                    0 => time.wrapping_add(rng.range(0, 100_000) as u64),
                    1 => time.wrapping_sub(rng.range(0, 100_000) as u64),
                    2 => time ^ (1 << 32),
                    _ => rng.edge(),
                };
                out.extend_from_slice(&time.to_le_bytes());
            }
        }
    }
    out
}

fn scheme_code(scheme: EncryptionScheme) -> u8 {
    match scheme {
        EncryptionScheme::Cbcs => 2,
    }
}

fn dump(d: &Descriptors, out: &mut Out) {
    if let Some(r) = d.registration() {
        out.f("format", r.format_identifier);
        out.hex("info", r.additional_info);
    }
    if let Some(ca) = d.ca() {
        out.f("system", ca.system_id);
        out.f("pid", ca.pid);
        out.hex("private", ca.private_data);
    }
    if let Some(cenc) = d.cenc_ca() {
        out.f("ca_pid", cenc.ca_pid);
        out.f("pssh_pid", cenc.pssh_pid);
        out.f("scheme", scheme_code(cenc.scheme));
    }
    out.f("indicator", d.has_private_data_indicator(0x4150_4144));
}

fn packets(input: &mut In, out: &mut Out) {
    let data = input.rest();
    let skipped = TsPacket::sync(data);
    out.f("sync", skipped);
    let packet = TsPacket::parse(&data[skipped..]);
    out.f("ok", packet.is_some());
    if let Some(p) = packet {
        out.accept();
        out.f("start", p.payload_unit_start_indicator());
        out.f("pid", p.pid());
        out.f("counter", p.continuity_counter());
        out.f("discontinuity", p.discontinuity_indicator());
        out.f("random_access", p.random_access_indicator());
        out.hex("payload", p.payload());
    }
}

fn section_calls(section: &mut dyn TsSection, input: &mut In, out: &RefCell<&mut Out>) {
    while !input.is_empty() {
        let op = input.u8();
        if op == 0xff {
            section.flush();
        } else if op == 0xfe {
            section.reset();
        } else {
            let ok = section.parse(op & 1 == 1, input.block());
            out.borrow_mut().f("ok", ok);
        }
        out.borrow_mut()
            .f("unparsed", section.has_unparsed_section_data());
    }
}

pub fn run(input: &mut In, out: &mut Out) {
    let mode = input.u8() % 6;
    match mode {
        0 => packets(input, out),
        1..=3 => {
            // The callbacks and the loop both write to the output.
            let out = RefCell::new(out);
            let pair = |a: u16, b: u16| {
                let mut out = out.borrow_mut();
                out.accept();
                out.f("a", a);
                out.f("b", b);
            };
            match mode {
                1 => section_calls(&mut TsSectionPsi::new(PatTable::new(pair)), input, &out),
                2 => {
                    let stream = |pid: u16, kind: u8, d: &Descriptors| {
                        let mut out = out.borrow_mut();
                        out.accept();
                        out.f("stream_pid", pid);
                        out.f("stream_type", kind);
                        dump(d, &mut out);
                    };
                    section_calls(&mut TsSectionPsi::new(PmtTable::new(stream)), input, &out);
                }
                _ => {
                    let scheme = |scheme| out.borrow_mut().f("scheme", scheme_code(scheme));
                    let table = CatTable::new(pair, scheme);
                    section_calls(&mut TsSectionPsi::new(table), input, &out);
                }
            }
        }
        4 => {
            let size = input.u8();
            let mut reader = BitReader::new(input.rest());
            let mut descriptors = Descriptors::default();
            let ok = descriptors.read(&mut reader, size.into()).is_some();
            out.f("ok", ok);
            if ok {
                out.accept();
                out.f("left", reader.bits_available());
                dump(&descriptors, out);
            }
        }
        _ => {
            let mut unroller = TimestampUnroller::new();
            while !input.is_empty() {
                if input.u8() == 0 {
                    unroller.reset();
                }
                let timestamp = input.u64() & ((1 << 33) - 1);
                out.accept();
                out.f("time", unroller.get_unrolled_timestamp(timestamp as i64));
            }
        }
    }
}

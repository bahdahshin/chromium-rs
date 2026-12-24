// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use net_http_9::http_chunked_decoder::{HttpChunkedDecoder, ERR_INVALID_CHUNKED_ENCODING};

use crate::input::{put_split, In, Rng};
use crate::output::Out;

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let mut body = Vec::new();
    for _ in 0..rng.range(0, 5) {
        let len = *rng.pick(&[1, 2, 5, 10, 17, 300]);
        let size = if rng.one_in(8) {
            // Unusual sizes, some of them invalid.
            (*rng.pick(&[
                "",
                " ",
                "0x5",
                "+5",
                "-5",
                "5 ",
                " 5",
                "5\t",
                "00000000000000000005",
                "g",
                "7fffffffffffffff",
                "8000000000000000",
                "ffffffffffffffff",
                "10000000000000000",
            ]))
            .to_owned()
        } else if rng.one_in(2) {
            format!("{len:x}")
        } else {
            format!("{len:X}")
        };
        body.extend(size.as_bytes());
        body.extend(
            rng.pick(&["", "", "", ";ext", "; a=b", " ;x", "  "])
                .as_bytes(),
        );
        body.extend(
            rng.pick(&["\r\n", "\r\n", "\r\n", "\n", "\r\r\n"])
                .as_bytes(),
        );
        body.extend(rng.bytes(len));
        body.extend(
            rng.pick(&["\r\n", "\r\n", "\r\n", "\r\n", "\n", ""])
                .as_bytes(),
        );
    }
    if !rng.one_in(6) {
        body.extend(rng.pick(&["0\r\n", "0\r\n", "0;x\r\n", "00\n"]).as_bytes());
        body.extend(
            rng.pick(&["\r\n", "\r\n", "A: b\r\n\r\n", "A: b\n\nmore", "\r\nmore"])
                .as_bytes(),
        );
    }
    if rng.one_in(60) {
        // Around the longest allowed line.
        let len = 16384 + rng.range(0, 4) - 2;
        body = [b"5;".to_vec(), vec![b'x'; len], body].concat();
    }
    if rng.one_in(4) {
        rng.mutate(&mut body);
    }
    let mut out = Vec::new();
    put_split(rng, &mut out, &body);
    out
}

pub fn run(input: &mut In, out: &mut Out) {
    let mut decoder = HttpChunkedDecoder::new();
    while !input.is_empty() {
        let mut piece = input.block().to_vec();
        let result = decoder.filter_buf(&mut piece);
        out.f("ok", result.is_ok());
        let Ok(size) = result else {
            out.f("error", ERR_INVALID_CHUNKED_ENCODING);
            return;
        };
        out.accept();
        out.hex("data", &piece[..size]);
        out.f("eof", decoder.reached_eof());
        out.f("after", decoder.bytes_after_eof());
    }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use media_formats_mp4_1::aac::{Aac, AudioCodecProfile};
use media_formats_mp4_1::channel_layout::ChannelLayoutConfig;
use media_formats_mp4_1::media_log::NullMediaLog;
use media_formats_mp4_1::{ac3::Ac3, ac4::Ac4};
use media_formats_mp4_3::media_log::MediaLog;
use media_formats_mp4_3::{dts::Dts, dtsx::Dtsx, eac3::Eac3};

use crate::input::{BitWriter, In, Rng};
use crate::output::Out;

struct NoLog;

impl MediaLog for NoLog {
    fn error(&self, _: &str) {}
    fn debug(&self, _: &str) {}
}

/// Data from the C++ unit tests, by codec.
const SEEDS: [&[&[u8]]; 6] = [
    &[
        &[0x12, 0x10],
        &[0x13, 0x08, 0x56, 0xe5, 0x9d, 0x48, 0x80],
        &[0x29, 0x17, 0x08, 0x00],
        &[
            0xf9, 0x46, 0x43, 0x22, 0x2c, 0xc0, 0x4c, 0x00, 0x85, 0xa0, 0x01, 0x13, 0x84, 0x00,
            0x20, 0x00, 0x02, 0x50, 0x01, 0x19, 0x72, 0xc0, 0x00,
        ],
        &[0x17, 0x80, 0x2b, 0x11, 0x10],
        &[0x2b, 0x92, 0x08, 0x00],
    ],
    &[&[0x50, 0x11, 0x40], &[0x10, 0x3d, 0xc0]],
    &[
        &[0x06, 0xc8, 0x60, 0x04, 0x00],
        &[0x0e, 0x00, 0x20, 0x0f, 0x00],
        &[0x08, 0xa8, 0x20, 0x0f, 0x02, 0x02],
    ],
    &[
        &[
            0x20, 0x9a, 0x01, 0x60, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x01, 0x0e,
            0xf9, 0x00, 0x00, 0x09, 0x00, 0x00, 0x11, 0xca, 0x02, 0x00, 0x00, 0x11, 0xc0, 0x80,
        ],
        &[
            0x20, 0xba, 0x02, 0x40, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x02, 0x0f,
            0xf8, 0x80, 0x00, 0x00, 0x42, 0x00, 0x00, 0x02, 0x50, 0x10, 0x00, 0x00, 0x03, 0x08,
            0xc0, 0x01, 0x0f, 0xf8, 0x80, 0x00, 0x00, 0x42, 0x00, 0x00, 0x02, 0x50, 0x10, 0x00,
            0x00, 0x03, 0x00, 0xc0,
        ],
        &[
            0x20, 0xba, 0x01, 0x40, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff, 0xff, 0xe0, 0x01, 0x0b,
            0xfc, 0x80, 0x00, 0x00, 0x08, 0x02, 0x28, 0x3d, 0x20, 0x00, 0x00,
        ],
    ],
    &[&[
        0x00, 0x00, 0xbb, 0x80, 0x00, 0x0b, 0xb8, 0x00, 0x00, 0x0b, 0xb8, 0x00, 0x18, 0x03, 0x24,
        0x40,
    ]],
    &[&[0x01, 0x20, 0x00, 0x00, 0x00, 0x3f, 0x80, 0x00]],
];

/// An AudioSpecificConfig with likely values.
fn aac(rng: &mut Rng) -> Vec<u8> {
    fn rate(w: &mut BitWriter, rng: &mut Rng) {
        let index = *rng.pick(&[3, 4, 7, 11, 12, 13, 15]);
        w.bits(4, index);
        if index == 15 {
            w.bits(24, *rng.pick(&[0, 44100, 96000, 0xff_ffff]));
        }
    }
    fn object_type(w: &mut BitWriter, rng: &mut Rng) {
        let kind = *rng.pick(&[0, 1, 2, 2, 2, 5, 6, 17, 20, 22, 23, 29, 31, 42]);
        if kind < 31 {
            w.bits(5, kind);
        } else {
            w.bits(5, 31);
            w.bits(6, kind - 31);
        }
    }
    let mut w = BitWriter::default();
    object_type(&mut w, rng);
    rate(&mut w, rng);
    w.bits(4, rng.u64());
    if rng.one_in(3) {
        rate(&mut w, rng);
        object_type(&mut w, rng);
    }
    let skipped = rng.range(0, 8) as u32;
    w.bits(skipped, if rng.one_in(3) { rng.u64() } else { 0 });
    if rng.one_in(2) {
        w.bits(11, 0x2b7);
        object_type(&mut w, rng);
        w.bits(1, 1);
        rate(&mut w, rng);
        w.bits(11, 0x548);
        w.bits(1, rng.u64());
    }
    (0..rng.range(0, 4)).for_each(|_| w.bits(8, rng.u64()));
    w.finish()
}

pub fn generate(rng: &mut Rng) -> Vec<u8> {
    let kind = rng.range(0, SEEDS.len() - 1);
    let mut data = if kind == 0 && rng.one_in(2) {
        aac(rng)
    } else if rng.one_in(6) {
        let len = rng.range(0, 24);
        rng.bytes(len)
    } else {
        rng.pick(SEEDS[kind]).to_vec()
    };
    for _ in 0..rng.range(0, 3) {
        if !data.is_empty() {
            let at = rng.range(0, data.len() - 1);
            data[at] = if rng.one_in(2) {
                rng.u8()
            } else {
                data[at] ^ (1 << rng.range(0, 7))
            };
        }
    }
    if rng.one_in(5) {
        rng.mutate(&mut data);
    }
    data.insert(0, kind as u8);
    data
}

fn layout(config: ChannelLayoutConfig, out: &mut Out) {
    out.f("layout", config.layout() as u32);
    out.f("channels", config.channels());
}

pub fn run(input: &mut In, out: &mut Out) {
    let kind = input.u8();
    let data = input.rest();
    let mut result = |ok: bool| {
        out.f("ok", ok);
        if ok {
            out.accept();
        }
        ok
    };
    match kind {
        0 => {
            let mut aac = Aac::new();
            if !result(aac.parse(data, &NullMediaLog)) {
                return;
            }
            for sbr in [false, true] {
                out.f("rate", aac.output_samples_per_second(sbr));
                layout(aac.channel_layout(sbr), out);
            }
            out.f("xhe", aac.profile() == AudioCodecProfile::XheAac);
            out.f("fits", aac.fits_in_adts());
            out.hex("specific", aac.codec_specific_data());
            for size in [3, 8184, 8185] {
                let mut header = 0;
                let adts = aac.create_adts_from_esds(&vec![7; size], &mut header);
                out.f("header", header);
                out.f("size", adts.len());
                out.hex("adts", &adts[..adts.len().min(9)]);
            }
        }
        1 => {
            let mut ac3 = Ac3::new();
            if result(ac3.parse(data)) {
                out.f("count", ac3.channel_count());
                layout(ac3.channel_layout(), out);
            }
        }
        2 => {
            let mut eac3 = Eac3::default();
            if result(eac3.parse(data, &NoLog)) {
                out.f("count", eac3.channel_count());
                out.f("layout", eac3.channel_layout() as u32);
            }
        }
        3 => {
            let mut ac4 = Ac4::new();
            if result(ac4.parse(data)) {
                let info = ac4.stream_info();
                out.f("any", info.is_some());
                if let Some(info) = info {
                    out.hex("info", info);
                }
            }
        }
        4 => {
            let mut dts = Dts::default();
            if result(dts.parse(data, &NoLog)) {
                out.f("rate", dts.sampling_frequency());
                out.f("max", dts.max_bitrate());
                out.f("avg", dts.avg_bitrate());
                out.f("depth", dts.pcm_sample_depth());
                out.f("duration", dts.frame_duration());
            }
        }
        _ => {
            let mut dtsx = Dtsx::default();
            if result(dtsx.parse(data, &NoLog)) {
                out.f("profile", dtsx.decoder_profile_code());
                out.f("duration", dtsx.frame_duration());
                out.f("payload", dtsx.max_payload());
                out.f("presentations", dtsx.num_presentations());
                out.f("mask", dtsx.channel_mask());
                out.f("rate", dtsx.sampling_frequency());
            }
        }
    }
}

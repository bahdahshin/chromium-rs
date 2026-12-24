// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <memory>
#include <new>

#include "driver.h"
#include "media/parsers/ivf_parser.h"
#include "media/parsers/vp8_bool_decoder.h"
#include "media/parsers/vp8_parser.h"
#include "media/parsers/webp_parser.h"

namespace {

void Dump(const media::Vp8FrameHeader& h, Out& out) {
  out.F("frame_type", h.frame_type);
  out.F("version", h.version);
  out.F("is_experimental", h.is_experimental);
  out.F("show_frame", h.show_frame);
  out.F("first_part_size", h.first_part_size);
  out.F("width", h.width);
  out.F("horizontal_scale", h.horizontal_scale);
  out.F("height", h.height);
  out.F("vertical_scale", h.vertical_scale);
  const auto& s = h.segmentation_hdr;
  out.F("segmentation_enabled", s.segmentation_enabled);
  out.F("update_mb_segmentation_map", s.update_mb_segmentation_map);
  out.F("update_segment_feature_data", s.update_segment_feature_data);
  out.F("segment_feature_mode", s.segment_feature_mode);
  out.F("quantizer_update_value", s.quantizer_update_value);
  out.F("lf_update_value", s.lf_update_value);
  out.F("segment_prob", s.segment_prob);
  const auto& l = h.loopfilter_hdr;
  out.F("filter_type", l.type);
  out.F("level", l.level);
  out.F("sharpness_level", l.sharpness_level);
  out.F("loop_filter_adj_enable", l.loop_filter_adj_enable);
  out.F("mode_ref_lf_delta_update", l.mode_ref_lf_delta_update);
  out.F("ref_frame_delta", l.ref_frame_delta);
  out.F("mb_mode_delta", l.mb_mode_delta);
  const auto& q = h.quantization_hdr;
  out.F("y_ac_qi", q.y_ac_qi);
  out.F("y_dc_delta", q.y_dc_delta);
  out.F("y2_dc_delta", q.y2_dc_delta);
  out.F("y2_ac_delta", q.y2_ac_delta);
  out.F("uv_dc_delta", q.uv_dc_delta);
  out.F("uv_ac_delta", q.uv_ac_delta);
  out.F("num_of_dct_partitions", h.num_of_dct_partitions);
  out.F("coeff_probs", h.entropy_hdr.coeff_probs);
  out.F("y_mode_probs", h.entropy_hdr.y_mode_probs);
  out.F("uv_mode_probs", h.entropy_hdr.uv_mode_probs);
  out.F("mv_probs", h.entropy_hdr.mv_probs);
  out.F("refresh_entropy_probs", h.refresh_entropy_probs);
  out.F("refresh_golden_frame", h.refresh_golden_frame);
  out.F("refresh_alternate_frame", h.refresh_alternate_frame);
  out.F("copy_buffer_to_golden", h.copy_buffer_to_golden);
  out.F("copy_buffer_to_alternate", h.copy_buffer_to_alternate);
  out.F("sign_bias_golden", h.sign_bias_golden);
  out.F("sign_bias_alternate", h.sign_bias_alternate);
  out.F("refresh_last", h.refresh_last);
  out.F("mb_no_skip_coeff", h.mb_no_skip_coeff);
  out.F("prob_skip_false", h.prob_skip_false);
  out.F("prob_intra", h.prob_intra);
  out.F("prob_last", h.prob_last);
  out.F("prob_gf", h.prob_gf);
  out.F("frame_size", h.frame_size);
  out.F("dct_partition_sizes", h.dct_partition_sizes);
  out.F("first_part_offset", h.first_part_offset);
  out.F("macroblock_bit_offset", h.macroblock_bit_offset);
  out.F("bool_dec_range", h.bool_dec_range);
  out.F("bool_dec_value", h.bool_dec_value);
  out.F("bool_dec_count", h.bool_dec_count);
  out.F("is_full_range", h.is_full_range);
}

// Several frames through one parser, to cover state kept between frames.
void Frames(In& in, Out& out) {
  // Vp8Parser does not initialize its state before the first key frame. Zeroed
  // storage gives the state that the port starts with.
  alignas(media::Vp8Parser) uint8_t storage[sizeof(media::Vp8Parser)] = {};
  std::unique_ptr<media::Vp8Parser, void (*)(media::Vp8Parser*)> owner(
      new (storage) media::Vp8Parser, [](auto* p) { p->~Vp8Parser(); });
  media::Vp8Parser& parser = *owner;
  while (!in.empty()) {
    std::vector<uint8_t> frame = in.Block();
    media::Vp8FrameHeader header;
    bool ok = parser.ParseFrame(frame, &header);
    out.F("ok", ok);
    if (ok) {
      Dump(header, out);
    }
  }
}

void BoolDecoder(In& in, Out& out) {
  std::vector<uint8_t> data = in.Block();
  media::Vp8BoolDecoder decoder;
  bool ok = decoder.Initialize(data);
  out.F("ok", ok);
  if (!ok) {
    return;
  }
  while (!in.empty()) {
    uint8_t op = in.U8();
    int value = 0;
    bool bit = false;
    if (op < 128) {
      ok = decoder.ReadBool(&bit, in.U8());
      value = bit;
    } else if (op < 160) {
      ok = decoder.ReadBool(&bit);
      value = bit;
    } else if (op < 208) {
      ok = decoder.ReadLiteral(op % 31 + 1, &value);
    } else {
      ok = decoder.ReadLiteralWithSign(op % 31 + 1, &value);
    }
    out.F("ok", ok);
    if (!ok) {
      return;
    }
    out.F("value", value);
    out.F("offset", decoder.BitOffset());
    out.F("bottom", decoder.GetBottom());
    out.F("range", decoder.GetRange());
  }
}

void Ivf(In& in, Out& out) {
  std::vector<uint8_t> data = in.Rest();
  media::IvfParser parser;
  media::IvfFileHeader h;
  bool ok = parser.Initialize(data, &h);
  out.F("ok", ok);
  if (!ok) {
    return;
  }
  out.Hex("signature", h.signature, 4);
  out.F("version", h.version);
  out.F("header_size", h.header_size);
  out.F("fourcc", h.fourcc);
  out.F("width", h.width);
  out.F("height", h.height);
  out.F("timebase_denum", h.timebase_denum);
  out.F("timebase_num", h.timebase_num);
  out.F("num_frames", h.num_frames);
  out.F("unused", h.unused);
  // An empty span means both "error" and "empty frame" in C++, so the loop
  // ends at the first one on both sides.
  for (;;) {
    media::IvfFrameHeader frame;
    base::span<const uint8_t> payload = parser.ParseNextFrame(&frame);
    if (payload.empty()) {
      return;
    }
    out.F("frame_size", frame.frame_size);
    // The header is a packed struct, so its fields cannot be bound to references.
    const uint64_t timestamp = frame.timestamp;
    out.F("timestamp", timestamp);
    out.Hex("data", payload.data(), payload.size());
  }
}

void WebP(In& in, Out& out) {
  std::vector<uint8_t> data = in.Rest();
  out.F("lossy", media::IsLossyWebPImage(data));
  std::unique_ptr<media::Vp8FrameHeader> header = media::ParseWebPImage(data);
  out.F("ok", header != nullptr);
  if (header) {
    Dump(*header, out);
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 4) {
    case 0:
      return Frames(in, out);
    case 1:
      return BoolDecoder(in, out);
    case 2:
      return Ivf(in, out);
    case 3:
      return WebP(in, out);
  }
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "driver.h"
#include "media/base/decrypt_config.h"
#include "media/parsers/vp9_parser.h"
#include "media/parsers/vp9_raw_bits_reader.h"

namespace {

void Dump(const media::Vp9SegmentationParams& s, Out& out) {
  FIELDS(out, s, enabled, update_map, update_data, temporal_update,
         abs_or_delta_update, tree_probs, pred_probs, feature_enabled,
         feature_data, y_dequant, uv_dequant);
}

void Dump(const media::Vp9LoopFilterParams& l, Out& out) {
  FIELDS(out, l, level, sharpness, delta_enabled, delta_update,
         update_ref_deltas, ref_deltas, update_mode_deltas, mode_deltas, lvl);
}

void Dump(const media::Vp9FrameContext& c, Out& out) {
  FIELDS(out, c, tx_probs_8x8, tx_probs_16x16, tx_probs_32x32, coef_probs,
         skip_prob, inter_mode_probs, interp_filter_probs, is_inter_prob,
         comp_mode_prob, single_ref_prob, comp_ref_prob, y_mode_probs,
         uv_mode_probs, partition_probs, mv_joint_probs, mv_sign_prob,
         mv_class_probs, mv_class0_bit_prob, mv_bits_prob, mv_class0_fr_probs,
         mv_fr_probs, mv_class0_hp_prob, mv_hp_prob);
  out.F("context_valid", c.IsValid());
}

void Dump(const media::Vp9FrameHeader& h, Out& out) {
  FIELDS(out, h, profile, show_existing_frame, frame_to_show_map_idx,
         frame_type, show_frame, error_resilient_mode, bit_depth, color_space,
         color_range, subsampling_x, subsampling_y, frame_width, frame_height,
         render_width, render_height, intra_only, reset_frame_context,
         refresh_frame_flags, ref_frame_idx, ref_frame_sign_bias,
         allow_high_precision_mv, interpolation_filter, refresh_frame_context,
         frame_parallel_decoding_mode, frame_context_idx,
         frame_context_idx_to_save_probs, tile_cols_log2, tile_rows_log2,
         header_size_in_bytes, uncompressed_header_size);
  FIELDS(out, h.quant_params, base_q_idx, delta_q_y_dc, delta_q_uv_dc,
         delta_q_uv_ac);
  out.F("lossless", h.quant_params.IsLossless());
  out.F("keyframe", h.IsKeyframe());
  out.F("intra", h.IsIntra());
  Dump(h.frame_context, out);
  Dump(h.segmentation, out);
  Dump(h.loop_filter, out);
}

void Dump(const media::Vp9Parser::Context& c, Out& out) {
  Dump(c.segmentation(), out);
  Dump(c.loop_filter(), out);
  for (size_t i = 0; i < media::kVp9NumRefFrames; ++i) {
    FIELDS(out, c.GetRefSlot(i), initialized, frame_width, frame_height,
           subsampling_x, subsampling_y, bit_depth, profile, color_space);
  }
}

void Streams(In& in, Out& out) {
  media::Vp9Parser parser;
  // The parser keeps a view of the last stream, so all of them stay alive.
  std::vector<std::vector<uint8_t>> streams;
  while (!in.empty()) {
    std::vector<uint32_t> layers(in.U8() % 5);
    for (uint32_t& layer : layers) {
      layer = in.U32();
    }
    streams.push_back(in.Block());
    out.Line("stream");
    parser.SetStream(streams.back(), layers, nullptr);
    for (;;) {
      media::Vp9FrameHeader header;
      gfx::Size size;
      std::unique_ptr<media::DecryptConfig> config;
      auto result = parser.ParseNextFrame(&header, &size, &config);
      out.F("result", result);
      if (result != media::Vp9Parser::kOk) {
        break;
      }
      out.F("allocate_width", size.width());
      out.F("allocate_height", size.height());
      Dump(header, out);
    }
    Dump(parser.context(), out);
  }
}

void Bits(In& in, Out& out) {
  std::vector<uint8_t> data = in.Block();
  media::Vp9RawBitsReader reader;
  reader.Initialize(data);
  while (!in.empty()) {
    uint8_t op = in.U8();
    int64_t value;
    if (op < 60) {
      value = reader.ReadBool();
    } else if (op < 150) {
      value = reader.ReadLiteral(op % 31 + 1);
    } else if (op < 240) {
      value = reader.ReadSignedLiteral(op % 31 + 1);
    } else {
      value = reader.ConsumeTrailingBits();
    }
    out.F("valid", reader.IsValid());
    if (!reader.IsValid()) {
      return;
    }
    out.F("value", value);
    out.F("bytes", reader.GetBytesRead());
  }
}

void Frames(In& in, Out& out) {
  std::vector<uint8_t> data = in.Rest();
  auto frames = media::Vp9Parser::ExtractFrames(data, nullptr);
  for (const auto& frame : frames) {
    out.Hex("frame", frame.data.data(), frame.data.size());
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 3) {
    case 0:
      return Streams(in, out);
    case 1:
      return Bits(in, out);
    case 2:
      return Frames(in, out);
  }
}

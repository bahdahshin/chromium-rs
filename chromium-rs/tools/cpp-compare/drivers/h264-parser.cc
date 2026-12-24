// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include <map>

#include "driver.h"
#include "base/feature.h"
#include "media/base/media_switches.h"
#include "media/parsers/h264_bit_reader.h"
#include "media/parsers/h264_level_limits.h"
#include "media/parsers/h264_parser.h"
#include "media/parsers/h264_poc.h"
#include "ui/gfx/geometry/rect.h"
#include "ui/gfx/geometry/size.h"

namespace {

using media::H264Parser;

void Dump(const media::H264SPS& s, Out& out) {
  FIELDS(out, s, profile_idc, constraint_set0_flag, constraint_set1_flag,
         constraint_set2_flag, constraint_set3_flag, constraint_set4_flag,
         constraint_set5_flag, level_idc, seq_parameter_set_id,
         chroma_format_idc, separate_colour_plane_flag, bit_depth_luma_minus8,
         bit_depth_chroma_minus8, qpprime_y_zero_transform_bypass_flag,
         seq_scaling_matrix_present_flag, scaling_list4x4, scaling_list8x8,
         log2_max_frame_num_minus4, pic_order_cnt_type,
         log2_max_pic_order_cnt_lsb_minus4, delta_pic_order_always_zero_flag,
         offset_for_non_ref_pic, offset_for_top_to_bottom_field,
         num_ref_frames_in_pic_order_cnt_cycle,
         expected_delta_per_pic_order_cnt_cycle, offset_for_ref_frame,
         max_num_ref_frames, gaps_in_frame_num_value_allowed_flag,
         pic_width_in_mbs_minus1, pic_height_in_map_units_minus1,
         frame_mbs_only_flag, mb_adaptive_frame_field_flag,
         direct_8x8_inference_flag, frame_cropping_flag, frame_crop_left_offset,
         frame_crop_right_offset, frame_crop_top_offset,
         frame_crop_bottom_offset, vui_parameters_present_flag, sar_width,
         sar_height, bitstream_restriction_flag, max_num_reorder_frames,
         max_dec_frame_buffering);
  FIELDS(out, s, video_signal_type_present_flag, video_format,
         video_full_range_flag, colour_description_present_flag,
         colour_primaries, transfer_characteristics, matrix_coefficients,
         chroma_array_type);
  std::optional<gfx::Size> size = s.GetCodedSize();
  if (size) {
    out.F("coded_width", size->width());
    out.F("coded_height", size->height());
  } else {
    out.Line("no coded size");
  }
  std::optional<gfx::Rect> rect = s.GetVisibleRect();
  if (rect) {
    out.F("visible_x", rect->x());
    out.F("visible_y", rect->y());
    out.F("visible_width", rect->width());
    out.F("visible_height", rect->height());
  } else {
    out.Line("no visible rect");
  }
  out.F("chroma_sampling", s.GetChromaSampling());
  out.F("indicated_level", s.GetIndicatedLevel());
  for (int target : {9, 10, 11, 31, 62}) {
    out.F("within", s.CheckIndicatedLevelWithinTarget(target));
  }
  out.F("profile", H264Parser::ProfileIDCToVideoCodecProfile(s.profile_idc));
}

void Dump(const media::H264PPS& p, Out& out) {
  FIELDS(out, p, pic_parameter_set_id, seq_parameter_set_id,
         entropy_coding_mode_flag, bottom_field_pic_order_in_frame_present_flag,
         num_slice_groups_minus1, num_ref_idx_l0_default_active_minus1,
         num_ref_idx_l1_default_active_minus1, weighted_pred_flag,
         weighted_bipred_idc, pic_init_qp_minus26, pic_init_qs_minus26,
         chroma_qp_index_offset, deblocking_filter_control_present_flag,
         constrained_intra_pred_flag, redundant_pic_cnt_present_flag,
         transform_8x8_mode_flag, pic_scaling_matrix_present_flag,
         scaling_list4x4, scaling_list8x8, second_chroma_qp_index_offset);
}

void Dump(const media::H264WeightingFactors& w, Out& out) {
  FIELDS(out, w, luma_weight_flag, chroma_weight_flag, luma_weight, luma_offset,
         chroma_weight, chroma_offset);
}

template <typename T>
void DumpModifications(const T& list, Out& out) {
  for (const auto& item : list) {
    out.F("idc", item.modification_of_pic_nums_idc);
    // Both union members have the same type and position.
    if (item.modification_of_pic_nums_idc <= 2) {
      out.F("value", item.abs_diff_pic_num_minus1);
    }
  }
}

void Dump(const media::H264SliceHeader& h, Out& out) {
  FIELDS(out, h, idr_pic_flag, nal_ref_idc, nalu_size, header_bit_size,
         first_mb_in_slice, slice_type, pic_parameter_set_id, colour_plane_id,
         frame_num, field_pic_flag, bottom_field_flag, idr_pic_id,
         pic_order_cnt_lsb, delta_pic_order_cnt_bottom, delta_pic_order_cnt0,
         delta_pic_order_cnt1, redundant_pic_cnt, direct_spatial_mv_pred_flag,
         num_ref_idx_active_override_flag, num_ref_idx_l0_active_minus1,
         num_ref_idx_l1_active_minus1, ref_pic_list_modification_flag_l0,
         ref_pic_list_modification_flag_l1);
  DumpModifications(h.ref_list_l0_modifications, out);
  DumpModifications(h.ref_list_l1_modifications, out);
  FIELDS(out, h, luma_log2_weight_denom, chroma_log2_weight_denom,
         luma_weight_l0_flag, chroma_weight_l0_flag, luma_weight_l1_flag,
         chroma_weight_l1_flag);
  Dump(h.pred_weight_table_l0, out);
  Dump(h.pred_weight_table_l1, out);
  FIELDS(out, h, no_output_of_prior_pics_flag, long_term_reference_flag,
         adaptive_ref_pic_marking_mode_flag);
  for (const auto& m : h.ref_pic_marking) {
    FIELDS(out, m, memory_mgmnt_control_operation,
           difference_of_pic_nums_minus1, long_term_pic_num,
           long_term_frame_idx, max_long_term_frame_idx_plus1);
  }
  FIELDS(out, h, cabac_init_idc, slice_qp_delta, sp_for_switch_flag,
         slice_qs_delta, disable_deblocking_filter_idc,
         slice_alpha_c0_offset_div2, slice_beta_offset_div2,
         dec_ref_pic_marking_bit_size, pic_order_cnt_bit_size);
  out.F("p", h.IsPSlice());
  out.F("b", h.IsBSlice());
  out.F("i", h.IsISlice());
  out.F("sp", h.IsSPSlice());
  out.F("si", h.IsSISlice());
}

void Dump(const media::H264SEI& sei, Out& out) {
  for (const auto& message : sei.msgs) {
    if (auto* r = std::get_if<media::H264SEIRecoveryPoint>(&message)) {
      out.Line("recovery point");
      FIELDS(out, *r, recovery_frame_cnt, exact_match_flag, broken_link_flag,
             changing_slice_group_idc);
    } else if (auto* c = std::get_if<media::H26xSEIContentLightLevelInfo>(
                   &message)) {
      out.Line("content light level");
      FIELDS(out, *c, max_content_light_level, max_picture_average_light_level);
    } else if (auto* m =
                   std::get_if<media::H26xSEIMasteringDisplayInfo>(&message)) {
      out.Line("mastering display");
      FIELDS(out, *m, display_primaries, white_points, max_luminance,
             min_luminance);
    } else if (auto* t =
                   std::get_if<media::H26xSEIUserDataRegisteredT35>(&message)) {
      out.Line("user data");
      FIELDS(out, *t, country_code, country_code_extension_byte);
      out.Hex("payload", t->payload.data(), t->payload.size());
    }
  }
}

// Whole streams through one parser. The picture order count is computed for
// every slice, with state kept between slices.
void Streams(In& in, Out& out) {
  H264Parser parser;
  media::H264POC poc;
  while (!in.empty()) {
    std::vector<uint8_t> stream = in.Block();
    if (stream.empty()) {
      continue;
    }
    out.Line("stream");
    parser.SetStream(stream);
    for (;;) {
      media::H264NALU nalu;
      H264Parser::Result result = parser.AdvanceToNextNALU(&nalu);
      out.F("advance", result);
      if (result != H264Parser::kOk) {
        break;
      }
      FIELDS(out, nalu, nal_ref_idc, nal_unit_type);
      out.Hex("data", nalu.data.data(), nalu.data.size());
      switch (nalu.nal_unit_type) {
        case media::H264NALU::kSPS: {
          int id = 0;
          result = parser.ParseSPS(&id);
          out.F("sps", result);
          if (result == H264Parser::kOk) {
            out.F("id", id);
            Dump(*parser.GetSPS(id), out);
          }
          break;
        }
        case media::H264NALU::kSPSExt: {
          int id = 0;
          result = parser.ParseSPSExt(&id);
          out.F("sps_ext", result);
          if (result == H264Parser::kOk) {
            out.F("id", id);
          }
          break;
        }
        case media::H264NALU::kPPS: {
          int id = 0;
          result = parser.ParsePPS(&id);
          out.F("pps", result);
          if (result == H264Parser::kOk) {
            out.F("id", id);
            Dump(*parser.GetPPS(id), out);
          }
          break;
        }
        case media::H264NALU::kSEIMessage: {
          media::H264SEI sei;
          result = parser.ParseSEI(&sei);
          out.F("sei", result);
          if (result == H264Parser::kOk) {
            Dump(sei, out);
          }
          break;
        }
        case media::H264NALU::kNonIDRSlice:
        case media::H264NALU::kIDRSlice: {
          media::H264SliceHeader header;
          result = parser.ParseSliceHeader(nalu, &header);
          out.F("slice", result);
          if (result == H264Parser::kOk) {
            Dump(header, out);
            const auto* pps = parser.GetPPS(header.pic_parameter_set_id);
            const auto* sps = parser.GetSPS(pps->seq_parameter_set_id);
            std::optional<int32_t> count = poc.ComputePicOrderCnt(sps, header);
            if (count) {
              out.F("poc", *count);
            } else {
              out.Line("no poc");
            }
            out.F("mmco5", poc.IsPendingMMCO5());
          }
          break;
        }
      }
    }
  }
}

void Bits(In& in, Out& out) {
  std::vector<uint8_t> data = in.Block();
  media::H264BitReader reader;
  bool ok = reader.Initialize(data);
  out.F("ok", ok);
  if (!ok) {
    return;
  }
  while (!in.empty()) {
    uint8_t op = in.U8();
    if (op < 200) {
      uint32_t value = 0;
      ok = reader.ReadBits(op % 31 + 1, &value);
      out.F("ok", ok);
      if (!ok) {
        return;
      }
      out.F("value", value);
    } else {
      out.F("more", reader.HasMoreRBSPData());
    }
    out.F("left", reader.NumBitsLeft());
    out.F("emulation", reader.NumEmulationPreventionBytesRead());
  }
}

void Levels(In& in, Out& out) {
  uint8_t level = in.U8();
  auto profile = static_cast<media::VideoCodecProfile>(in.U8() % 11);
  uint32_t bitrate = in.U32();
  uint32_t framerate = in.U32();
  uint32_t size = in.U32();
  out.F("mbps", media::H264LevelToMaxMBPS(level));
  out.F("fs", media::H264LevelToMaxFS(level));
  out.F("dpb", media::H264LevelToMaxDpbMbs(level));
  out.F("br", media::H264ProfileLevelToMaxBR(profile, level));
  out.F("check", media::CheckH264LevelLimits(profile, level, bitrate, framerate,
                                             size));
  std::optional<uint8_t> valid =
      media::FindValidH264Level(profile, bitrate, framerate, size);
  out.F("valid", valid.value_or(0));
  int idc = 0;
  bool flag = false;
  media::H264SPS::GetLevelConfigFromProfileLevel(profile, level, &idc, &flag);
  out.F("idc", idc);
  out.F("flag", flag);
}

void Split(In& in, Out& out) {
  std::vector<uint8_t> data = in.Rest();
  size_t offset = 0;
  size_t size = 0;
  bool found = H264Parser::FindStartCode(data, &offset, &size);
  out.F("found", found);
  if (found) {
    out.F("offset", offset);
    out.F("size", size);
  }
  std::vector<media::H264NALU> nalus;
  bool ok = H264Parser::ParseNALUs(data, &nalus);
  out.F("ok", ok);
  if (ok) {
    for (const auto& nalu : nalus) {
      FIELDS(out, nalu, nal_ref_idc, nal_unit_type);
      out.Hex("data", nalu.data.data(), nalu.data.size());
    }
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 4) {
    case 0:
      return Streams(in, out);
    case 1:
      return Bits(in, out);
    case 2:
      return Levels(in, out);
    case 3:
      return Split(in, out);
  }
}

// Same default as media/base/media_switches.cc.
namespace media {
BASE_FEATURE(kExtendedVideoBitstreamValidation,
             base::FEATURE_ENABLED_BY_DEFAULT);
}

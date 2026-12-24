// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "driver.h"
#include "media/base/media_util.h"
#include "media/formats/webm/webm_colour_parser.h"
#include "media/formats/webm/webm_constants.h"
#include "media/formats/webm/webm_info_parser.h"
#include "media/formats/webm/webm_parser.h"
#include "media/formats/webm/webm_projection_parser.h"

namespace {

// Writes every event. Colour and Projection elements are handled by their own
// parsers, as in WebMVideoClient. Event number `reject` is refused.
class Client : public media::WebMParserClient {
 public:
  Client(Out& out, uint32_t reject) : out_(out), reject_(reject) {}

  media::WebMParserClient* OnListStart(int id) override {
    out_.F("start", id);
    if (!Accept()) {
      return nullptr;
    }
    if (id == media::kWebMIdColour) {
      return &colour_;
    }
    if (id == media::kWebMIdProjection) {
      return &projection_;
    }
    return this;
  }
  bool OnListEnd(int id) override {
    out_.F("end", id);
    if (id == media::kWebMIdProjection && !projection_.OnListEnd(id)) {
      return false;
    }
    return Accept();
  }
  bool OnUInt(int id, int64_t value) override {
    out_.F("uint", id);
    out_.F("value", value);
    return Accept();
  }
  bool OnFloat(int id, double value) override {
    out_.F("float", id);
    out_.F("value", value);
    return Accept();
  }
  bool OnBinary(int id, base::span<const uint8_t> data) override {
    out_.F("binary", id);
    out_.Hex("value", data.data(), data.size());
    return Accept();
  }
  bool OnString(int id, const std::string& text) override {
    out_.F("string", id);
    out_.Hex("value", text);
    return Accept();
  }

  void Dump() {
    const auto& c = colour_;
    out_.F("colour",
           std::vector<int64_t>{
               c.matrix_coefficients_, c.bits_per_channel_,
               c.chroma_subsampling_horz_, c.chroma_subsampling_vert_,
               c.cb_subsampling_horz_, c.cb_subsampling_vert_,
               c.chroma_siting_horz_, c.chroma_siting_vert_, c.range_,
               c.transfer_characteristics_, c.primaries_,
               c.max_content_light_level_, c.max_frame_average_light_level_});
    out_.F("volume_parsed", c.color_volume_metadata_parsed_);
    if (c.color_volume_metadata_parsed_) {
      const auto& m = c.color_volume_metadata_parser_.mdcv_;
      const auto& p = m.fDisplayPrimaries;
      out_.F("volume", std::vector<float>{
                           p.fRX, p.fRY, p.fGX, p.fGY, p.fBX, p.fBY, p.fWX,
                           p.fWY, m.fMaximumDisplayMasteringLuminance,
                           m.fMinimumDisplayMasteringLuminance});
    }
    out_.F("projection_valid", projection_.Validate());
    out_.F("projection_type", projection_.GetProjectionType());
    out_.F("rotation", projection_.GetVideoTransformation().rotation);
    out_.F("mirrored", projection_.GetVideoTransformation().mirrored);
  }

 private:
  bool Accept() { return ++events_ != reject_; }

  Out& out_;
  uint32_t reject_;
  uint32_t events_ = 0;
  media::WebMColourParser colour_;
  media::NullMediaLog log_;
  media::WebMProjectionParser projection_{&log_};
};

// Feeds the data in pieces. Unconsumed bytes are passed again, as the callers
// in Chromium do.
void List(In& in, Out& out) {
  int root = static_cast<int>(in.U32());
  Client client(out, in.U16());
  media::WebMListParser parser(root, &client);
  Out results;
  std::vector<uint8_t> pending;
  while (!in.empty()) {
    std::vector<uint8_t> block = in.Block();
    pending.insert(pending.end(), block.begin(), block.end());
    std::vector<uint8_t> exact(pending);
    int result = parser.Parse(exact);
    results.F("result", result);
    results.F("complete", parser.IsParsingComplete());
    if (result < 0 || parser.IsParsingComplete()) {
      break;
    }
    pending.erase(pending.begin(), pending.begin() + result);
  }
  client.Dump();
  out.Line(results.text());
}

void Header(In& in, Out& out) {
  std::vector<uint8_t> data = in.Rest();
  int id = 0;
  int64_t size = 0;
  int result = media::WebMParseElementHeader(data, &id, &size);
  out.F("result", result);
  if (result > 0) {
    out.F("id", id);
    out.F("size", size);
  }
}

void Info(In& in, Out& out) {
  media::WebMInfoParser parser;
  while (!in.empty()) {
    std::vector<uint8_t> data = in.Block();
    out.F("result", parser.Parse(data));
    out.F("timecode_scale", parser.timecode_scale_ns());
    out.F("duration", parser.duration());
    out.F("date", parser.date_utc().ToDeltaSinceWindowsEpoch().InMicroseconds());
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 3) {
    case 0:
      return List(in, out);
    case 1:
      return Header(in, out);
    case 2:
      return Info(in, out);
  }
}

// Stand-ins for media/base/media_log.cc, which only records messages.
namespace media {

MediaLog::MediaLog() = default;
MediaLog::~MediaLog() = default;
void MediaLog::OnWebMediaPlayerDestroyedLocked() {}
std::string MediaLog::GetErrorMessageLocked() {
  return {};
}
std::unique_ptr<MediaLog> MediaLog::Clone() {
  return std::make_unique<NullMediaLog>();
}
void MediaLog::AddLogRecordLocked(std::unique_ptr<MediaLogRecord>) {}
void MediaLog::Stop() {}
MediaLog::ParentLogRecord::~ParentLogRecord() = default;

LogHelper::LogHelper(MediaLogMessageLevel level,
                     const std::unique_ptr<MediaLog>& media_log,
                     const char* file,
                     int line,
                     std::optional<logging::SystemErrorCode>)
    : file_(file), line_(line), level_(level), media_log_(media_log.get()) {}
LogHelper::~LogHelper() = default;

}  // namespace media

// See "Sanitizer checks" in crates/COMPARISON.md.
extern "C" const char* __asan_default_options() {
  return "detect_container_overflow=0";
}

// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "driver.h"
#include "media/base/media_log.h"
#include "media/base/media_util.h"
#include "media/formats/mp4/aac.h"
#include "media/formats/mp4/ac3.h"
#include "media/formats/mp4/ac4.h"
#include "media/formats/mp4/dts.h"
#include "media/formats/mp4/dtsx.h"
#include "media/formats/mp4/eac3.h"

namespace {

using media::mp4::AAC;

void Dump(const char* name, media::ChannelLayoutConfig config, Out& out) {
  out.F(name, static_cast<int>(config.channel_layout()));
  out.F("channels", config.channels());
}

void Dump(const AAC& aac, Out& out) {
  for (bool sbr : {false, true}) {
    out.F("rate", aac.GetOutputSamplesPerSecond(sbr));
    Dump("layout", aac.GetChannelLayout(sbr), out);
  }
  out.F("xhe", aac.GetProfile() == media::AudioCodecProfile::kXHE_AAC);
  out.F("fits", aac.fits_in_adts());
  out.Hex("specific", aac.codec_specific_data());
  for (size_t size : {3, 8184, 8185}) {
    std::vector<uint8_t> frame(size, 7);
    size_t header = 0;
    auto adts = aac.CreateAdtsFromEsds(frame, &header);
    out.F("header", header);
    out.F("size", adts.size());
    out.Hex("adts", adts.data(), std::min<size_t>(adts.size(), 9));
  }
}

}  // namespace

void Run(In& in, Out& out) {
  media::NullMediaLog media_log;
  const uint8_t kind = in.U8();
  const std::vector<uint8_t> data = in.Rest();
  auto parse = [&](auto& parser) {
    const bool ok = parser.Parse(data, &media_log);
    out.F("ok", ok);
    return ok;
  };
  switch (kind) {
    case 0: {
      AAC aac;
      if (parse(aac)) {
        Dump(aac, out);
      }
      return;
    }
    case 1: {
      media::mp4::AC3 ac3;
      if (parse(ac3)) {
        out.F("count", ac3.GetChannelCount());
        Dump("layout", ac3.GetChannelLayout(), out);
      }
      return;
    }
    case 2: {
      media::mp4::EAC3 eac3;
      if (parse(eac3)) {
        out.F("count", eac3.GetChannelCount());
        out.F("layout",
              static_cast<int>(eac3.GetChannelLayout().channel_layout()));
      }
      return;
    }
    case 3: {
      media::mp4::AC4 ac4;
      if (parse(ac4)) {
        out.F("any", !ac4.stream_info_internals_.empty());
        if (!ac4.stream_info_internals_.empty()) {
          out.Hex("info", ac4.StreamInfo());
        }
      }
      return;
    }
    case 4: {
      media::mp4::DTS dts;
      if (parse(dts)) {
        out.F("rate", dts.GetDtsSamplingFrequency());
        out.F("max", dts.GetMaxBitrate());
        out.F("avg", dts.GetAvgBitrate());
        out.F("depth", dts.GetPcmSampleDepth());
        out.F("duration", dts.GetFrameDuration());
      }
      return;
    }
    default: {
      media::mp4::DTSX dtsx;
      if (parse(dtsx)) {
        out.F("profile", dtsx.GetDecoderProfileCode());
        out.F("duration", dtsx.GetFrameDuration());
        out.F("payload", dtsx.GetMaxPayload());
        out.F("presentations", dtsx.GetNumPresentations());
        out.F("mask", dtsx.GetChannelMask());
        out.F("rate", dtsx.GetSamplingFrequency());
      }
    }
  }
}

// Log messages are dropped.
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
                     MediaLog* media_log,
                     const char* file,
                     int line,
                     std::optional<logging::SystemErrorCode>)
    : file_(file), line_(line), level_(level), media_log_(media_log) {}
LogHelper::~LogHelper() = default;

}  // namespace media

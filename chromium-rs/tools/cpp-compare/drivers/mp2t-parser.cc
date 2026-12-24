// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "base/functional/bind.h"
#include "driver.h"
#include "media/base/bit_reader.h"
#include "media/formats/mp2t/descriptors.h"
#include "media/formats/mp2t/timestamp_unroller.h"
#include "media/formats/mp2t/ts_packet.h"
#include "media/formats/mp2t/ts_section_cat.h"
#include "media/formats/mp2t/ts_section_pat.h"
#include "media/formats/mp2t/ts_section_pmt.h"

namespace {

namespace mp2t = media::mp2t;

void Dump(const mp2t::Descriptors& d, Out& out) {
  uint32_t format = 0;
  std::vector<uint8_t> info;
  if (d.HasRegistrationDescriptor(&format, &info)) {
    out.F("format", format);
    out.Hex("info", info);
  }
  uint16_t system = 0;
  uint16_t pid = 0;
  std::vector<uint8_t> data;
  if (d.HasCADescriptor(&system, &pid, &data)) {
    out.F("system", system);
    out.F("pid", pid);
    out.Hex("private", data);
  }
  uint16_t ca_pid = 0;
  uint16_t pssh_pid = 0;
  media::EncryptionScheme scheme = media::EncryptionScheme::kUnencrypted;
  if (d.HasCADescriptorCenc(&ca_pid, &pssh_pid, &scheme)) {
    out.F("ca_pid", ca_pid);
    out.F("pssh_pid", pssh_pid);
    out.F("scheme", scheme);
  }
  out.F("indicator", d.HasPrivateDataIndicator(0x41504144));
}

void Packets(In& in, Out& out) {
  std::vector<uint8_t> data = in.Rest();
  size_t skipped = mp2t::TsPacket::Sync(data);
  out.F("sync", skipped);
  std::vector<uint8_t> packet_data(data.begin() + skipped, data.end());
  std::unique_ptr<mp2t::TsPacket> packet = mp2t::TsPacket::Parse(packet_data);
  out.F("ok", packet != nullptr);
  if (packet) {
    out.F("start", packet->payload_unit_start_indicator());
    out.F("pid", packet->pid());
    out.F("counter", packet->continuity_counter());
    out.F("discontinuity", packet->discontinuity_indicator());
    out.F("random_access", packet->random_access_indicator());
    out.Hex("payload", packet->payload().data(), packet->payload().size());
  }
}

void OnPair(Out* out, int a, int b) {
  out->F("a", a);
  out->F("b", b);
}

void OnStream(Out* out, int pid, int type, const mp2t::Descriptors& d) {
  out->F("stream_pid", pid);
  out->F("stream_type", type);
  Dump(d, *out);
}

void OnScheme(Out* out, media::EncryptionScheme scheme) {
  out->F("scheme", scheme);
}

void Section(mp2t::TsSection& section, In& in, Out& out) {
  while (!in.empty()) {
    uint8_t op = in.U8();
    if (op == 0xff) {
      section.Flush();
    } else if (op == 0xfe) {
      section.Reset();
    } else {
      std::vector<uint8_t> data = in.Block();
      out.F("ok", section.Parse(op & 1, data));
    }
    out.F("unparsed", section.HasUnparsedSectionData());
  }
}

void ReadDescriptors(In& in, Out& out) {
  int size = in.U8();
  std::vector<uint8_t> data = in.Rest();
  media::BitReader reader(data);
  mp2t::Descriptors descriptors;
  bool ok = descriptors.Read(&reader, size);
  out.F("ok", ok);
  if (ok) {
    out.F("left", reader.bits_available());
    Dump(descriptors, out);
  }
}

void Timestamps(In& in, Out& out) {
  mp2t::TimestampUnroller unroller;
  while (!in.empty()) {
    if (in.U8() == 0) {
      unroller.Reset();
    }
    int64_t timestamp = in.U64() & ((int64_t{1} << 33) - 1);
    out.F("time", unroller.GetUnrolledTimestamp(timestamp));
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 6) {
    case 0:
      return Packets(in, out);
    case 1: {
      mp2t::TsSectionPat pat(base::BindRepeating(&OnPair, &out));
      return Section(pat, in, out);
    }
    case 2: {
      mp2t::TsSectionPmt pmt(base::BindRepeating(&OnStream, &out));
      return Section(pmt, in, out);
    }
    case 3: {
      mp2t::TsSectionCat cat(base::BindRepeating(&OnPair, &out),
                             base::BindRepeating(&OnScheme, &out));
      return Section(cat, in, out);
    }
    case 4:
      return ReadDescriptors(in, out);
    case 5:
      return Timestamps(in, out);
  }
}

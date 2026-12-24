// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#include "driver.h"
#include "net/websockets/websocket_deflate_parameters.h"
#include "net/websockets/websocket_extension.h"
#include "net/websockets/websocket_extension_parser.h"
#include "net/websockets/websocket_frame.h"
#include "net/websockets/websocket_frame_parser.h"

namespace {

using Header = net::WebSocketFrameHeader;

void Dump(const Header& h, Out& out) {
  out.F("fin", h.final);
  FIELDS(out, h, reserved1, reserved2, reserved3, opcode, masked,
         payload_length);
  out.F("key", h.masking_key.key);
}

void Decode(In& in, Out& out) {
  net::WebSocketFrameParser parser;
  while (!in.empty()) {
    std::vector<uint8_t> data = in.Block();
    std::vector<std::unique_ptr<net::WebSocketFrameChunk>> chunks;
    out.F("ok", parser.Decode(data, &chunks));
    for (const auto& chunk : chunks) {
      if (chunk->header) {
        Dump(*chunk->header, out);
      }
      out.F("final_chunk", chunk->final_chunk);
      out.Hex("payload", std::string_view(chunk->payload.data(),
                                          chunk->payload.size()));
    }
    int error = parser.websocket_error();
    out.F("error", error == net::kWebSocketNormalClosure ? 0 : error);
  }
}

void Write(In& in, Out& out) {
  uint8_t flags = in.U8();
  Header header(in.U8() % 16);
  header.final = flags & 1;
  header.reserved1 = flags & 2;
  header.reserved2 = flags & 4;
  header.reserved3 = flags & 8;
  header.masked = flags & 16;
  header.payload_length = in.U64();
  net::WebSocketMaskingKey key;
  for (uint8_t& byte : key.key) {
    byte = in.U8();
  }
  std::vector<uint8_t> buffer(in.U8() % 20);
  out.F("size", net::GetWebSocketFrameHeaderSize(header));
  int result = net::WriteWebSocketFrameHeader(
      header, header.masked ? &key : nullptr, buffer);
  out.F("result", result);
  if (result >= 0) {
    out.Hex("buffer", buffer);
  }
}

void Mask(In& in, Out& out) {
  net::WebSocketMaskingKey key;
  for (uint8_t& byte : key.key) {
    byte = in.U8();
  }
  uint64_t offset = in.U64();
  size_t skip = in.U8() % 16;
  std::vector<uint8_t> data = in.Rest();
  // Different alignments take different paths.
  skip = std::min(skip, data.size());
  net::MaskWebSocketFramePayload(key, offset, base::span(data).subspan(skip));
  out.Hex("data", data);
}

void Close(In& in, Out& out) {
  std::string payload = in.RestText();
  net::ParseCloseFrameResult result = net::ParseCloseFrame(payload);
  out.F("code", result.code);
  out.Hex("reason", result.reason);
  out.Hex("error", result.error.value_or("none"));
}

void Extensions(In& in, Out& out) {
  std::vector<net::WebSocketDeflateParameters> all;
  std::vector<net::WebSocketExtension> extensions =
      net::internal::ParseWebSocketExtensionsCpp(in.RestText());
  for (const auto& extension : extensions) {
    out.Hex("name", extension.name());
    for (const auto& parameter : extension.parameters()) {
      out.Hex("parameter", parameter.name());
      out.F("has_value", parameter.HasValue());
      out.Hex("value", parameter.value());
    }
    out.Hex("text", extension.ToString());
    for (const auto& other : extensions) {
      out.F("equivalent", extension.Equivalent(other));
    }
    net::WebSocketDeflateParameters p;
    std::string message;
    bool ok = p.Initialize(extension, &message);
    out.Hex("message", message);
    if (!ok) {
      continue;
    }
    out.F("server_mode", p.server_context_take_over_mode() ==
                             net::WebSocketDeflater::TAKE_OVER_CONTEXT);
    out.F("client_mode", p.client_context_take_over_mode() ==
                             net::WebSocketDeflater::TAKE_OVER_CONTEXT);
    out.F("server_specified", p.is_server_max_window_bits_specified());
    out.F("client_specified", p.is_client_max_window_bits_specified());
    out.F("server_bits", p.PermissiveServerMaxWindowBits());
    out.F("client_bits", p.PermissiveClientMaxWindowBits());
    out.F("request", p.IsValidAsRequest());
    message.clear();
    out.F("response", p.IsValidAsResponse(&message));
    out.Hex("message", message);
    out.Hex("extension", p.AsExtension().ToString());
    all.push_back(p);
  }
  for (const auto& request : all) {
    for (const auto& response : all) {
      if (response.IsValidAsResponse()) {
        out.F("compatible", request.IsCompatibleWith(response));
      }
    }
  }
}

}  // namespace

void Run(In& in, Out& out) {
  switch (in.U8() % 5) {
    case 0:
      return Decode(in, out);
    case 1:
      return Write(in, out);
    case 2:
      return Mask(in, out);
    case 3:
      return Close(in, out);
    case 4:
      return Extensions(in, out);
  }
}

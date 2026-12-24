#!/usr/bin/env python3
"""Splits the candidate C++ in CONVERSION_PLAN.md into slices for porting.

Usage: slices.py CHROMIUM_SRC MANIFEST > slices.tsv

MANIFEST is written by tools/line-count. A slice is a group of files from one
directory. Its score is the number of outside headers it needs per 1,000 lines;
slices with low scores are the most self-contained.

Output columns: wave, rank in wave, slice name, lines, outside headers, score,
unit test files, files.
"""

import collections
import os
import re
import sys

TARGET = 1600
WAVES = {
    "A": r"media/(formats|parsers|muxers)/|third_party/blink/renderer/platform/image-decoders/"
         r"|third_party/blink/renderer/core/(css|html|xml)/parser/|url/|base/json/"
         r"|components/(cbor|web_package|zucchini|url_formatter|url_matcher|subresource_filter)/"
         r"|services/data_decoder/",
    "B": r"net/(http|dns|cookies|disk_cache|websockets|spdy|quic|cert|ssl|filter)/|crypto/|sql/"
         r"|storage/|content/browser/indexed_db/|device/(fido|bluetooth)/",
    "C": r"components/(autofill|sync|password_manager|omnibox|policy|safe_browsing"
         r"|optimization_guide|signin|segmentation_platform|metrics|history|bookmarks|variations"
         r"|leveldb_proto|update_client|content_settings|paint_preview|trusted_vault"
         r"|search_engines|commerce|feed|webcrypto|visitedlink|query_parser|crash)/",
    "D": r"remoting/|services/|chrome/(updater|installer|services|utility)/|printing/",
    "E": r"gpu/command_buffer/|media/(gpu|filters)/|chromeos/ash/components/"
         r"|third_party/blink/renderer/modules/(webaudio|webcodecs|indexeddb)/"
         r"|third_party/blink/renderer/platform/audio/",
}
SKIP = re.compile(
    r"(_|/)(win|mac|ios|android|chromeos|fuchsia|cros|cocoa|vaapi|v4l2|apple)(_|/|\.)"
    r"|/(views|ui)/|\.mm?$")
# Files that crates in this repository already cover.
PORTED = re.compile(
    r"media/parsers/(h264|vp8|vp9|ivf|webp)|media/formats/webm/webm_(parser|constants)"
    r"|media/formats/mp2t/(ts_packet|ts_section|mp2t_common|timestamp)"
    r"|net/http/(http_util|http_byte_range|http_security_headers)\.|net/cookies/parsed_cookie"
    r"|net/websockets/websocket_(frame|extension|deflate_param)|components/query_parser/")
INCLUDE = re.compile(r'^\s*#\s*include\s+"([^"]+)"', re.M)


def main():
    src, manifest = sys.argv[1:3]
    stems = collections.defaultdict(lambda: [0, []])
    for line in open(manifest):
        if line.startswith("#"):
            continue
        path, count = line.rstrip("\n").split("\t")
        wave = next((w for w, r in WAVES.items() if re.match(r, path)), None)
        if not wave or SKIP.search(path) or PORTED.search(path):
            continue
        entry = stems[(wave, os.path.dirname(path), os.path.splitext(path)[0])]
        entry[0] += int(count)
        entry[1].append(path)

    groups = []
    directory = None
    for (wave, folder, _), (count, files) in sorted(stems.items()):
        if (wave, folder) != directory or groups[-1][1] + count > TARGET * 1.25:
            groups.append([wave, 0, folder, []])
            directory = (wave, folder)
        groups[-1][1] += count
        groups[-1][3] += files

    by_wave = collections.defaultdict(list)
    parts = collections.Counter()
    for wave, count, folder, files in groups:
        parts[folder] += 1
        name = f"{folder.replace('/', '-').replace('_', '-')}-{parts[folder]}"
        own = set(files)
        outside, tests = set(), []
        for path in files:
            text = open(os.path.join(src, path), errors="replace").read()
            outside |= {i for i in INCLUDE.findall(text) if i not in own}
            test = re.sub(r"\.\w+$", "_unittest.cc", path)
            if os.path.exists(os.path.join(src, test)) and test not in tests:
                tests.append(test)
        score = 1000 * len(outside) / max(count, 1)
        by_wave[wave].append((score, name, count, len(outside), tests, files))

    print("wave\trank\tslice\tlines\toutside\tscore\ttests\tfiles")
    for wave in sorted(by_wave):
        for rank, (score, name, count, outside, tests, files) in enumerate(sorted(by_wave[wave]), 1):
            print(wave, rank, name, count, outside, f"{score:.0f}", " ".join(tests) or "-",
                  " ".join(files), sep="\t")


if __name__ == "__main__":
    main()

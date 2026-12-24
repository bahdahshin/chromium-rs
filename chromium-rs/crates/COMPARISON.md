# Comparison with the compiled C++

The first ten ports, and seven classes from the [swarm pilot](../PILOT.md), were
run against Chromium's own C++ on the same generated inputs. The C++ is built from
unmodified source at commit
`82fdee4bb47d792243af8d5b45839a53d47817dc`.

## Results

| Crate | Inputs | Accepted | Mismatches | Undefined in C++ |
|---|---:|---:|---:|---:|
| `h264-parser` | 200,000 | 79,352 | 0 | 12 |
| `vp9-parser` | 200,000 | 98,690 | 0 | 0 |
| `webm-parser` | 200,000 | 101,147 | 0 | 0 |
| `vp8-parser` | 200,000 | 120,973 | 0 | 0 |
| `mp2t-parser` | 200,000 | 118,447 | 0 | 0 |
| `http-util` | 1,000,000 | 523,898 | 0 | 0 |
| `websocket-frames` | 1,000,000 | 783,718 | 0 | 0 |
| `parsed-cookie` | 1,000,000 | 568,336 | 0 | 0 |
| `substring-set-matcher` | 1,000,000 | 884,665 | 0 | 0 |
| `media-formats-mp4-1` and `-3` (`mp4-audio`) | 1,000,000 | 648,795 | 0 | 0 |
| `net-http-9` (`http-chunked-decoder`) | 200,000 | 149,259 | 0 | 0 |

- **Accepted** inputs got a successful result from at least one call. It shows
  that the inputs get past the first checks.
- **Mismatches** are inputs where any part of the result differs.
- **Undefined in C++** are inputs where the C++ stops with an error for
  undefined behaviour that the port documents. For `h264-parser` this is signed
  integer overflow in the picture order count (`h264_poc.cc`). The port returns
  `None` there.

### `query-parser`

This port approximates ICU's word and character breaking, so differences are
expected outside ASCII.

| `query-parser` text | Inputs | Accepted | Mismatches |
|---|---:|---:|---:|
| ASCII | 1,000,000 | 479,547 | 0 |
| European (accents, Greek, Cyrillic) | 1,000,000 | 478,997 | 1,183 (0.1%) |
| Other scripts and emoji | 1,000,000 | 483,632 | 493,030 (49.3%) |

The European differences seen come from less common characters that the port puts
in a different class. In other scripts, the main causes are:

- ICU finds words in Chinese, Japanese, Thai, Lao, Khmer and Burmese with
  dictionaries. The port does not.
- ICU treats a Korean syllable or an emoji sequence as a unit when it counts
  snippet context. The port has only simple rules.

The port cannot replace the C++ until it uses ICU's data.

## What was fixed

The comparison of the first ten ports found three errors, all in `query-parser`. Each has a unit test.

- A run of two or more underscores is a word. The port ignored it.
- Combining marks and format characters stay with the letter before them. The
  port ended the word there.
- A cut-off UTF-8 character counts as one character of snippet context. The port
  counted every byte, and could start the snippet inside one.

## How it works

`crates/compare` makes inputs from a seed number. It starts from strings, headers
and Chromium's test videos, then changes them or builds bitstreams field by
field. The Rust side and a small C++ program per crate
(`tools/cpp-compare/drivers`) decode the same input, call the parser, and print
every result as text. Any difference in the text is a mismatch.

To check that errors are caught, one value was changed in each port, and in each
of the seven pilot classes. The comparison reported a mismatch for every one.

```bash
tools/cpp-compare/build.sh CHROMIUM_SRC OUT_DIR
cd crates && cargo run --release -p compare -- --drivers OUT_DIR/bin
```

The build needs Clang 23 or newer with libc++, lld and, for `query-parser`, ICU.
The seed for the results above is `--seed 1000000`. Input numbers in a report can
be replayed with `--seed N --cases 1 --verbose`.

## Limits

- Only the functions that the ports have are compared. `README.md` lists the gaps.
- From the pilot, only the AAC, AC-3, E-AC-3, AC-4, DTS and DTS:X configuration
  parsers and the HTTP chunked decoder are compared. The other pilot code is not.
- Calls that break the C++ code's own rules are not made. Examples are reading the
  fields of an invalid cookie, or duplicate patterns in `substring-set-matcher`,
  where the C++ result depends on an unstable sort.
- The C++ is a release build: `DCHECK` is off and `CHECK` stops the program.
- `tools/cpp-compare/shims` replaces generated headers and a few libraries. Log
  output is dropped, and features have their default state.
- For `h264-parser`, extended bitstream validation is on.
- `vp8-parser`: the C++ reads some fields before setting them if the first frame is
  not a key frame. The driver clears that memory first, and the port starts from
  zero too.
- `query-parser` uses ICU 79.1 from conda-forge, not Chromium's modified copy, whose
  word rules can differ.
- `websocket-frames` is compared with the C++ extension parser. Chromium also has a
  Rust one behind a feature flag.
- This is random testing. It is not guided by code coverage.

## Sanitizer checks

The C++ runs with AddressSanitizer and UndefinedBehaviorSanitizer. One check,
container overflow, is off for `webm-parser`. The reason was reported to the
repository owner.

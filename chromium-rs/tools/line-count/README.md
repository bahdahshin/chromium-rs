# line-count

Counts Chromium's first-party C, C++ and Objective-C lines. The result is the
denominator for the 10% target in
[`CONVERSION_PLAN.md`](../../CONVERSION_PLAN.md); the current figures are in
[`BASELINE.md`](../../BASELINE.md).

It reads files directly from a git commit, so Chromium does not need to be
checked out, and local edits cannot change the count.

## Usage

Fetch the pinned commit into a directory outside this repository. This
downloads about 1.5 GB:

```bash
git init chromium-src
git -C chromium-src fetch --depth 1 https://github.com/chromium/chromium.git 82fdee4bb47d792243af8d5b45839a53d47817dc
```

Then, from this folder:

```bash
cargo run --release -- --manifest manifest.tsv /path/to/chromium-src 82fdee4bb47d792243af8d5b45839a53d47817dc
```

`--manifest` is optional. It writes the line count of every included file, for
tracking individual components. The totals are printed as tab-separated text.

## What is counted

Lines with something other than whitespace or comments, in `.c`, `.cc`, `.cpp`,
`.h`, `.m` and `.mm` files. Everything is included except:

| Excluded | How it is recognised |
|---|---|
| Third-party | Any `third_party` directory except `third_party/blink`; `v8` |
| Build tools | `build`, `build_overrides`, `buildtools`, `tools`, `third_party/blink/tools` |
| Tests, fuzzers, mocks | A word such as `test`, `unittest`, `fuzzer`, `mock` or `fake` in the path (hit testing is kept) |
| Generated | A notice such as "do not edit" in a comment in the first 15 lines |

Limits:

- Tests are recognised by name, so a few helpers and examples with unusual names
  are still counted.
- Code disabled by the preprocessor, such as `#if 0`, is counted.
- Only checked-in files are seen, not files generated during a build.

## Tests

```bash
cargo test
```

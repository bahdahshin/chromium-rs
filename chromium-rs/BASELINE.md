# Baseline line count

Chromium 162.0.8237.0, commit `82fdee4bb47d792243af8d5b45839a53d47817dc`.

- **Baseline:** 11,662,882 lines in 94,434 files
- **10% target:** 1,166,289 lines

Lines are non-blank and non-comment, in C, C++ and Objective-C files. The
counting rules, and how to reproduce these numbers, are in
[`tools/line-count`](tools/line-count/README.md).

## Included

| Directory | Files | Lines |
|---|---:|---:|
| `chrome` | 24,179 | 2,985,859 |
| `components` | 15,209 | 1,716,172 |
| `third_party/blink/renderer/core` | 5,931 | 1,037,831 |
| `ios` | 10,095 | 797,182 |
| `content` | 3,985 | 659,576 |
| `ui` | 4,600 | 596,792 |
| `ash` | 4,385 | 531,742 |
| `third_party/blink/renderer/modules` | 2,652 | 386,164 |
| `media` | 2,234 | 346,907 |
| `chromeos` | 3,203 | 330,179 |
| `net` | 1,816 | 286,401 |
| `third_party/blink/renderer/platform` | 2,098 | 271,076 |
| `services` | 2,011 | 244,924 |
| `base` | 2,148 | 237,158 |
| `extensions` | 1,612 | 218,749 |
| `gpu` | 761 | 166,635 |
| `remoting` | 1,395 | 141,549 |
| `device` | 960 | 135,642 |
| `cc` | 763 | 127,706 |
| `chromecast` | 782 | 61,707 |
| `android_webview` | 413 | 42,800 |
| `mojo` | 448 | 39,649 |
| `sandbox` | 342 | 39,060 |
| `third_party/blink/renderer/bindings` | 198 | 33,025 |
| `storage` | 211 | 32,561 |
| `pdf` | 186 | 28,422 |
| `third_party/blink/public` | 518 | 27,563 |
| `google_apis` | 200 | 26,047 |
| `third_party/blink/common` | 167 | 18,376 |
| `printing` | 124 | 15,018 |
| `fuchsia_web` | 137 | 13,995 |
| `crypto` | 89 | 10,701 |
| `skia` | 88 | 8,104 |
| `headless` | 95 | 7,420 |
| `url` | 63 | 7,420 |
| `sql` | 37 | 6,098 |
| `dbus` | 29 | 5,669 |
| `gin` | 72 | 5,588 |
| `ipc` | 45 | 5,006 |
| `rlz` | 50 | 3,545 |
| `third_party/blink/renderer/controller` | 41 | 3,029 |
| `apps` | 20 | 1,839 |
| `codelabs` | 27 | 1,360 |
| `third_party/blink/renderer/extensions` | 11 | 543 |
| `third_party/blink/renderer/build` | 4 | 93 |

## Excluded

| Reason | Files | Lines |
|---|---:|---:|
| third-party | 12,335 | 2,762,189 |
| build tools | 1,107 | 79,033 |
| tests, fuzzers and mocks | 39,239 | 11,896,090 |
| generated | 111 | 144,034 |

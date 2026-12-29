# Generators for Mojo and protocol buffer types

These write [`chromium-mojom`](../../crates/chromium-mojom) and
[`chromium-proto`](../../crates/chromium-proto), so that ports do not have to
define these types themselves. Generated code does not count as ported.

- `proto.py CHROMIUM_SRC ../../crates/chromium-proto protos.txt` needs the Python
  package `grpcio-tools`, which contains `protoc`.
- `mojom.py CHROMIUM_SRC ../../crates/chromium-mojom mojoms.txt` needs `ply`, and
  Chromium's own parser in `mojo/public/tools/mojom`.

The lists hold every file that candidate code includes. Files they import are
added. A few cannot be generated: `mojom.py` skips five, mostly for Windows, and
some protocol buffers are not in the Chromium repository itself.

**Checked:** 38,809 random and damaged messages of 2,081 types were read and
written again by `chromium-proto` and by Google's Python library. 7 results
differ: 6 have unknown data inside a map entry, which is dropped here, and 1 has
an enum number that is too large. Text that is not UTF-8 is rejected, also in
proto2 files, where C++ accepts it.

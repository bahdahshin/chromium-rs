# Results of the 40-agent pilot

This tested the first version of the [swarm plan](SWARM_PLAN.md), which had 1,000 agents. The plan has since been reworked from these results. Each slice went to one Haiku agent, which ported it, and then to another, which reviewed it.

| | Result | Condition to continue |
|---|---:|---|
| Slices accepted at the first review | 25 of 30 (83%) | At least 80%: met |
| Slices accepted after repairs | 29 of 30 | |
| Tokens | 8.8 million, about 221,000 per agent | Under twice the estimate of 255,000: met |
| **C++ lines fully ported** | **18,960 of 51,922 (37%)** | None was set |

**The plan does not reach 10% with 1,000 agents at this rate.** 760 slices would give about 480,000 lines, which is 4.1% of Chromium. The plan assumed that an accepted slice would be ported almost completely. In practice agents ported the parts that stand on their own and left out what depends on code outside the slice.

Lines count only when the whole file is ported and the slice was accepted. Many other files are partly ported. Progress on the conversion plan's own measure, C++ deleted, is still 0%.

## Slices

Wave letters are those of the conversion plan. The slices were spread over the better-ranked half of each wave.

| Wave | Crate | Result | Lines fully ported | What is there |
|---|---|---|---:|---|
| A | `url-4` | Accepted | 57 of 1,836 | Scheme registry, escapes and drive letters. The rest needs the URL parser from other slices |
| A | `media-muxers-1` | Accepted | 725 of 1,833 | Fragment writer and byte stream. The movie box writer needs types from other slices |
| A | `media-formats-mp4-3` | Accepted | 1,946 of 1,946 | All files. The H.265 converter has no tests |
| A | `media-formats-mp4-1` | Accepted | 804 of 1,324 | Audio configuration parsers. H.264 conversion only for clear streams |
| A | `blink-css-parser-9` | Accepted | 654 of 1,700 | Font, media query, navigation and `sizes` parsers, without the CSS tokenizer. Three files lack a function |
| A | `media-muxers-2` | Accepted | 373 of 1,777 | Timestamp adapter and base types. The muxers need libwebm and the box writers |
| B | `device-bluetooth-floss-2` | Accepted | 152 of 1,752 | Device state and GATT service partly ported |
| B | `device-bluetooth-floss-3` | Accepted | 1,367 of 1,783 | Local GATT classes. The remote one lacks its ChromeOS parts |
| B | `net-http-9` | Accepted | 965 of 1,915 | All but the cache writers. Text conversion is supplied by the caller |
| B | `device-bluetooth-1` | Accepted | 0 of 1,997 | Power, discovery and pairing logic of the adapter. The rest forwards calls |
| B | `net-dns-14` | Accepted | 947 of 1,804 | `nsswitch.conf` reader, OPT records, parsed records. No mDNS client |
| B | `device-fido-cable-3` | Accepted | 1,080 of 1,696 | Handshake with cryptography supplied by the caller |
| C | `autofill-core-browser-data-model-addresses-3` | Accepted | 7 of 1,886 | Only the verification status functions. The rest needs the address tree |
| C | `sync-engine-loopback-server-1` | Accepted | 0 of 1,927 | Only the ID functions. The rest needs protocol buffers |
| C | `content-settings-core-browser-2` | Accepted | 57 of 1,986 | Only the provider base and the reading of stored settings |
| C | `autofill-core-browser-1` | Accepted | 285 of 1,679 | Feedback data, trigger source, predictions. Field and type classes partly ported |
| C | `autofill-core-browser-webdata-personal-context-1` | Accepted | 393 of 1,321 | Conversion functions. The sync bridge is partly ported |
| C | `safe-browsing-content-renderer-phishing-classifier-1` | Accepted | 53 of 1,498 | Hash and DOM helpers. The rest needs the renderer |
| D | `remoting-signaling-4` | Accepted | 327 of 1,801 | Addresses, IDs and message tracker. No XML conversion or message channel |
| D | `services-resource-coordinator-memory-instrumentation-1` | Accepted | 897 of 1,991 | Memory graph and its converters. No coordinator |
| D | `services-network-17` | Accepted | 0 of 1,516 | Only the datagram scheduler of WebTransport |
| D | `chrome-updater-6` | Accepted | 26 of 1,752 | Install tag parsing, without the file formats that carry it |
| D | `services-device-geolocation-2` | Accepted | 1,837 of 1,918 | All but the Mojo forwarding |
| D | `services-preferences-tracked-1` | Rejected | 0 of 1,319 | Rejected: loading behaves differently, and the main filter and store are missing |
| E | `gpu-command-buffer-client-6` | Accepted | 1,902 of 1,929 | Program information cache and query tracker |
| E | `ash-dbus-cicerone-1` | Accepted | 0 of 1,112 | Only the timeout table and connection state. The rest forwards D-Bus calls |
| E | `ash-drivefs-2` | Accepted | 1,890 of 1,890 | Search and the pinning manager |
| E | `ash-mojo-proxy-mojo-core-core-4` | Accepted | 709 of 1,831 | Handle table and dispatchers. The node channel is partly ported |
| E | `ash-local-search-service-1` | Accepted | 728 of 1,649 | Index and shared types. Text matching comes from the caller |
| E | `ash-geolocation-1` | Accepted | 779 of 1,554 | Location cache and requests. Three files lack a small part |

| Wave | Fully ported |
|---|---:|
| A | 44% |
| B | 41% |
| C | 8% |
| D | 30% |
| E | 60% |

The code of rejected slices is not in this repository. The documentation of each crate lists what is not ported and every known difference from the C++.

## How far the results can be trusted

- **Reviews were often samples.** Most reviewers had five slices and could not compare every function. Several accepted slices were checked partly by test name.
- **Two groups of classes were compared with the compiled C++**: six MP4 audio configuration parsers and the HTTP chunked decoder. There were no mismatches in 1.2 million generated inputs. See [COMPARISON.md](crates/COMPARISON.md). The other pilot code was not compared, including other parsers of untrusted data, so expect undetected errors.
- **Some acceptances came after repairs.** Four more agents repaired or reviewed one slice each. `ash-drivefs-2` was rejected twice, the second time because its search files had not been compared again. Those were then compared separately, outside the 40 agents, and matched.
- A repair agent made the QR digit parser in `device-fido-cable-3` stricter than the C++. This was found by checking the C++ and undone. It shows that agents can add errors while fixing others.
- Code that needs cryptography, text conversion, Mojo or the network takes it through an interface. The tests use fakes there.
- After the review, one known defect was fixed by hand: the geolocation fallback stopped the program if a provider reported an error while it was starting.
- `chromium-base` holds small stand-ins for time, tasks, metrics, JSON values and strings. It is not a port and is not counted.

## Before a larger run

1. **Port the shared types first**: URLs, protocol buffers, Mojo interfaces, form and address types, libwebm. Most of the missing lines wait for these.
2. **Follow dependencies when making slices.** A slice should come after the ones it needs, not beside them.
3. **Set a condition on lines, not only on accepted slices.** Slices with almost nothing ported were accepted.
4. **Give each reviewer one or two slices.** The four repair agents had one each and compared them function by function.
5. **Run the C++ comparison on every parser** before counting it.

2026-12-27: emulator, Android 17, arm64-v8a, 4 GB, 1080x2400, 60 Hz. This is not a phone: do not quote these numbers as if it were one.

Built on Apple M6, 12 cores, 32 GB, macOS 27.2.1, on mains power, load 1.4 to 12.7 on 12 cores. rust rustc 1.100.1 (20ddd0171 2026-11-25), commit ad2352d, uxide 0.2.0, expo 58.1.5, react-native 0.88.2, @shopify/flash-list 2.3.3, node v26.14.0.

| | Uxide | Expo |
|---|---|---|
| First usable screen | 226 ms (196–353) | 271 ms (241–334) |
| First frame, may be empty | 226 ms (195–339) | 190 ms (140–335) |
| Download, estimated | 2.3 MB | 14.5 MB |
| Installed | 3.1 MB | 33.8 MB |
| Memory after a minute (PSS) | 48.1 MB | 76.9 MB |
| Late frames, 1,000 rows | 2.39 % | 2.1 % |
| Time for a frame, 50th percentile | 17 ms | 17 ms |
| Time for a frame, 95th percentile | 25 ms | 25 ms |
| Flings to the last row | 20 | 50 |
| From saving to seeing, state kept | 0.7 s (0.7–0.7) | 0.3 s (0.2–0.3) |
| From saving to seeing, app restarted | 2.9 s (2.9–3.0) | – |
| Clean release build | 32 s (32–32) | 160 s (160–160) |

# Opening books with full LTO on 10 December 2026

The static x86_64 builds from releases v0.1.26, v0.1.33 and v0.1.34 were checked against their published SHA256SUMS. The full-LTO column uses the executable produced by `mise run dist` for the profile change in `2ad37ba`, before the subsequent startup-resize fix. All timings are from one Intel Core i5-13420H running Void Linux.

## Direct opening and the local library

Median milliseconds to a readable frame across eight trials per cell, 384 opens in total. Version order was counterbalanced within each scenario, and scenario order was shuffled between rounds.

| Book | Start | Route | v0.1.26 | v0.1.33 | v0.1.34 | Full LTO |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| EPUB | First page | Direct | 216.8 | 216.4 | 214.1 | 157.0 |
| EPUB | First page | Local library | 221.1 | 220.7 | 220.9 | 155.9 |
| EPUB | 51% | Direct | 116.9 | 116.5 | 116.9 | 117.6 |
| EPUB | 51% | Local library | 122.7 | 125.9 | 127.0 | 125.5 |
| FB2 | First page | Direct | 23.2 | 25.8 | 28.3 | 22.8 |
| FB2 | First page | Local library | 28.3 | 29.0 | 30.4 | 32.0 |
| FB2 | 50% | Direct | 28.4 | 26.2 | 25.7 | 22.8 |
| FB2 | 50% | Local library | 32.2 | 33.2 | 31.1 | 31.6 |
| PDF | Page 1 of 579 | Direct | 452.5 | 448.0 | 460.8 | 257.6 |
| PDF | Page 1 of 579 | Local library | 456.4 | 461.5 | 460.2 | 281.6 |
| PDF | Page 290 of 579 | Direct | 197.9 | 200.4 | 199.4 | 192.0 |
| PDF | Page 290 of 579 | Local library | 199.6 | 203.3 | 199.2 | 199.1 |

The books were the illustrated Amber EPUB (second edition), *Nine Princes in Amber* in FB2, and Vidyanath’s *Illustrated Ashtanga Hridaya of Vagbhata* in PDF. Direct opening was timed from process launch. For the library route the clock started on Enter in an already displayed local file list. Each run used a new private profile. First opens had empty reader state and cache. Resume runs copied the same saved state and reader cache for every build. The OS file cache was warm throughout.

A 120 × 30 cell PTY waited for the completed terminal frame containing the expected passage in the reading area. For PDF it required both the correct page number and a decoded page image drawn with coloured terminal cells. The checks include reader rendering up to terminal output. Window creation and physical display latency are outside the measurement.

Six additional paired trials per scenario compared ThinLTO and full LTO built from the same source. First-page EPUB improved from 215 to 155 ms directly and from 231 to 162 ms from the local library. For PDF those times were 471 to 272 ms and 460 to 269 ms. In a separate four-pair check the installed x86_64 glibc v0.1.34 and the new native executable opened the same formats, pages and passages. First-page EPUB took 220 to 160 ms directly, PDF 464 to 264 ms and FB2 26 to 25 ms.

Two small or inconsistent differences received further trials:

- FB2 from the local library initially took 1.6 ms longer on the first page. In 12 further trials the release and the candidate took 31.8 and 30.1 ms on the first page, and 31.6 and 29.1 ms at 50%.
- Direct PDF resume on page 290 showed a paired median penalty of 15.1 ms against v0.1.34 and 23.7 ms against ThinLTO in one 12-block run. A separate 24-block run repeated all six orders of v0.1.34, ThinLTO and full LTO four times each with the normal OS scheduler. The medians were 181.9, 186.8 and 184.7 ms. Full LTO took longer in 11 of 24 pairs against either baseline. The penalty did not repeat. The PDF raster matched in every run.

## Opening from BookOrbit

The clock started on choosing the format on an open book card. A local HTTP server served actual files and reading progress. First opens each downloaded the file with HTTP 200. Resume opens reused the cached file. The last terminal frame had to show the expected words or the correct Poppler raster. Each scenario ran in eight pairs with alternating version order.

| Book | Start | v0.1.34 (ms) | Full LTO (ms) |
| --- | --- | ---: | ---: |
| EPUB, Tolle | First page | 175.2 | 171.5 |
| EPUB, Tolle | 48.70% | 174.4 | 171.3 |
| FB2, Pelevin | First page | 128.0 | 127.9 |
| FB2, Pelevin | 50.08% | 125.4 | 123.5 |
| PDF, YesVedanta | Page 1 of 25 | 195.5 | 205.1 |
| PDF, YesVedanta | Page 13 of 25 | 231.6 | 237.1 |

These are local HTTP timings. They include BOTUI's request and transfer handling. Internet round-trip time and remote server load were outside the test.

A separate 16-pair PDF run sampled the tmux pane until the raster was visible. The v0.1.34 and full-LTO medians were 195.4 and 202.8 ms on page 1, and 231.1 and 240.1 ms on page 13. The median paired differences were +8.3 and +9.3 ms. In a separate same-source ThinLTO/full-LTO run with the same observer, those paired differences were +1.3 and +4.2 ms.

To check the effect of repeatedly capturing the pane, a final run timestamped the completed raster frame directly from the terminal output stream. It used the same card and files, traced the external rasterizer for all three builds and checked the settled screen afterwards. All six version orders ran three times, for 108 opens. On page 1 the medians were 186.6 ms (v0.1.34), 180.3 ms (current ThinLTO) and 178.9 ms (full LTO). On page 13 they were 209.7, 204.0 and 207.8 ms. The candidate took longer than the official release in 6 of 18 first opens and 9 of 18 resume pairs. The earlier penalty against the release did not reproduce with the direct frame measurement.

## Illustrated pagination

The reader core traversed two complete illustrated Amber books in both **From chapter start** and **Keep first word**. Each column was 56 cells wide and 27 rows high. The EPUB contained 145 inline illustrations and yielded 625 single pages or 320 spreads. The FB2 contained 22 inline illustrations and yielded 340 single pages or 173 spreads. In every traversal the text and illustration rows matched continuous scroll in order. Turning all the way back reproduced the same content in the same columns. The `check-pagination` example documented in the [reader checklist](../checklist.md#reader-performance) repeats this comparison on local books.

An interactive test on the packaged x86_64 executable and v0.1.34 crossed an inline illustration in each book in Single and Spread with each pagination setting. It compared 82 pairs of terminal frames, including rendered image cells, nearby text, navigation in both directions, a narrow and a wide window and the saved position after reopening. The two builds agreed on all frames, page counts and source addresses. When changing from Scroll to a paged view inside a fitting illustration, **Keep first word** starts at the top of that illustration in both builds. In the EPUB test, reopening directly in Scroll retained the saved third row of the picture.

Six alternating pairs per setting measured direct reopening at the illustrated passage. The 115 × 30 cell terminal had to show the image and neighbouring prose, matching the independently saved frame. Some functional tests ran on separate efficiency cores during this series.

| Illustrated book | Chapter, Single | Chapter, Spread | Keep first word, Single | Keep first word, Spread |
| --- | ---: | ---: | ---: | ---: |
| EPUB, p. 491 of 764 | 192 → 188 | 194 → 185 | 188 → 192 | 196 → 184 |
| FB2, pp. 178–179 of 430 | 111 → 105 | 109 → 105 | 109 → 104 | 109 → 109 |

Values are median milliseconds for v0.1.34 → full LTO. For the EPUB in single-page Keep first word, full LTO took longer in four of six pairs, with a median paired difference of 3.2 ms.

## Release size and build time

The size comparison used the same source, six build jobs, initially empty Cargo target directories for each profile and a shared Zig cache. The two static targets together took 317.6 s with ThinLTO and 340.9 s with full LTO. ThinLTO ran first. These are single local build times.

| Executable | ThinLTO (bytes) | Full LTO (bytes) | Reduction |
| --- | ---: | ---: | ---: |
| x86_64 Linux musl | 24,591,880 | 21,980,488 | 2.49 MiB (10.62%) |
| aarch64 Linux musl | 22,001,048 | 19,398,936 | 2.48 MiB (11.83%) |
| x86_64 Linux glibc | 26,208,112 | 23,006,024 | 3.05 MiB (12.22%) |

The packaged x86_64 musl executable at the profile change measured 21,980,360 bytes (SHA-256 `26b2f91d3bf74d15609bf17202aefa4ff25140bc1fde900b93a2edb2efc89e5a`). The aarch64 executable measured 19,398,936 bytes (`679d79a81eed04a284c80c6b6e5202f350852fa75ca6fcf2c5f64d4503d781fd`). That aarch64 package passed functional Markdown and large-PDF search checks under QEMU. The latency figures above apply to native x86_64.

The subsequent fix registers the terminal resize signal before the first frame. Its packaged x86_64 executable is 21,980,744 bytes (`199e709085837ee9b07d7fa87457735d64392c0a2979b78e8af461bef5212caa`) and aarch64 is 19,399,192 bytes (`1e6c44255f544d6a0ee0c59b16f79101d4741fbd9f1078026c1c566fd5e5a34e`). A PTY regression test changes from 230 × 160 cells to 46 × 16 while the first frame is still being written and requires a complete narrow shelf without keyboard input. This case failed on v0.1.34 and on the profile-only build, and passed on the updated x86_64 package.

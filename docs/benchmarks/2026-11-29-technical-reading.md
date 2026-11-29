# Technical reading on 29 November 2026

The acceptance files were `test_math.epub` (native MathML, semantics with a TeX annotation, and marked TeX), `test_tex.epub` (Pandoc output with code, prices and a table), and the original `test.md`. Each program opened a fresh private profile on a headless Wayland compositor. The terminal windows were captured at 1600 × 1000 and after resizing to 960 × 660 and back. Bookokrat was installed locally and opened the same EPUBs. BOTUI's old host binary was kept for a same-machine comparison.

## What was visible

| Case | Observation |
| --- | --- |
| Kitty and Ghostty | Display equations used the Kitty graphics protocol. The Gaussian integral had upper and lower limits, the denominator was below the fraction bar and the matrix had two rows. |
| Foot | The same equations used Sixel. In a narrow spread the matrix remained in its column and the adjacent column could show a separate equation. |
| Alacritty | Equations used addressable terminal text, including the two-row matrix. Requesting Graphics also retained this fallback. |
| Light and dark paper | Markdown in the light palette and EPUB in the dark palette kept the formula, surrounding text and page background legible. Text mode in Kitty left the equations in the terminal grid. |
| Bookokrat | In the comparison capture of `test_math.epub`, the matrix and fraction used terminal characters. The semantics example also showed its TeX annotation. BOTUI displayed the presentation expression once. |

![The Gaussian integral, matrix and series in Kitty and Alacritty](2026-11-29-formulas.png)

All three BOTUI reading modes were exercised on the MathML EPUB in all four terminals. Formula rows keep their source positions when switching between graphical and text representation. Search, Normal/Visual mode and saved annotations can use the text representation of a formula so its operands and marks stay readable. Damaged TeX that was already lost when the example was exported to EPUB can only be read as supplied. The original Markdown exercises all four delimiter pairs.

## Interaction and state

- The native protocol test drags across digits in a displayed denominator and checks the clipboard value. It also exercises a release at a different cell from the last mouse movement. Separate tests cover Vim selection and the exact partial range in Markdown.
- Copying an entire native MathML fraction with a radical preserves its mathematical structure. Copying only the last digit of its exponent yields that digit.
- An isolated HTTP BookOrbit fixture checked the exact EPUB start and end CFI, including UTF-16 offsets after a supplementary character, a remote edit, reopening and deletion. This run used a local server and no personal account.
- Formulas use two background workers and a per-reader raster cache sized for eight to at most 32 visible requests. Each raster is capped at 262,144 pixels. Expressions that exceed the renderer's limits continue to use terminal text. A selected formula can also have a marked copy in the visible frame.

### Scrolling a longer document

An additional private Kitty-protocol PTY opened 96 distinct block fractions at 76 × 22 cells (10 × 20 pixels per cell). Three forward/backward traversals returned identical first-page raster hashes. The debug reader's RSS after each traversal was 63,092, 62,768 and 62,764 KiB. After six mode switches, two resizes and a jump to the middle, the protocol log contained 576 uploads and 568 deletions. Eight images remained resident, with a transient peak of 14. No redraw was sent during 1.15 seconds at rest. Reopening at the saved position restored the same four raster hashes and surrounding text.

## Timing and size

Measurements below are individual release runs on an Intel Core i5-13420H with Void Linux. The table uses the terminal palette and the same small MathML EPUB in Scroll. Heading and image times are measured from PTY startup to the first relevant bytes. The warm frame is the first completed synchronized redraw after closing F2. RSS is the reader process alone, before resizing. Terminal startup and protocol negotiation affect the absolute numbers.

| Terminal | Heading, previous / current (ms) | First formula transfer (ms) | Warm redraw (ms) | RSS, previous / current (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Kitty | 242 / 420 | 493 | 27 | 19.0 / 24.9 |
| Foot | 13 / 18 | 108 | 28 | 19.2 / 24.8 |
| Ghostty | 16 / 16 | 87 | 27 | 19.2 / 25.4 |
| Alacritty | 61 / 90 | text | 28 | 19.4 / 21.2 |

Kitty 0.48.2, Foot 1.28.0, Ghostty 1.1.3 and Alacritty 0.17.0 were used. Bookokrat 0.3.14 used 9.7–9.9 MiB on the corresponding Scroll comparison. These figures describe the tested files and machine.

The optimized host executable measured 26,169,760 bytes, compared with 24,347,048 bytes for the previously installed host build (+1.74 MiB, 7.5%). Both use the repository's release profile. The current executable includes the 838,652-byte STIX Two Math font and can render the test document without external TeX tools. The statically linked Linux builds measured 24,566,280 bytes for x86_64 and 21,974,232 bytes for aarch64. The arm64 artifact was cross-compiled on x86_64.

## Illustrated prose

The 54,690,874-byte illustrated Amber EPUB was also tested in the ordinary reader. Six paired trials preserved block 1453, byte 14 and the same copied paragraph after changing column width and reopening. After the prose fast path was added, ten interleaved direct PTY openings per binary gave medians of 244.8 ms before and 249.8 ms after, with overlapping ranges of 233.7–1455.9 and 228.9–400.6 ms. The illustration immediately before «Птица издала…» in chapter nine was 570 × 378 pixels on both builds. Its Sixel bytes had the same SHA-256 digest, including after a backward and forward page turn.

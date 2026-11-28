# ORIGIN benchmark

Measured on this machine: cloud VM, 2 vCPU, `g++ 13.3.0`, `-O2`, C++ core at
2 threads. Reproduce with the commands at the bottom; the binary that produced
these numbers is the one in `server/rust/target/release` plus `tools/bench.cpp`.

## Setup

| item       | value                                                          |
| ---------- | -------------------------------------------------------------- |
| source     | `bench/refs/photo-1025.jpg`, 1200×800 JPEG                     |
| content    | pug in a plaid blanket, forest path, shallow depth of field     |
| reference  | `bench/refs/photo-1011.jpg` (used by `stylecopy` only)          |
| strength   | 0.78                                                            |
| engine     | ORIGIN core 3.1.0, ABI 4, deterministic                         |
| output     | **always the source size** (1200×800); `max_edge` is compute only |

The source is deliberately hard: fur, thin woven stripes, leaves at several
depths. Flat primitives cannot fake it.

## Results — native (no downscale)

| style      |    ms |  SSIM | PSNR dB | edge IoU | sharp | detail | coherence |
| ---------- | ----: | ----: | ------: | -------: | ----: | -----: | --------: |
| photoreal  |   731 | 1.000 |   59.22 |    0.983 | 1.009 |  1.000 |     0.896 |
| painterly  |  1862 | 0.970 |   34.23 |    0.611 | 0.807 |  0.924 |     0.940 |
| flat       |   711 | 0.762 |   23.31 |    0.236 | 0.821 |  0.383 |     0.954 |
| watercolor |   858 | 0.938 |   31.19 |    0.658 | 0.681 |  0.933 |     0.937 |
| lineart    |   683 | 0.264 |    4.56 |    0.129 | 1.607 | −0.003 |     0.478 |
| pixel      |   685 | 0.638 |   24.23 |    0.121 | 0.614 |  0.104 |     0.988 |
| manga      |   642 | 0.088 |    8.70 |    0.053 | 6.903 |  0.016 |     0.722 |
| stylecopy  |  1031 | 0.973 |   20.26 |    0.939 | 1.206 |  0.995 |     0.881 |

`photoreal` is the reconstruction control: SSIM 1.000, PSNR 59 dB, edge IoU
0.98 at full size. Any detail loss in the other styles is therefore the style
operator, not the pipeline.

Peak RSS for the whole run (decode, 8 styles, 8 PNG encodes, 1200×800):
**146.8 MB**; the same run at 768 px compute peaks at **119.6 MB**. A single
render is below both; the figures are the harness's high-water mark.

## Results — bounded compute (768 px long edge, native output)

| style      |    ms |  SSIM | PSNR dB | edge IoU | sharp | detail |
| ---------- | ----: | ----: | ------: | -------: | ----: | -----: |
| photoreal  |  1006 | 0.997 |   38.68 |    0.971 | 0.955 |  1.000 |
| painterly  |  1232 | 0.989 |   37.10 |    0.930 | 0.895 |  0.998 |
| flat       |   532 | 0.747 |   23.06 |    0.170 | 0.736 |  0.293 |
| watercolor |   577 | 0.961 |   32.79 |    0.858 | 0.806 |  0.991 |
| lineart    |   439 | 0.264 |    4.56 |    0.129 | 1.607 | −0.003 |
| pixel      |   426 | 0.627 |   23.79 |    0.116 | 0.620 |  0.089 |
| manga      |   833 | 0.087 |    8.70 |    0.053 | 6.876 |  0.010 |
| stylecopy  |   497 | 0.994 |    23.51 |    0.982 | 0.966 |  0.999 |

Bounded compute is faster for the smoothing styles and *higher* SSIM, because
the base is built from a smaller copy and reconstructed with the guided
upsampler; the detail band still comes from the native image. It is the
practical setting for interactive work, and the UI defaults to native for
final output.

## Before / after — same 768 working size

Generation 2 numbers are from the previous `docs/BENCHMARK.md`; both columns
compare against the source at 768 px. The old pipeline could not output at
native size at all.

| style      | SSIM before | SSIM after | edge IoU before | edge IoU after | sharp before | sharp after |
| ---------- | ----------: | ---------: | --------------: | -------------: | -----------: | ----------: |
| photoreal  |       0.878 |   **0.997** |           0.331 |      **0.971** |            — |       0.955 |
| painterly  |       0.525 |   **0.989** |           0.084 |      **0.930** |            — |       0.895 |
| flat       |       0.558 |   **0.747** |           0.075 |      **0.170** |            — |       0.736 |
| watercolor |       0.382 |   **0.961** |           0.076 |      **0.858** |            — |       0.806 |
| lineart    |       0.210 |       0.264 |           0.089 |          0.129 |            — |       1.607 |
| pixel      |       0.624 |       0.627 |           0.127 |          0.116 |            — |       0.620 |
| manga      |       0.336 |       0.087 |           0.070 |          0.053 |            — |       6.876 |
| stylecopy  |       0.583 |   **0.994** |           0.084 |      **0.982** |            — |       0.966 |

`edge IoU` moving from 0.08 to 0.93 for painterly and 0.08 to 0.98 for
stylecopy is the direct measurement of the blotch defect: before, the output
had almost no edge in common with the source; now it has almost all of them.

`manga` scores low on SSIM and high on `sharpness` **by construction** — a
binary dot screen is not the photograph. It is checked differently; see below.

## Regression suite (`tools/qtest.cpp`)

A small analytic ray tracer renders seven scenes at 384×288 with 4×4
supersampling: matte sphere, glossy sphere, boxes (overlap + occlusion),
cylinder, material row (matte/gloss/metal/glass/wood/plaid), three-light
interior, and a textured floor/wall scene. Each scene carries a ground-truth
render, so the checks compare against geometry rather than against a style's
own output.

Per style and scene:

| check            | what it catches                                              |
| ---------------- | ------------------------------------------------------------ |
| `detail_corr`    | detail band destroyed or inverted                            |
| `sharpness` band | blurry output, or unsharp masking faking definition           |
| `edge_err`       | edge position error in px (chamfer distance to GT edges)     |
| `flatvar`        | blotches: variance inside regions the GT renders flat        |
| `coherence`      | palette label fragmentation                                  |
| dimensions       | silent downscaling                                           |

Screened styles are low-passed (r = 20, one screen period) before scoring and
judged by SSIM of the low-passed field plus flat-region variance; chamfer
distance is meaningless under a periodic carrier. The bar is 0.50 — the
destroyed screens produced during development scored 0.03–0.12, the shipped
one scores 0.50–0.85.

Two non-image invariants:

* **Temporal isolation** — eight consecutive renders of different scenes, then
  the same eight interleaved with another style: all frames bit-identical.
  Proves no frame/buffer bleed and no hidden state.
* **Expansion lock** — expand the canvas on all four sides, then compare the
  original footprint channel by channel: 0 channels changed.

Current result: `RESULT: PASS — every scene and style met its threshold`
(56 scene×style checks + the two invariants).

## Reproduce

```sh
# suite
g++ -O2 -std=c++17 -Wall -Wextra -pthread -I server/cpp \
    tools/qtest.cpp server/cpp/origin_core.cpp -o /tmp/qtest && /tmp/qtest

# benchmark, native
g++ -O2 -std=c++17 -pthread -I server/cpp \
    tools/bench.cpp server/cpp/origin_core.cpp -o /tmp/bench
/tmp/bench bench/refs/photo-1025.jpg bench/refs/photo-1011.jpg bench/out2 0

# benchmark, bounded compute
/tmp/bench bench/refs/photo-1025.jpg bench/refs/photo-1011.jpg bench/out768 768
```

Outputs are written to the directory given as the third argument
(`<style>.png`).

## How to read these numbers

SSIM and edge IoU measure **fidelity to the source**, not beauty. A style that
is meant to depart from the photograph will score lower, and that is correct.
The useful comparisons are (a) against the same style across versions, and
(b) against the geometry ground truth in the suite, where a low score means a
real defect rather than "it is stylised".

`delta_e` is the mean palette distance; for `stylecopy` it is against the
reference palette, for other styles against the source, as a sanity check.
`eigen` (Lab covariance eigenvalues) is printed per run: the source is
`385 / 124 / 13`, `manga` is `1366 / 9 / 1` — evidence the reported numbers
belong to the image actually produced.

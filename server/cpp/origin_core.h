/* ORIGIN compute core — C ABI (generation 3.1)
 *
 * Deterministic image construction and analysis. No neural networks, no
 * pretrained weights, no network access.
 *
 * The pipeline is a two-scale decomposition at input resolution:
 *
 *   base   = guided filter (locally linear in luminance, O(1) per pixel)
 *   detail = input - base, preserved and re-injected
 *
 * Style operations act on the base and on a structure-tensor orientation
 * field; the detail band is never replaced by region averages. Edges are
 * detected on the source and composited once through a coverage buffer.
 *
 * All buffers are owned by the caller after a successful call and must be
 * released with the matching free function.
 */
#ifndef ORIGIN_CORE_H
#define ORIGIN_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define ORIGIN_ABI 6
#define ORIGIN_ERR 256

typedef struct {
    unsigned char *data; /* interleaved RGB, 8 bit per channel */
    int width;
    int height;
    int channels;
} origin_image;

typedef struct {
    /* fidelity to the source, measured at output (native) resolution */
    double psnr;
    double ssim;
    double edge_iou;
    double delta_e;
    double seconds;

    /* principal axes of the output CIELAB covariance */
    double eigen[3];

    double edge_density;

    /* mean |grad L| output / mean |grad L| source. 1.0 = detail preserved.  */
    double sharpness;
    /* Pearson correlation of the high-pass luminance bands (detail location) */
    double detail_corr;
    /* fraction of pixels agreeing with the 3x3 majority palette label        */
    double coherence;

    int width;         /* output pixels (always the input's pixel count)      */
    int height;
    int source_width;
    int source_height;

    int palette;       /* palette entries actually used, 0 if not quantised   */
    int threads;       /* worker threads used for this render                 */

    char method[64];
} origin_metrics;

/* static identity */
const char *origin_version(void);
int origin_abi(void);

/* decode an encoded image (PNG/JPEG/BMP/TGA) into RGB8 */
int origin_decode(const uint8_t *bytes, size_t len, origin_image *out);

/* encode RGB8 into PNG; caller frees with origin_free_buffer */
int origin_encode_png(const origin_image *img, uint8_t **out, size_t *out_len);

void origin_free(origin_image *img);
void origin_free_buffer(uint8_t *p);
const char *origin_last_error(void);
/* set the string origin_last_error returns (used by the scene renderer) */
void origin_set_error(const char *msg);

/* style names: photoreal | painterly | flat | watercolor | lineart | pixel
 *              manga | stylecopy                                            */
int origin_styles(const char **names, int max);

/* Render. `ref` may be NULL except for "stylecopy". `strength` is 0..1
 * (0 leaves the source untouched). `max_edge` is a *compute* budget: above it
 * the render is computed at that long edge and reconstructed to the source's
 * full resolution by guided upsampling. Pass 0 for native computation.
 * `screentone` forces the halftone screen on non-manga styles.
 * The output always has the source's dimensions. */
int origin_stylize(const origin_image *src, const origin_image *ref,
                   const char *style, double strength, int max_edge,
                   int screentone, origin_image *out, origin_metrics *metrics);

/* A baked style: exactly the statistics stylecopy transfers from a reference
 * image, nothing else. CDFs are 256-point cumulative distributions over
 * chroma 0..128; other fields are scalar moments. Baked from the core, so
 * applying a style defined by these numbers is the same arithmetic as copying
 * from the reference image directly — with no reference image and no training.
 * bake_version is a hash of the numbers: it detects hand-edited or truncated
 * files. */
typedef struct {
    int bake_version;
    float chroma_cdf[256]; /* reference chroma CDF                        */
    float mean_l;          /* reference L mean                            */
    float std_l;           /* reference L standard deviation               */
    float mean_hue;        /* chroma-weighted mean hue, radians            */
    float colourfulness;   /* mean chroma 0..128                           */
    float detail_std;      /* std of the reference's high-frequency L       */
    int swatch_count;      /* palette entries (0 = not sampled)            */
    unsigned char swatches[48]; /* sRGB triplets, swatch_count * 3          */
} origin_style_stats;

/* Compute style statistics from an encoded reference image. */
int origin_style_bake(const uint8_t *bytes, size_t len, origin_style_stats *out);

/* Render with a baked style. Same chroma distribution, luminance mean/spread
 * and hue rotation as style="stylecopy" on that reference image. It does not
 * carry the reference's per-pixel high-frequency luminance, which has no
 * compact form: the source's own detail is rescaled to the reference's detail
 * energy instead. No reference image and no model are involved. Rejects a
 * struct whose bake_version does not match its numbers. */
int origin_stylize_baked(const origin_image *src, const origin_style_stats *style,
                         double strength, int max_edge, int screentone,
                         origin_image *out, origin_metrics *metrics);

/* ---- Generation 2: native 2D sheet-stack synthesis ----
 *
 * A description is interpreted into a stack of flat sheets, each one a program
 * over the canvas plane: a signed-distance mask and a paint model. Sheets are
 * composited in paint order, like cels on a background. There is no camera, no
 * 3D scene and no ray: `shot` changes the figure's scale and crop, and volume is
 * read off each sheet's own distance field (a distance-transform normal), which
 * is how a flat drawing gets lit.
 *
 * Pixels are constructed, not sampled from a model: no weights, no diffusion,
 * no noise-based synthesis, no network. The same description, size and seed
 * always produce the same bytes, at any output resolution. Details and the
 * honest limits: docs/gen2/D-invention.md and docs/gen2/E-generation-2.md.
 *
 * `objects` in the metrics below counts composited sheets (the field is kept
 * for ABI compatibility); `lights` counts light rigs in the scene.
 *
 * frame/frame_count > 1 moves the rig's pose parameters, so an animation is a
 * sequence of independently constructed frames, never blended ones. */
typedef struct {
    double seconds;
    int width;
    int height;
    int objects;
    int lights;
    int frame;
    int frames;
    char method[64];
} origin_scene_metrics;

int origin_generate(const char *description, int width, int height, unsigned seed,
                    int frame, int frame_count, origin_image *out,
                    origin_scene_metrics *metrics);

/* Canvas expansion by patch quilting with a lock mask and a minimum-error
 * boundary cut. Pixels inside the original footprint are never modified. */
int origin_expand(const origin_image *src, int left, int right, int top,
                  int bottom, int patch, int overlap, origin_image *out);

#ifdef __cplusplus
}
#endif

#endif /* ORIGIN_CORE_H */

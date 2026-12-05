// ORIGIN Generation 2 — invariants.
//
// These are the properties the engine must hold whatever the picture looks like:
// the distance algebra has the right sign and bounds, a request parses to the
// values that were written, the same request produces the same bytes, output at
// two resolutions is the same picture at two sampling rates, the composition has
// a subject and structure, test-time refinement never makes the measured frame
// worse, and induction recovers a region that the vocabulary can express.

#include "gen2.h"

#include <cmath>
#include <cstdio>
#include <cstring>
#include <vector>

using namespace gen2;

static int g_fail = 0;
static int g_pass = 0;

static void check(bool ok, const char *what) {
    if (ok) {
        ++g_pass;
        std::printf("  ok    %s\n", what);
    } else {
        ++g_fail;
        std::printf("  FAIL  %s\n", what);
    }
}

// ------------------------------------------------------------------ masks ---

static void test_mask_algebra() {
    std::printf("\n== mask algebra ==\n");
    Mask m;
    const int d = m.disk({0.0f, 0.0f}, 10.0f);
    m.root = d;
    check(std::fabs(m.sdf({0, 0}) + 10.0f) < 1e-3f, "disk centre is -r inside");
    check(std::fabs(m.sdf({12, 0}) - 2.0f) < 1e-3f, "disk distance outside is exact");

    Mask u;
    const int a = u.disk({0, 0}, 4.0f);
    const int b = u.disk({20, 0}, 4.0f);
    u.root = u.un(a, b);
    check(u.sdf({10, 0}) > 5.0f, "union of two disks is empty between them");

    V2 lo{}, hi{};
    check(u.bounds(lo, hi) && std::fabs(lo.x + 4.0f) < 1e-3f &&
              std::fabs(hi.x - 24.0f) < 1e-3f,
          "union bounds span both disks");

    Mask s;
    const int big = s.disk({0, 0}, 10.0f);
    const int small = s.disk({0, 0}, 5.0f);
    s.root = s.sub(big, small);
    check(s.sdf({0, 0}) > 0.0f && s.sdf({7, 0}) < 0.0f, "subtraction punches a hole");
}

// ------------------------------------------------------------------ parse ---

static void test_parse() {
    std::printf("\n== prompt grammar (unchanged from prompt.rs) ==\n");
    const Request r = parse(
        "portrait*1.00,mug*1.40,backlit*1.00#shot=0.55;temp=-0.80;contrast=1.02;"
        "sat=1.06;detail=1.30;grain=0.0050;fog=0.0150;exposure=1.00;"
        "shade=cel;expr=1;lens=0.16;charhair=#5b3a86;pal=#112233|#445566|#778899",
        640, 800, 3, 0, 1);
    check(r.tokens.size() == 3, "three tokens");
    check(!r.tokens.empty() && r.tokens[0].first == "portrait", "first token is portrait");
    check(std::fabs(r.art.shot - 0.55f) < 1e-3f, "shot parsed");
    check(std::fabs(r.art.temp + 0.80f) < 1e-3f, "temperature parsed");
    check(std::fabs(r.art.exposure - 1.0f) < 1e-3f, "exposure parsed");
    check(r.art.shade == "cel", "shade parsed");
    check(r.art.expr == 1, "expression parsed");
    check(r.art.hasChar && r.art.hasPal, "identity and palette parsed");
    check(std::fabs(r.art.lens - 0.16f) < 1e-3f, "lens parsed");
}

// ------------------------------------------------------------- invariants ---

static Request portrait_request(int w, int h, bool search) {
    Request r = parse(
        "portrait*1.00,backlit*1.00,soft light*1.00#shot=0.45;temp=-0.40;contrast=1.03;"
        "sat=1.04;detail=1.20;grain=0.0040;fog=0.0100;exposure=1.02;"
        "shade=cel;expr=1;charhair=#4a2f6b;charskin=#f7cfae;charoutfit=#232a44",
        w, h, 11, 0, 1);
    r.search = search;
    return r;
}

static void test_determinism() {
    std::printf("\n== determinism ==\n");
    const Request r = portrait_request(320, 400, false);
    Metrics a{}, b{};
    const Image x = generate(r, &a, nullptr);
    const Image y = generate(r, &b, nullptr);
    check(x.rgb.size() == y.rgb.size() && !x.rgb.empty(), "both frames exist");
    check(x.rgb == y.rgb, "same request produces identical bytes");
    check(std::fabs(a.coverage - b.coverage) < 1e-6f, "same measured coverage");
}

static void test_resolution() {
    std::printf("\n== resolution independence ==\n");
    const Request small = portrait_request(240, 300, false);
    const Request large = portrait_request(480, 600, false);
    Metrics ms{}, ml{};
    const Image s = generate(small, &ms, nullptr);
    const Image l = generate(large, &ml, nullptr);
    // Box-downsample the large frame and compare with the small one: the same
    // composition sampled twice, not two different pictures.
    double diff = 0;
    size_t n = 0;
    for (int y = 0; y < s.h; ++y) {
        for (int x = 0; x < s.w; ++x) {
            for (int c = 0; c < 3; ++c) {
                int acc = 0;
                for (int dy = 0; dy < 2; ++dy) {
                    for (int dx = 0; dx < 2; ++dx) {
                        const size_t i =
                            ((static_cast<size_t>(y * 2 + dy) * l.w + (x * 2 + dx)) * 3 + c);
                        acc += l.rgb[i];
                    }
                }
                const double v = acc / 4.0;
                const size_t j = (static_cast<size_t>(y) * s.w + x) * 3 + c;
                diff += std::fabs(v - s.rgb[j]);
                ++n;
            }
        }
    }
    const double mean = diff / static_cast<double>(n);
    std::printf("  mean |2x downsample - 1x| = %.2f / 255\n", mean);
    check(mean < 18.0, "the same composition at two sampling rates");
    check(std::fabs(ms.coverage - ml.coverage) < 0.06f, "coverage agrees across resolutions");
}

static void test_composition() {
    std::printf("\n== composition ==\n");
    const Request r = portrait_request(320, 400, true);
    Metrics m{};
    int steps = 0;
    const Image img = generate(r, &m, &steps);
    check(!img.rgb.empty() && img.w == 320 && img.h == 400, "frame has the requested size");
    check(m.sheets > 8, "the figure is built from many sheets");
    check(m.coverage > 0.02f && m.coverage < 0.95f, "subject covers a readable share");
    check(m.edge > 0.05f, "the frame has visible structure");
    check(m.contrast > 0.05f, "the frame uses its value range");
    check(steps > 0, "refinement ran");
    check(m.search > 0.30f, "the measured contract is not vacuous");

    long sum = 0, sum2 = 0;
    for (uint8_t v : img.rgb) {
        sum += v;
        sum2 += static_cast<long>(v) * v;
    }
    const double mean = static_cast<double>(sum) / img.rgb.size();
    const double var = static_cast<double>(sum2) / img.rgb.size() - mean * mean;
    check(var > 40.0, "pixels are not a constant field");
}

static void test_animation_is_pose() {
    std::printf("\n== animation frames differ by pose, not by blending ==\n");
    Request a = portrait_request(200, 250, false);
    a.frames = 4;
    a.frame = 0;
    Request b = a;
    b.frame = 2;
    Metrics ma{}, mb{};
    const Image ia = generate(a, &ma, nullptr);
    const Image ib = generate(b, &mb, nullptr);
    size_t changed = 0;
    for (size_t i = 0; i < ia.rgb.size(); ++i) {
        if (ia.rgb[i] != ib.rgb[i]) ++changed;
    }
    const double frac = static_cast<double>(changed) / static_cast<double>(ia.rgb.size());
    std::printf("  %.1f%% of channels differ between frames 0 and 2\n", frac * 100.0);
    check(frac > 0.01, "frames are different constructions");
    check(frac < 0.60, "frames are not unrelated pictures");
}

// ------------------------------------------------------------- induction ---

static void test_induction() {
    std::printf("\n== mask induction ==\n");
    const int n = 48;
    // A target the vocabulary can express: two overlapping discs.
    Mask truth;
    const int a = truth.disk({0.36f, 0.50f}, 0.19f);
    const int b = truth.disk({0.64f, 0.52f}, 0.14f);
    truth.root = truth.un(a, b);

    std::vector<float> field(static_cast<size_t>(n) * n);
    for (int y = 0; y < n; ++y) {
        for (int x = 0; x < n; ++x) {
            const float px = (static_cast<float>(x) + 0.5f) / n;
            const float py = (static_cast<float>(y) + 0.5f) / n;
            const float d = truth.sdf({px, py});
            field[static_cast<size_t>(y) * n + x] = d < 0 ? 1.0f : 0.0f;
        }
    }
    const Induction ind = induce(field, n, 4);
    std::printf("  terms=%d nodes=%d IoU=%.3f\n", ind.terms, ind.nodes, ind.iou);
    check(ind.terms >= 1, "found at least one primitive");
    check(ind.iou > 0.80f, "recovered the region from its own vocabulary");
}

// -------------------------------------------------------------------- main --

int main() {
    std::printf("ORIGIN gen2 — invariants\n");
    test_mask_algebra();
    test_parse();
    test_determinism();
    test_resolution();
    test_composition();
    test_animation_is_pose();
    test_induction();
    std::printf("\n%d passed, %d failed\n", g_pass, g_fail);
    return g_fail == 0 ? 0 : 1;
}

// ORIGIN Generation 2 — mask induction.
//
// Given a target coverage field (a region someone drew, a mask traced from a
// reference image, or the residual of a failed construction), find the shortest
// union of primitives from the current vocabulary that explains it, accepted
// term by term on measured intersection-over-union and polished by coordinate
// descent on the accepted primitive's own parameters.
//
// This is greedy set cover with a shape prior, not a program synthesis system.
// It cannot invent an operator that the vocabulary does not contain. Its job is
// narrower and real: it removes the human from "which ellipse and which capsule
// approximate this region", which is the step that otherwise has to be done by
// hand for every new pose, prop and hair style.

#include "gen2.h"

#include <algorithm>
#include <cmath>
#include <vector>

namespace gen2 {
namespace {

struct Cand {
    int kind = 0;      // 0 ellipse(cx,cy,rx,ry), 1 capsule(x0,x1,r,unused)
    float p[4] = {0.5f, 0.5f, 0.1f, 0.1f};
};

Mask mask_of(const Cand &c) {
    Mask m;
    if (c.kind == 0) {
        m.root = m.ellipse({c.p[0], c.p[1]}, std::max(0.01f, c.p[2]),
                           std::max(0.01f, c.p[3]));
    } else {
        m.root = m.capsule({c.p[0], 0.22f}, {c.p[1], 0.78f}, std::max(0.01f, c.p[2]));
    }
    return m;
}

void raster(const Mask &m, int n, std::vector<uint8_t> &dst) {
    const float aa = 1.0f / static_cast<float>(n);
    for (int y = 0; y < n; ++y) {
        for (int x = 0; x < n; ++x) {
            const float px = (static_cast<float>(x) + 0.5f) / n;
            const float py = (static_cast<float>(y) + 0.5f) / n;
            const float d = m.sdf({px, py});
            if (0.5f - d / aa > 0.5f) dst[static_cast<size_t>(y) * n + x] = 1;
        }
    }
}

float iou_of(const std::vector<uint8_t> &a, const std::vector<uint8_t> &b) {
    size_t inter = 0, uni = 0;
    for (size_t i = 0; i < a.size(); ++i) {
        if (a[i] || b[i]) {
            ++uni;
            if (a[i] && b[i]) ++inter;
        }
    }
    return uni ? static_cast<float>(inter) / static_cast<float>(uni) : 1.0f;
}

/// IoU of (already covered ∪ candidate) against the target.
float union_score(const Cand &c, const std::vector<uint8_t> &have,
                  const std::vector<uint8_t> &want, int n) {
    std::vector<uint8_t> trial = have;
    raster(mask_of(c), n, trial);
    return iou_of(trial, want);
}

}  // namespace

Induction induce(const std::vector<float> &target, int n, int max_terms) {
    Induction out;
    if (n < 8 || target.size() < static_cast<size_t>(n) * n) return out;
    n = std::min(n, 256);

    std::vector<uint8_t> want(static_cast<size_t>(n) * n);
    for (size_t i = 0; i < want.size(); ++i) want[i] = target[i] > 0.5f ? 1 : 0;
    std::vector<uint8_t> have(want.size(), 0);

    int root = -1;
    for (int term = 0; term < max_terms; ++term) {
        const float base = iou_of(have, want);
        Cand best;
        float best_iou = base;
        bool found = false;

        auto consider = [&](const Cand &c) {
            const float s = union_score(c, have, want, n);
            if (s > best_iou + 1e-4f) {
                best_iou = s;
                best = c;
                found = true;
            }
        };

        // Ellipse family: what most regions actually are.
        for (int cy = 0; cy <= 10; ++cy) {
            for (int cx = 0; cx <= 10; ++cx) {
                for (int ry = 0; ry <= 8; ++ry) {
                    for (int rx = 0; rx <= 8; ++rx) {
                        Cand c;
                        c.kind = 0;
                        c.p[0] = 0.06f + 0.088f * static_cast<float>(cx);
                        c.p[1] = 0.06f + 0.088f * static_cast<float>(cy);
                        c.p[2] = 0.035f + 0.028f * static_cast<float>(rx);
                        c.p[3] = 0.035f + 0.028f * static_cast<float>(ry);
                        consider(c);
                    }
                }
            }
        }
        // Capsule family: limbs, hair locks, handles, strokes.
        for (int a = 0; a <= 8; ++a) {
            for (int b = 0; b <= 8; ++b) {
                for (int r = 0; r <= 4; ++r) {
                    Cand c;
                    c.kind = 1;
                    c.p[0] = 0.06f + 0.11f * static_cast<float>(a);
                    c.p[1] = 0.06f + 0.11f * static_cast<float>(b);
                    c.p[2] = 0.025f + 0.022f * static_cast<float>(r);
                    consider(c);
                }
            }
        }
        if (!found || best_iou < base + 0.004f) break;

        // Coordinate descent on the accepted primitive. The grid is coarse on
        // purpose; three rounds of ±step is enough to land on a region the grid
        // only approximates, and it costs a few hundred evaluations, not a few
        // thousand.
        if (best.kind == 0) {
            const float step[4] = {0.012f, 0.012f, 0.010f, 0.010f};
            for (int round = 0; round < 3; ++round) {
                for (int k = 0; k < 4; ++k) {
                    for (float sgn = -1.0f; sgn <= 1.0f; sgn += 2.0f) {
                        Cand trial = best;
                        trial.p[k] = std::max(0.008f, trial.p[k] + sgn * step[k]);
                        const float s = union_score(trial, have, want, n);
                        if (s > best_iou + 1e-5f) {
                            best_iou = s;
                            best = trial;
                        }
                    }
                }
            }
        }

        // Fold the accepted primitive into the accumulated program.
        Mask cand = mask_of(best);
        if (root < 0) {
            out.mask = std::move(cand);
            root = out.mask.root;
        } else {
            const size_t offset = out.mask.n.size();
            for (MaskNode nd : cand.n) {
                if (nd.l >= 0) nd.l += static_cast<int>(offset);
                if (nd.r >= 0) nd.r += static_cast<int>(offset);
                out.mask.n.push_back(std::move(nd));
            }
            root = out.mask.un(root, cand.root + static_cast<int>(offset));
        }
        out.terms = term + 1;
        raster(out.mask, n, have);
    }
    out.mask.root = root;
    out.nodes = static_cast<int>(out.mask.n.size());
    out.iou = iou_of(have, want);
    return out;
}

}  // namespace gen2

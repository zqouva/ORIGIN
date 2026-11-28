// Standalone benchmark harness for the ORIGIN core.
//
// Runs every style on a real photograph at native resolution (or a given
// compute budget), writes the PNGs and prints the measured numbers, including
// the two metrics that expose the old defects: sharpness ratio and detail
// correlation.

#include "../server/cpp/origin_core.h"

#include <cstdio>
#include <sys/resource.h>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

static std::vector<unsigned char> read_file(const char *path) {
    std::vector<unsigned char> out;
    FILE *f = std::fopen(path, "rb");
    if (!f) return out;
    std::fseek(f, 0, SEEK_END);
    long n = std::ftell(f);
    std::fseek(f, 0, SEEK_SET);
    if (n > 0) {
        out.resize(static_cast<size_t>(n));
        size_t rd = std::fread(out.data(), 1, out.size(), f);
        out.resize(rd);
    }
    std::fclose(f);
    return out;
}

static int write_png(const char *path, const origin_image *img) {
    uint8_t *buf = nullptr;
    size_t len = 0;
    if (!origin_encode_png(img, &buf, &len)) return 0;
    FILE *f = std::fopen(path, "wb");
    if (!f) {
        origin_free_buffer(buf);
        return 0;
    }
    std::fwrite(buf, 1, len, f);
    std::fclose(f);
    origin_free_buffer(buf);
    return 1;
}

int main(int argc, char **argv) {
    const char *src_path = argc > 1 ? argv[1] : "bench/refs/photo-1025.jpg";
    const char *ref_path = argc > 2 ? argv[2] : "bench/refs/photo-1011.jpg";
    const char *outdir = argc > 3 ? argv[3] : "bench/out";
    int max_edge = argc > 4 ? std::atoi(argv[4]) : 0;

    std::vector<unsigned char> src_bytes = read_file(src_path);
    if (src_bytes.empty()) {
        std::fprintf(stderr, "cannot read %s\n", src_path);
        return 1;
    }
    origin_image src{};
    if (!origin_decode(src_bytes.data(), src_bytes.size(), &src)) {
        std::fprintf(stderr, "decode failed: %s\n", origin_last_error());
        return 1;
    }
    std::printf("engine : %s (abi %d)\n", origin_version(), origin_abi());
    std::printf("source : %s  %dx%d\n", src_path, src.width, src.height);
    std::printf("compute: %s\n", max_edge > 0 ? "bounded" : "native");

    origin_image ref{};
    bool has_ref = false;
    std::vector<unsigned char> ref_bytes = read_file(ref_path);
    if (!ref_bytes.empty()) {
        has_ref = origin_decode(ref_bytes.data(), ref_bytes.size(), &ref) != 0;
    }

    const char *names[16] = {nullptr};
    int total = origin_styles(names, 16);
    std::printf("styles : %d\n\n", total);
    std::printf("%-12s %8s %6s %7s %8s %7s %7s %7s %7s %6s\n", "style", "ms", "ssim",
                "psnr", "edge_iou", "deltaE", "sharp", "dcorr", "coh", "pal");
    for (int i = 0; i < total; ++i) {
        const char *style = names[i];
        if (std::strcmp(style, "stylecopy") == 0 && !has_ref) continue;
        origin_image out{};
        origin_metrics m{};
        if (!origin_stylize(&src, has_ref ? &ref : nullptr, style, 0.78, max_edge, 0, &out,
                            &m)) {
            std::printf("%-12s FAILED: %s\n", style, origin_last_error());
            continue;
        }
        char path[512];
        std::snprintf(path, sizeof(path), "%s/%s.png", outdir, style);
        write_png(path, &out);
        std::printf("%-12s %8.1f %6.3f %7.2f %8.3f %7.2f %7.3f %7.3f %7.3f %6d\n", style,
                    m.seconds * 1000.0, m.ssim, m.psnr, m.edge_iou, m.delta_e, m.sharpness,
                    m.detail_corr, m.coherence, m.palette);
        std::printf("             %dx%d out · %dx%d src · eigen %.1f/%.1f/%.1f · edges %.2f%% "
                    "· %d threads\n",
                    m.width, m.height, m.source_width, m.source_height, m.eigen[0],
                    m.eigen[1], m.eigen[2], m.edge_density * 100.0, m.threads);
        origin_free(&out);
    }

    origin_free(&src);
    if (has_ref) origin_free(&ref);
    struct rusage ru;
    if (getrusage(RUSAGE_SELF, &ru) == 0)
        std::printf("peak rss %.1f MB (whole run, all 8 styles)\n", ru.ru_maxrss / 1024.0);
    return 0;
}

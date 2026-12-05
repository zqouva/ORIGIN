// ORIGIN Generation 2 — command line renderer.
//
//   gen2_render "portrait*1.0,backlit*1.0#shot=0.6;temp=-0.8;shade=cel" out.png
//               [width] [height] [seed] [--frame K --frames N] [--no-search]
//
// Prints the measured frame report to stdout and writes a PNG. This is the
// harness used to look at the engine without the HTTP server, and the thing the
// benchmark in docs/gen2/J-benchmark.md drives.

// stb's implementation lives in origin_core.cpp, which this binary links; a
// second definition here would be a duplicate symbol.
#include "../stb_image_write.h"

#include "gen2.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>

int main(int argc, char **argv) {
    if (argc < 3) {
        std::fprintf(stderr,
                     "usage: %s <description> <out.png> [w] [h] [seed] "
                     "[--frame K --frames N] [--no-search]\n",
                     argv[0]);
        return 2;
    }
    const std::string desc = argv[1];
    const std::string out = argv[2];
    int w = argc > 3 ? std::atoi(argv[3]) : 768;
    int h = argc > 4 ? std::atoi(argv[4]) : 960;
    unsigned seed = argc > 5 ? static_cast<unsigned>(std::strtoul(argv[5], nullptr, 10)) : 7u;
    int frame = 0, frames = 1;
    bool search = true;
    for (int i = 3; i < argc; ++i) {
        if (std::strcmp(argv[i], "--frame") == 0 && i + 1 < argc) frame = std::atoi(argv[++i]);
        else if (std::strcmp(argv[i], "--frames") == 0 && i + 1 < argc) frames = std::atoi(argv[++i]);
        else if (std::strcmp(argv[i], "--no-search") == 0) search = false;
    }

    gen2::Request req = gen2::parse(desc, w, h, seed, frame, frames);
    req.search = search;
    gen2::Metrics m;
    int steps = 0;
    gen2::Image img = gen2::generate(req, &m, &steps);

    if (!stbi_write_png(out.c_str(), img.w, img.h, 3, img.rgb.data(), img.w * 3)) {
        std::fprintf(stderr, "could not write %s\n", out.c_str());
        return 1;
    }
    std::printf("wrote %s  %dx%d\n", out.c_str(), img.w, img.h);
    std::printf("  sheets=%d nodes=%d lights=%d\n", m.sheets, m.nodes, m.lights);
    std::printf("  coverage=%.3f balance=%.3f contrast=%.3f edge=%.3f colour=%.3f\n",
                m.coverage, m.balance, m.contrast, m.edge, m.colorfulness);
    std::printf("  contract=%.3f refine_steps=%d\n", m.search, steps);
    return 0;
}

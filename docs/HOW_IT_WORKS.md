# how origin / viscera works

so basically the whole idea here is to build an image generator that doesnt use neural nets or pretrained weights at all. instead of guessing pixels from a diffusion model, origin breaks a prompt down into parts, figures out where things go, and actually paints them step by step like a person would in clip studio paint.

## the pipeline

- **prompt + viscera_bridge**: reads what you typed without rewriting it, pulls out the subjects, colors, materials, and lighting, and hands it off to viscera.
- **cvr (constructive visual representation)**: holds the scene graph, 2.5d depth/normals, materials, and lights.
- **rva (recursive visual acquisition)**: stores reusable painting/construction procedures with provenance so the engine can actually learn what works.
- **igr (iterative generative reconstruction)**: solves layout constraints (`above`, `separated`, `within`) and fixes broken parts.
- **mse + painter**: the actual math painting engine. no flat polygons—just continuous curves, bristle strokes, pigment mixing, and layered shading.

## the math (kept simple)

- **ornstein-uhlenbeck (ou) process** (`dX = -lambda * X dt + sigma dW`, from physics/brownian motion): gives brush strokes natural hand wobble that still pulls back toward the line so it doesnt go crazy.
- **kubelka-munk mixing** (`R = 1 + K/S - sqrt((K/S)^2 + 2*K/S)`, from 1931 paint optics): mixes paint colors the way real pigment absorbs and scatters light instead of muddy rgb averaging.
- **beer-lambert law** (`T = exp(-alpha * c * d)`, from optics): makes translucent stuff like veils and glass let light through based on thickness.
- **anisotropic diffusion** (`dc/dt = div(D * grad(c))`, from heat/fluid PDEs): lets wet paint bleed along the direction of fur or cloth instead of blurring everywhere equally.
- **cubic bezier + sin(pi*t) pressure** (standard spline math): tapers every brush stroke smoothly at the start and end like a real pen tablet.
- **fresnel rim light** (`(1 - |n.z|)^2.5`, from optics): adds that soft glowing edge around silhouettes on dark backgrounds.

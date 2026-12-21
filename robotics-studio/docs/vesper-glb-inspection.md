# Vesper GLB inspection

The user-provided `vesper.glb` retrieved from Google Drive was inspected locally. SHA-256: `33443b1bcbd1da0f996a6b509c9b7eca2df5c23468b09b630215eda946f4c654` (46,763,736 bytes). The file is not included in the repository.

- One mesh primitive, 317,502 vertices, 499,840 triangles, one material, three embedded PNG textures (base color, normal and metallic/roughness).
- No skins, bones, or animation clips. A single node has an X-axis quarter-turn. After applying glTF's scene transform and converting Y-up to Z-up, its approximate bounds are X −0.481 to 0.479 m, Y −0.153 to 0.115 m, Z 0 to 1.139 m. Units are assumed, not calibrated.
- Connectivity using raw indices has many seams. After merging exactly coincident positions solely for analysis, 1,476,144 of 1,499,520 triangle corners belong to one connected component; there are three components in total. This is largely a genuinely welded surface, not pre-separated limbs.
- A browser test clipped the actual GLB through its X=0 scene plane into 252,685 and 250,729 textured-surface triangles. This is only a geometric test, not anatomical segmentation or a rig.
- A browser test converted the full actual GLB to a single sampled convex hull, compiled it in MuJoCo, and stepped 0.02 s. The texture and concavity were lost as expected. This is not a standing, walking or collision validation.

The FBX listed alongside the GLB on Hugging Face was not found in the connected Drive and was not downloaded or inspected. An actual-model joint rig was subsequently added; see `vesper-glb-rig.md`. No walking controller has been validated.

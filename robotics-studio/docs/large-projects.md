# Large project files

Project imports read ZIP entries from the original file instead of first copying the entire archive into JavaScript memory. Entries are checked for unsafe paths, duplicate names, declared size limits and damaged data. Export builds entries in sequence and passes the finished Blob back from the worker without an extra full-size byte buffer.

These changes reduce peak memory; they do not make every large model safe to render. A small compressed image can expand into a very large GPU texture, and dense geometry can use far more memory than its file size. The mesh-pairing inspector still limits GLBs to 100 MB, and very complex plane cuts are rejected before allocating their output. Reduce mesh and texture resolution if the browser or device runs out of memory.

The existing project limits remain 512 MiB per archive, 512 MiB per entry, 1 GiB expanded and 10,000 entries. Ordinary ZIP imports and standalone mesh rendering use separate paths and limits.

## Reproduce the large-project test

From `robotics-studio`, run:

```sh
python3 scripts/projects/make_large_vesper_fixture.py ../Vesper-GLB-Articulated.originproj /tmp/Vesper-large.originproj
ORIGIN_LARGE_PROJECT=/tmp/Vesper-large.originproj ORIGIN_STUDIO_URL=http://127.0.0.1:3000/ node scripts/test/browser/origin_large_project_smoke.mjs
```

Set `ORIGIN_BROWSER_EXECUTABLE` and `ORIGIN_BROWSER_ARGS` if your environment needs a custom Chromium. The fixture contains Vesper's 15 visual parts plus an unreferenced 105 MiB incompressible binary asset. It tests archive import, worker export and reopen, **not** rendering a 105 MiB mesh. Delete the fixture when finished.

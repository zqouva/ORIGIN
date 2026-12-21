"""Make a disposable large project for the browser import smoke test."""
import argparse
import json
import os
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument('source', help='Vesper-GLB-Articulated.originproj')
parser.add_argument('output', help='Temporary output path (do not commit)')
args = parser.parse_args()

with zipfile.ZipFile(args.source) as source, zipfile.ZipFile(args.output, 'w') as output:
    for info in source.infolist():
        data = source.read(info.filename)
        if info.filename == 'assets/manifest.json':
            manifest = json.loads(data)
            manifest['packedFiles'].append({
                'logicalPath': 'meshes/load-test.bin',
                'archivePath': 'assets/files/meshes/load-test.bin',
            })
            data = json.dumps(manifest).encode()
        output.writestr(info, data)
    with output.open('assets/files/meshes/load-test.bin', 'w', force_zip64=True) as asset:
        for _ in range(105):
            asset.write(os.urandom(1024 * 1024))
print(f'{args.output}: {os.path.getsize(args.output)} bytes')

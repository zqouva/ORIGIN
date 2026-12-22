#!/usr/bin/env python3
"""Replace only the embedded source in the selected Vesper project."""
import json
import os
from pathlib import Path
import tempfile
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[3]
ARCHIVE = ROOT / 'Vesper-GLB-Articulated.originproj'
source_dir = Path(__file__).with_name('vesper_articulated')
source = source_dir.joinpath('main.cpp').read_text()
header = source_dir.joinpath('origin_robot.hpp').read_text()
network = source_dir.joinpath('vesper_network.hpp').read_text()
old_python = source_dir.joinpath('main.py').read_text()
hardware_guide = source_dir.joinpath('HARDWARE.md').read_text()
with ZipFile(ARCHIVE) as original:
    library = json.loads(original.read('library/all-file-contents.json'))
    old = json.loads(library['origin/code.origincode'])
    readme = next(f['content'] for f in old['files'] if f['path'] == 'README.md')
    readme = readme.split('\n## Code\n', 1)[0]
    readme += ('\n## Code\n\nOpen Code in the hierarchy and run main.cpp to move the virtual model. '
               'For Rapier physics, start simulation and press Run code; this enables Follow code targets. '
               'The C++ controller feeds a bounded phase signal from this repository’s ORIGIN L0 evaluator into a small neural network and sends virtual joint targets. The network has hand-authored weights; it is not trained. '
               'Use Robot part references to add physical identifiers and notes, then save the project. '
               'References are metadata; there is no physical driver or sensor feedback. '
               'Model geometry, inertias, pivots and limits are estimates and not physical safety limits. '
               'See hardware/README.md for the adapter boundary.\n')
    project = {'format': 'origincode', 'version': 1, 'language': 'cpp', 'entry': 'main.cpp',
               'files': [{'path': 'main.cpp', 'content': source}, {'path': 'origin_robot.hpp', 'content': header},
                         {'path': 'vesper_network.hpp', 'content': network}, {'path': 'README.md', 'content': readme}, {'path': 'hardware/README.md', 'content': hardware_guide},
                         {'path': 'examples/previous_controller.py', 'content': old_python}],
               'buildSources': ['main.cpp'], 'includeDirs': []}
    library['origin/code.origincode'] = json.dumps(project)
    with tempfile.NamedTemporaryFile(dir=ARCHIVE.parent, suffix='.originproj', delete=False) as tmp:
        path = Path(tmp.name)
    try:
        with ZipFile(path, 'w') as output:
            for info in original.infolist():
                output.writestr(info, json.dumps(library, ensure_ascii=False).encode() if info.filename == 'library/all-file-contents.json' else original.read(info.filename))
        os.replace(path, ARCHIVE)
    finally:
        path.unlink(missing_ok=True)

import json
from pathlib import Path
import unittest
import zipfile
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]

class ProjectTests(unittest.TestCase):
    def test_archive_cpp_code_and_joint_names(self):
        with zipfile.ZipFile(ROOT / 'Vesper-GLB-Articulated.originproj') as archive:
            self.assertIsNone(archive.testzip())
            files = json.loads(archive.read('library/all-file-contents.json'))
            code = json.loads(files['origin/code.origincode'])
            self.assertEqual((code['language'], code['entry'], code['buildSources']), ('cpp', 'main.cpp', ['main.cpp']))
            embedded = {file['path']: file['content'] for file in code['files']}
            self.assertEqual(embedded['main.cpp'], (HERE / 'main.cpp').read_text())
            self.assertEqual(embedded['origin_robot.hpp'], (HERE / 'origin_robot.hpp').read_text())
            self.assertEqual(embedded['vesper_network.hpp'], (HERE / 'vesper_network.hpp').read_text())
            self.assertEqual(embedded['hardware/README.md'], (HERE / 'HARDWARE.md').read_text())
            self.assertEqual(embedded['examples/previous_controller.py'], (HERE / 'main.py').read_text())
            urdf = ET.fromstring(archive.read('library/files/vesper_glb_articulated.urdf'))
            for name in ('neck_yaw_joint', 'left_shoulder_pitch_joint', 'right_shoulder_pitch_joint'):
                self.assertIsNotNone(urdf.find(f"./joint[@name='{name}']/limit"))

if __name__ == '__main__': unittest.main()

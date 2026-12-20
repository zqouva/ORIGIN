/** Export exactly the floating-base MJCF used by the ORIGIN preview.
 * Called by vesper_sim_probe.py on a trusted local project. */
import {readFileSync, writeFileSync} from 'node:fs';
import {generateMujocoXML} from '../../src/core/parsers/mjcf/mjcfGenerator';

const [input, output] = process.argv.slice(2);
if (!input || !output) throw new Error('Usage: export_mujoco_probe.ts robot.json robot.xml');
const robot = JSON.parse(readFileSync(input, 'utf8'));
const warnings: string[] = [];
const xml = generateMujocoXML({...robot, selection: {type: null, id: null}}, {
  addFloatBase: true, includeSceneHelpers: true, includeActuators: false,
  meshdir: 'meshes/', preserveNumericPrecision: true,
  onWarning: warning => warnings.push(warning),
});
writeFileSync(output, xml);
for (const warning of warnings) console.warn(warning);

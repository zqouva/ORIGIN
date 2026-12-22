import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import puppeteer from 'puppeteer';
const browser = await puppeteer.launch({ headless: true, executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE, args: ['--no-sandbox', '--disable-dev-shm-usage'] });
try {
  const page = await browser.newPage(), errors = []; page.on('pageerror', e => errors.push(e.message)); page.on('console', async m => { if (m.type() === 'error') console.log('browser error:', m.text(), await Promise.all(m.args().map(a => a.evaluate(x => x instanceof Error ? x.stack : String(x)).catch(() => '')))); }); page.on('dialog', d => d.accept());
  await page.setViewport({width:1360,height:900});
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3002/', {waitUntil:'domcontentloaded', timeout:120000});
  await page.waitForSelector('input[aria-label="Open project or file"]', {timeout:60000}); console.log('app ready');
  const cpp = !!process.env.VESPER_CPP_CONTROLLER;
  const source = cpp ? await readFile('scripts/projects/vesper_articulated/main.cpp','utf8') : process.env.VESPER_CONTROLLER ? await readFile('scripts/projects/vesper_articulated/main.py','utf8') : 'import origin_robot as robot\nprint(robot.joint("neck_yaw_joint")["reference"]["hardwareId"])\nrobot.set_position("left_shoulder_pitch_joint", 0.15)\nprint("done")\n';
  const header = cpp ? await readFile('scripts/projects/vesper_articulated/origin_robot.hpp','utf8') : '';
  const network = cpp ? await readFile('scripts/projects/vesper_articulated/vesper_network.hpp','utf8') : '';
  await page.evaluate(({source,header,network,cpp}) => { window.__setup = (async () => {
    const { DEFAULT_LINK, DEFAULT_JOINT } = await import('/src/types/constants.ts');
    const { JointType } = await import('/src/types/robot.ts');
    const { createSingleComponentWorkspace } = await import('/src/core/robot/canonicalWorkspace.ts');
    const { useWorkspaceStore } = await import('/src/store/workspaceStore.ts');
    const { useAssetsStore } = await import('/src/store/assetsStore.ts');
    const names = ['neck_yaw_joint','left_shoulder_pitch_joint','right_shoulder_pitch_joint'];
    const links = Object.fromEntries(['base','one','two','three'].map(id => [id, {...structuredClone(DEFAULT_LINK), id, name:id}]));
    const joints = Object.fromEntries(names.map((name, i) => [name, {...structuredClone(DEFAULT_JOINT), id:name, name, type:JointType.REVOLUTE, parentLinkId:['base','one','two'][i], childLinkId:['one','two','three'][i], angle:0}]));
    const robot = {name:'Vesper test rig',rootLinkId:'base',links,joints};
    useWorkspaceStore.getState().replaceWorkspace(createSingleComponentWorkspace(robot, {componentId:'test-rig'}), {resetHistory:true});
    const project = cpp ? {format:'origincode',version:1,language:'cpp',entry:'main.cpp',files:[{path:'main.cpp',content:source},{path:'origin_robot.hpp',content:header},{path:'vesper_network.hpp',content:network}],buildSources:['main.cpp'],includeDirs:[]} : {format:'origincode',version:1,language:'python',entry:'main.py',files:[{path:'main.py',content:source}],buildSources:[],includeDirs:[]};
    useAssetsStore.getState().addFileContent('origin/code.origincode', JSON.stringify(project));
    const { useCodeTargets } = await import('/src/origin/lab/codeTargets.ts'); const { useCodeRunner } = await import('/src/origin/lab/codeRunner.ts'); window.__targets = useCodeTargets; window.__runner = useCodeRunner; window.__targetHistory = []; useCodeTargets.subscribe(s => window.__targetHistory.push(s.targets.left_shoulder_pitch_joint?.position ?? null)); window.__setupDone = true;
    })().catch(e => { window.__setupError = String(e); });
  }, {source, header, network, cpp});
  await page.waitForFunction(() => window.__setupDone || window.__setupError, {timeout:30000});
  const setupError = await page.evaluate(() => window.__setupError); assert.equal(setupError, undefined);
  await page.waitForFunction(() => document.body.innerText.includes('left_shoulder_pitch_joint'), {timeout:60000}); console.log('small test robot loaded');
  await page.evaluate(() => [...document.querySelectorAll('.origin-hierarchy-tabs button')].find(e => e.textContent.trim() === 'Code').click());
  await page.waitForSelector('.origin-code-layout', {visible:true,timeout:120000});
  await page.waitForFunction(lang => document.querySelector('[aria-label="Programming language"]')?.value === lang, {}, cpp ? 'cpp' : 'python'); console.log('editor ready');
  // Persist an actual editable reference for this project's joint.
  await page.evaluate(() => [...document.querySelectorAll('summary')].find(e => e.textContent === 'Robot part references').click());
  const option = await page.$eval('[aria-label="Reference part"]', el => [...el.options].find(o => o.textContent.includes('neck_yaw_joint'))?.value);
  assert.ok(option); await page.select('[aria-label="Reference part"]', option);
  await page.type('[aria-label="Real part identifier"]', 'motor-17'); console.log('reference entered');
  const reference = await page.evaluate(async () => JSON.parse((await import('/src/store/assetsStore.ts')).useAssetsStore.getState().allFileContents['origin/robot-references.json']));
  assert.ok(Object.values(reference.components).some(c => c.joints['neck_yaw_joint']?.hardwareId === 'motor-17'));
  await page.evaluate(() => [...document.querySelectorAll('button')].find(e => e.textContent === 'Run project').click());
  await page.waitForFunction(() => window.__targetHistory.some(n => Math.abs(n ?? 0) > 0.01), {timeout:120000}).catch(async e => { console.log('Code output:', await page.$eval('.origin-terminal-output', el => el.textContent)); console.log('Target history:', await page.evaluate(() => window.__targetHistory)); throw e; });
  console.log('controller moved');
  await page.waitForFunction(() => !window.__runner.getState().running, {timeout:120000});
  const output = await page.$eval('.origin-terminal-output', el => el.textContent);
  if (cpp) assert.match(output, /ORIGIN virtual motion complete/);
  else if (process.env.VESPER_CONTROLLER) assert.match(output, /Virtual motion complete/);
  else { assert.match(output, /motor-17/); assert.match(output, /done/); }
  console.log('controller finished');
  // Start Rapier and run the same code from the simulation dialog.
  await page.click('button[aria-label="Toolbox"]'); await page.click('button[aria-label="Simulation"]');
  await page.waitForSelector('select[aria-label="Physics engine"]', {timeout:120000});
  await page.evaluate(() => [...document.querySelectorAll('.origin-sim-controls button')].find(b => b.textContent.trim() === 'Start simulation').click());
  await page.waitForFunction(() => document.querySelector('.origin-lab [role=alert]')?.textContent.trim() || document.querySelector('[aria-label="3D virtual robot collision preview"] canvas'), {timeout:120000});
  console.log('Rapier started or error');
  const error = await page.$eval('.origin-lab [role=alert]', e => e.textContent).catch(() => null);
  assert.equal(error, null);
  await page.waitForFunction(() => [...document.querySelectorAll('.origin-sim-controls button')].some(b => b.textContent === 'Run code' && !b.disabled));
  await page.evaluate(() => [...document.querySelectorAll('.origin-sim-controls button')].find(b => b.textContent === 'Run code').click());
  await page.waitForFunction(() => Math.abs(window.__targets.getState().targets.left_shoulder_pitch_joint?.position ?? 0) > 0.01, {timeout:120000});
  assert.equal(await page.evaluate(() => [...document.querySelectorAll('.origin-sim-controls label')].find(e => e.textContent.includes('Follow code targets')).querySelector('input').checked), true);
  await page.waitForFunction(() => [...document.querySelectorAll('.origin-lab p')].some(e => /code targets [1-9]/.test(e.textContent)), {timeout:30000});
  assert.deepEqual(errors, []); console.log(`${cpp ? 'C++ ORIGIN' : 'Python'} API on a small rig, part reference, model motion and Rapier code target passed.`);
} finally { await browser.close(); }

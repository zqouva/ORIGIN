// Exercise the real file picker and the capoeira starter animation timeline.
import assert from 'node:assert/strict';
import path from 'node:path';
import puppeteer from 'puppeteer';
const url = process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/';
const args = process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'];
const project = path.resolve(process.env.ORIGIN_G1_PROJECT || '../Capoeira-research-starter.originproj');
const browser = await puppeteer.launch({ headless: true, executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE, args });
try {
  const page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('dialog', dialog => dialog.accept());
  await page.setViewport({ width: 1360, height: 900 });
  await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForSelector('button[aria-label="File"]', { timeout: 120000 });
  const input = await page.$('input[aria-label="Open project or file"]');
  assert.equal(await input.evaluate(element => element.hasAttribute('accept')), false, 'picker must not filter unknown project extensions');
  const click = async (text) => page.evaluate(label => { const el = [...document.querySelectorAll('button,[role=menuitem]')].find(e => e.textContent.trim() === label); if (!el) throw Error(`Missing ${label}`); el.click(); }, text);
  await page.click('button[aria-label="File"]');
  const chooserPromise = page.waitForFileChooser(); await click('Open Project or File'); const chooser = await chooserPromise; await chooser.accept([project]);
  await page.waitForFunction(() => document.body.innerText.includes('left_elbow_joint'), { timeout: 120000 });
  await new Promise(r => setTimeout(r, 30000)); // large STL meshes load asynchronously
  await page.click('button[aria-label="Toolbox"]'); await page.click('button[aria-label="Animation"]');
  await page.waitForSelector('[aria-label="Animation editor"]');
  assert.equal(await page.$$eval('.origin-animation-frames > span', x => x.length), 5, 'starter animation should be embedded');
  await click('1.00s');
  await page.waitForFunction(async () => (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose?.left_elbow_joint === 0.55);
  await new Promise(r => setTimeout(r, 2000));
  await page.screenshot({ path: '/tmp/origin-animation-bent.png' });
  await click('Reset preview');
  await page.waitForFunction(async () => (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose === null);
  await new Promise(r => setTimeout(r, 2000));
  await page.screenshot({ path: '/tmp/origin-animation-rest.png' });
  await click('Play');
  await page.waitForFunction(() => [...document.querySelectorAll('button')].some(b => b.textContent === 'Stop'), {timeout: 30000});
  await page.waitForFunction(async () => { const p = (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose; return p && p.left_elbow_joint > 0.1; }, {timeout:30000});
  await click('Stop');
  const time = await page.$('input[aria-label="Keyframe time"]'); await time.click({clickCount: 3}); await time.type('3'); await click('Capture pose');
  assert.equal(await page.$$eval('.origin-animation-frames > span', x => x.length), 6);
  // Retime the captured key without overwriting an existing key.
  await time.click({clickCount: 3}); await time.type('2.5'); await click('Move key');
  await page.waitForSelector('button[aria-label="Select keyframe 2.5 seconds"]');
  await time.click({clickCount: 3}); await time.type('2'); await click('Move key');
  assert.ok((await page.$eval('[role="status"]', element => element.textContent)).includes('already exists'));
  assert.deepEqual(errors, []);
  console.log('Capoeira starter import, preview, playback, capture and retiming passed.');
} finally { await browser.close(); }

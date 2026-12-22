import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';

const browser = await puppeteer.launch({ headless: true, executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE,
  args: process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'] });
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.setViewport({ width: 390, height: 844, isMobile: true, hasTouch: true });
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', { waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForSelector('.origin-mobile-panels', { timeout: 120000 });
  assert.equal(await page.$eval('.origin-mobile-panels button:last-child', button => button.getAttribute('aria-pressed')), 'true');
  await page.click('.origin-mobile-panels button:first-child');
  await page.waitForFunction(() => document.querySelector('.origin-mobile-panels button:first-child')?.getAttribute('aria-pressed') === 'true' && document.querySelector('.origin-hierarchy-tabs')?.getBoundingClientRect().width > 200);
  await page.click('.origin-hierarchy-tabs button:nth-child(2)');
  await page.waitForSelector('[aria-label="Visual layers"]');
  const bounds = await page.$eval('.origin-layer-panel', el => ({left: el.getBoundingClientRect().left, right: el.getBoundingClientRect().right}));
  assert.ok(bounds.left >= 0 && bounds.right <= 390, JSON.stringify(bounds));
  await page.click('.origin-hierarchy-tabs button:nth-child(3)');
  await page.waitForSelector('.origin-code-layout', { timeout: 120000 });
  await page.waitForSelector('.origin-code-tabs [role="tab"]');
  await page.evaluate(() => [...document.querySelectorAll('.origin-strand-tree button')].find(button => button.textContent.trim() === 'report.cpp').click());
  assert.equal(await page.$$eval('.origin-code-tabs [role="tab"]', tabs => tabs.length), 2);
  await page.click('[aria-label="Close code workspace"]');
  await page.click('.origin-mobile-panels button:nth-child(2)');
  assert.equal(await page.$eval('.origin-mobile-panels button:nth-child(2)', button => button.getAttribute('aria-pressed')), 'true');
  assert.equal(await page.$eval('.origin-mobile-panels button:first-child', button => button.getAttribute('aria-pressed')), 'false');
  await page.click('.origin-mobile-panels button:last-child');
  await page.evaluate(async () => {
    (await import('/src/store/assetsStore.ts')).useAssetsStore.getState().addFileContent('origin/animation.json', JSON.stringify({version:1,frames:[{time:0,pose:{test_joint:0}},{time:2,pose:{test_joint:1}}]}));
    (await import('/src/origin/workbench/workbenchStore.ts')).useWorkbenchStore.getState().open('animation');
  });
  await page.waitForSelector('[aria-label="Joint keyframe tracks"]');
  await page.click('[aria-label="Select test_joint key at 2 seconds"]');
  const value = await page.$('[aria-label="Joint key value"]');
  await value.click({clickCount: 3}); await value.type('1.5');
  await page.evaluate(() => [...document.querySelectorAll('.origin-channel-editor button')].find(button => button.textContent.trim() === 'Update joint key').click());
  const saved = await page.evaluate(async () => JSON.parse((await import('/src/store/assetsStore.ts')).useAssetsStore.getState().allFileContents['origin/animation.json']));
  assert.equal(saved.frames[1].pose.test_joint, 1.5);
  assert.deepEqual(errors, []);
  console.log('Phone panel navigation, layers, code tabs and joint key editing passed.');
} finally { await browser.close(); }

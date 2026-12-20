// Browser wiring test with a mocked Playground API; does NOT verify the public service.
import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';
const args = process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'];
const browser = await puppeteer.launch({ headless: true, executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE, args });
try {
  const page = await browser.newPage(); const errors = []; let posted;
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('dialog', (dialog) => dialog.accept());
  await page.setRequestInterception(true);
  const intercept = (request) => {
    if (!request.url().startsWith('https://play.rust-lang.org/')) return void request.continue();
    const headers = { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'content-type', 'access-control-allow-methods': 'POST, GET, OPTIONS', 'content-type': 'application/json' };
    if (request.method() === 'OPTIONS') return void request.respond({ status: 204, headers });
    if (request.url().endsWith('/meta/crates')) return void request.respond({ status: 200, headers, body: JSON.stringify({ crates: [{ name: 'serde_json', version: '1.0', id: 'serde_json' }] }) });
    posted = JSON.parse(request.postData());
    return void request.respond({ status: 200, headers, body: JSON.stringify({ success: true, stdout: '{"value":42}\n', stderr: '', exitDetail: 'exit status: 0' }) });
  };
  page.on('request', intercept);
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', { waitUntil: 'domcontentloaded', timeout: 120000 });
  const click = async (label) => { await page.waitForFunction((text) => [...document.querySelectorAll('button')].some((b) => b.textContent.trim() === text), {}, label); await page.evaluate((text) => [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === text).click(), label); };
  const output = async (text) => { try { await page.waitForFunction((value) => [...document.querySelectorAll('pre')].some((el) => el.textContent.includes(value)), { timeout: 90000 }, text); } catch (error) { console.error('Expected', text, 'output:', await page.$$eval('pre', (nodes) => nodes.map((n) => n.textContent)), errors); throw error; } };
  await page.waitForSelector('button[aria-label="Toolbox"]', {timeout:120000}); await page.click('button[aria-label="Toolbox"]'); await page.click('button[aria-label="Code"]');
  await page.select('select[aria-label="Programming language"]', 'rust');
  await page.select('select[aria-label="Rust execution"]', 'playground');
  await click('List available crates'); await output('serde_json 1.0');
  await click('Load Rust + C example (replaces project)'); await output('Loaded Rust + C');
  await click('Send & run on Rust Playground'); await output('{"value":42}');
  assert.equal(posted.channel, 'stable'); assert.ok(posted.code.some((file) => file.name === 'src/native.c')); assert.ok(posted.code.some((file) => file.name === 'build.rs'));
  page.off('request', intercept); await page.setRequestInterception(false);
  await page.select('select[aria-label="Programming language"]', 'python');
  await page.evaluate(() => [...document.querySelectorAll('details')].find(d => d.querySelector('summary')?.textContent === 'Python + WAT').open = true);
  await click('Load Python + WAT example (replaces project)'); await click('Run project'); await output('Python called WAT: 42');
  await page.select('select[aria-label="Programming language"]', 'cpp');
  await click('Load C++ + C example (replaces project)'); await click('Run project'); await output('C++ called C: 42');
  assert.deepEqual(errors, []);
  console.log('Local Python + WAT and C++ + C passed; Rust Playground UI passed with MOCK responses. Public service and native Rust mixed build were not exercised.');
} finally { await browser.close(); }

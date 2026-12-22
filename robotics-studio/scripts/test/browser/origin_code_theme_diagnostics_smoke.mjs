import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';
const browser = await puppeteer.launch({headless:true, executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE, args:process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox','--disable-dev-shm-usage']});
try {
  const page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.message)); page.on('dialog', dialog => dialog.type() === 'prompt' ? dialog.accept('src/program.wat') : dialog.accept());
  await page.setViewport({width:1360,height:900});
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', {waitUntil:'domcontentloaded',timeout:120000});
  await page.waitForSelector('.origin-hierarchy-tabs', {timeout:120000}); await page.click('.origin-hierarchy-tabs button:nth-child(3)');
  await page.waitForSelector('.origin-code-layout', {timeout:120000});
  const click = label => page.evaluate(text => { const button = [...document.querySelectorAll('button')].find(item => item.textContent.trim() === text); if (!button || button.disabled) throw Error(`Missing or disabled ${text}`); button.click(); }, label);
  await page.select('[aria-label="Code workspace theme"]', 'tokyo-night');
  await page.waitForFunction(() => document.querySelector('.origin-code-workspace')?.getAttribute('data-code-theme') === 'tokyo-night');
  await page.waitForSelector('.monaco-editor', {timeout:120000});
  await page.waitForFunction(() => getComputedStyle(document.querySelector('.monaco-editor')).backgroundColor === 'rgb(26, 27, 38)', {timeout:30000});
  assert.equal(await page.evaluate(() => localStorage.getItem('origin-code-theme')), 'tokyo-night');
  await page.waitForFunction(() => document.querySelector('.monaco-editor')?.getBoundingClientRect().width > 100);
  await page.focus('.monaco-editor .native-edit-context');
  await page.keyboard.press('Home'); await page.keyboard.type('#reg');
  await page.keyboard.down('Control'); await page.keyboard.press('Space'); await page.keyboard.up('Control');
  await page.waitForFunction(() => document.querySelector('.suggest-widget.visible')?.textContent.includes('#region'), {timeout:30000});
  await page.keyboard.press('Escape');
  await page.select('[aria-label="Programming language"]', 'python');
  await page.waitForFunction(() => document.querySelector('.origin-code-editor header strong')?.textContent === 'main.py');
  await page.waitForSelector('.monaco-editor .line-numbers');
  await page.click('.monaco-editor .line-numbers');
  await page.waitForSelector('.origin-breakpoint-glyph');
  assert.match(await page.$eval('.origin-debug-panel', el => el.textContent), /main.py:1/);
  await click('Start Python debug');
  await page.waitForFunction(() => document.querySelector('.origin-debug-panel')?.textContent.includes('Paused at main.py:1'), {timeout:120000});
  await page.waitForSelector('.origin-debug-current-line');
  await click('Stop debug');
  await click('Plain editor');
  const source = async text => page.$eval('textarea[aria-label="Source code"]', (el, value) => { Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(el,value); el.dispatchEvent(new Event('input',{bubbles:true})); }, text);
  const runError = async (language, code, path) => {
    await page.select('[aria-label="Programming language"]', language); await source(code); await click('Run project');
    try { await page.waitForFunction(name => [...document.querySelectorAll('.origin-diagnostics li button')].some(button => button.textContent.includes(name)), {timeout:120000}, path); }
    catch(error) { console.error(language, 'output:', await page.$$eval('pre', nodes => nodes.map(n => n.textContent)), 'diagnostics:', await page.$eval('.origin-diagnostics', el => el.textContent)); throw error; }
    await page.evaluate(() => document.querySelector('.origin-diagnostics li button').click());
    assert.equal(await page.$eval('.origin-code-editor header strong', el => el.textContent), path);
  };
  await runError('cpp', '#include <iostream>\nint main() { return missing_name; }\n', 'src/main.cpp');
  await runError('c', '#include <stdio.h>\nint main(void) { return missing_name; }\n', 'main.c');
  await runError('python', 'value = 1\nraise ValueError("problem")\n', 'main.py');
  await runError('rust', 'fn main() {\n let value: i32 = "bad";\n}\n', 'src/main.rs');
  await page.select('[aria-label="Programming language"]', 'wat'); await click('Rename file');
  await runError('wat', '(module\n (func (export "main") (result i32) broken)\n)', 'src/program.wat');
  await page.setViewport({width:390,height:844});
  const widths = await page.evaluate(() => ({page:document.documentElement.scrollWidth,screen:window.innerWidth})); assert.ok(widths.page <= widths.screen, JSON.stringify(widths));
  assert.deepEqual(errors, []); console.log('Tokyo Night editor and source-linked C, C++, Python, Rust and WAT diagnostics passed.');
} finally { await browser.close(); }

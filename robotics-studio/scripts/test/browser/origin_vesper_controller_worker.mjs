import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import puppeteer from 'puppeteer';
const browser = await puppeteer.launch({headless:true, executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE, args:['--no-sandbox','--disable-dev-shm-usage']});
try {
  const page = await browser.newPage();
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3002/', {waitUntil:'domcontentloaded',timeout:120000});
  const source = await readFile('scripts/projects/vesper_articulated/main.py','utf8');
  await page.evaluate(source => {
    const names = ['neck_yaw_joint','left_shoulder_pitch_joint','right_shoulder_pitch_joint'];
    const robot = {name:'Vesper',links:[],joints:names.map(id => ({id,name:id,type:'revolute',parent:'a',child:'b',position:0,lower:-1,upper:1,controllable:true,reference:null}))};
    const project = {format:'origincode',version:1,language:'python',entry:'main.py',files:[{path:'main.py',content:source}],buildSources:[],includeDirs:[]};
    const worker = new Worker('/src/origin/lab/pythonWorker.ts', {type:'module'});
    window.__messages = []; worker.onmessage = event => window.__messages.push(event.data); worker.onerror = event => window.__messages.push({type:'error',message:event.message});
    worker.postMessage({project,input:'',base:new URL('origin-python/',location.href).href,robot});
  },source);
  await page.waitForFunction(() => window.__messages?.some(m => m.type === 'done' || m.type === 'error'), {timeout:60000});
  const messages = await page.evaluate(() => window.__messages);
  assert.equal(messages.find(m => m.type === 'error'), undefined, JSON.stringify(messages.filter(m => m.type === 'error')));
  const targets = messages.filter(m => m.type === 'robot-position');
  assert.equal(targets.length, 27);
  assert.ok(targets.some(m => m.jointId === 'left_shoulder_pitch_joint' && m.position > .1));
  assert.ok(targets.every(m => Number.isFinite(m.position) && Math.abs(m.position) <= .1500001));
  assert.ok(messages.some(m => m.type === 'output' && m.line.includes('Virtual motion complete')));
  console.log('Vesper Python controller produced 27 bounded robot commands in the browser worker.');
} finally { await browser.close(); }

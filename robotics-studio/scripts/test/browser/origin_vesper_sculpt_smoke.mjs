// Test both generated Vesper projects through the real import and MuJoCo UI.
import puppeteer from 'puppeteer';import assert from 'node:assert/strict';import path from 'node:path';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS?JSON.parse(process.env.ORIGIN_BROWSER_ARGS):['--no-sandbox','--disable-dev-shm-usage']});
try{
 for(const variant of ['Original','Dual']){
  const page=await browser.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>d.accept());
  page.on('console',async m=>{if(m.type()==='error')console.log(variant,'browser error',m.text(),await Promise.all(m.args().map(a=>a.evaluate(x=>x instanceof Error ? {message:x.message,stack:x.stack}:x).catch(()=>null))));});
  await page.setViewport({width:1360,height:900});await page.goto(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
  await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});
  await (await page.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve(`../Vesper-${variant}-Sculpt.originproj`));
  await page.waitForFunction(()=>document.body.innerText.includes('left_hip_pitch_joint'),{timeout:120000}).catch(async e=>{console.log((await page.evaluate(()=>document.body.innerText)).slice(-3000));throw e;});
  await page.waitForFunction(()=>!document.body.innerText.includes('Loading robot...'),{timeout:120000});await new Promise(r=>setTimeout(r,10000));await page.screenshot({path:`/tmp/vesper-sculpt-${variant.toLowerCase()}.png`});
  await page.click('button[aria-label="Toolbox"]');await page.click('button[aria-label="Animation"]');
  await page.waitForSelector('[aria-label="Animation editor"]');assert.equal(await page.$$eval('.origin-animation-frames > span',x=>x.length),3);
  await page.evaluate(()=>[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='1.00s').click());
  await page.waitForFunction(async()=> (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose?.left_elbow_joint===.32 && (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose?.left_index_middle_joint===.30);
  await page.evaluate(()=>[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Reset preview').click());
  await page.click('button[aria-label="Toolbox"]');await page.click('button[aria-label="Simulation"]');await page.waitForSelector('select[aria-label="Physics engine"]');await page.select('select[aria-label="Physics engine"]','mujoco');
  await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Start MuJoCo').click());
  await page.waitForFunction(()=>document.querySelector('.origin-lab [role=alert]')?.textContent.trim()||document.querySelector('[aria-label="MuJoCo robot preview"] canvas'),{timeout:120000});
  const error=await page.$eval('.origin-lab [role=alert]',e=>e.textContent).catch(()=>null);assert.equal(error,null);
  await page.waitForFunction(()=>[...document.querySelectorAll('.origin-lab p')].some(e=>{const m=e.textContent.match(/Time ([\d.]+) s/);return m&&+m[1]>=.10;}),{timeout:60000});
  await page.screenshot({path:`/tmp/vesper-sculpt-${variant.toLowerCase()}-mujoco.png`});
  assert.deepEqual(errors,[]);console.log(variant,'import, animation frames, MuJoCo render and stepping passed');await page.close();
 }
}finally{await browser.close();}

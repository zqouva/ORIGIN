import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';
import { mkdtemp, readdir, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';

const output=await mkdtemp(path.join(tmpdir(),'origin-training-'));
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:['--no-sandbox','--disable-dev-shm-usage']});
try {
 const page=await browser.newPage(),errors=[];
 const cdp=await page.createCDPSession(); await cdp.send('Page.setDownloadBehavior',{behavior:'allow',downloadPath:output});
 page.on('pageerror',e=>errors.push(e.message));
 await page.setViewport({width:1360,height:900});
 await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3002/',{waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:60000});
 await page.evaluate(() => { window.__setup = (async () => {
   const {DEFAULT_LINK,DEFAULT_JOINT}=await import('/src/types/constants.ts');
   const {JointType}=await import('/src/types/robot.ts');
   const {createSingleComponentWorkspace}=await import('/src/core/robot/canonicalWorkspace.ts');
   const {useWorkspaceStore}=await import('/src/store/workspaceStore.ts');
   const links=Object.fromEntries(['base','tip'].map(id=>[id,{...structuredClone(DEFAULT_LINK),id,name:id}]));
   const joint={...structuredClone(DEFAULT_JOINT),id:'knee',name:'knee',parentLinkId:'base',childLinkId:'tip',type:JointType.REVOLUTE,limit:{lower:-.6,upper:.6}};
   useWorkspaceStore.getState().replaceWorkspace(createSingleComponentWorkspace({name:'Training rig',rootLinkId:'base',links,joints:{knee:joint}},{componentId:'test-rig'}),{resetHistory:true}); window.__ready=true;
 })().catch(e=>window.__setupError=String(e)); });
 await page.waitForFunction(()=>window.__ready || window.__setupError,{timeout:30000});
 assert.equal(await page.evaluate(()=>window.__setupError),undefined);
 await page.click('button[aria-label="Toolbox"]'); await page.click('button[aria-label="Simulation"]');
 await page.waitForSelector('select[aria-label="Physics engine"]',{timeout:120000});
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(e=>e.textContent.trim()==='Start simulation').click());
 await page.waitForSelector('.origin-training-panel summary',{timeout:120000});
 await page.click('.origin-training-panel summary');
 const setNumber=async(selector,value)=>{await page.$eval(selector,(el,value)=>{const setter=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;setter.call(el,value);el.dispatchEvent(new Event('input',{bubbles:true}));},value)};
 await setNumber('[aria-label="Training episodes"]','2'); await setNumber('[aria-label="Training steps"]','20');
 await page.evaluate(()=>[...document.querySelectorAll('.origin-training-panel button')].find(e=>e.textContent==='Train locally').click());
 await page.waitForFunction(()=>document.querySelector('.origin-training-panel [role=status]')?.textContent.includes('Training finished'),{timeout:120000}).catch(async e=>{console.log('Training status:',await page.$eval('.origin-training-panel [role=status]',el=>el.textContent));throw e;});
 assert.equal(await page.$eval('.origin-training-panel button:nth-child(5)',el=>el.disabled),false);
 await page.evaluate(()=>[...document.querySelectorAll('.origin-training-panel button')].find(e=>e.textContent==='Download weights').click());
 let filename; for(let i=0;i<50;i++){ filename=(await readdir(output)).find(name=>name.endsWith('.json')); if(filename) break; await new Promise(resolve=>setTimeout(resolve,100)); }
 assert.ok(filename,'policy download not created'); const saved=JSON.parse(await readFile(path.join(output,filename),'utf8')); assert.equal(saved.training.episodes,2); assert.ok(saved.weights.w1.length>0);
 await (await page.$('[aria-label="Import neural weights"]')).uploadFile(path.join(output,filename));
 await page.waitForFunction(()=>document.querySelector('.origin-training-panel [role=status]')?.textContent.includes('Loaded policy trained for 2 episodes.'));
 const second=structuredClone(saved); second.weights.b3[0]+=.2; await writeFile(path.join(output,'second.json'),JSON.stringify(second));
 await page.click('.origin-training-merge > summary');
 await (await page.$('[aria-label="Second neural weights"]')).uploadFile(path.join(output,'second.json'));
 await page.evaluate(()=>[...document.querySelectorAll('.origin-training-panel button')].find(e=>e.textContent==='Merge weights').click());
 await page.waitForFunction(()=>document.querySelector('.origin-training-panel [role=status]')?.textContent.includes('Merged weights loaded.'));
 await rm(path.join(output,filename));
 await page.evaluate(()=>[...document.querySelectorAll('.origin-training-panel button')].find(e=>e.textContent==='Download weights').click());
 let mergedName; for(let i=0;i<50;i++){mergedName=(await readdir(output)).find(name=>name === filename); if(mergedName) break; await new Promise(resolve=>setTimeout(resolve,100));}
 assert.ok(mergedName,'merged policy download not created'); const merged=JSON.parse(await readFile(path.join(output,mergedName),'utf8'));
 assert.equal(merged.training.merge.secondWeight,.5); assert.ok(Math.abs(merged.weights.b3[0]-saved.weights.b3[0]-.1)<1e-10);

 await page.evaluate(()=>[...document.querySelectorAll('.origin-training-panel button')].find(e=>e.textContent==='Test policy').click());
 await page.waitForFunction(()=>[...document.querySelectorAll('.origin-training-panel button')].some(e=>e.textContent==='Stop policy'&&!e.disabled));
 await page.evaluate(()=>[...document.querySelectorAll('.origin-training-panel button')].find(e=>e.textContent==='Stop policy').click());
 assert.deepEqual(errors,[]); console.log('Browser trained 2 REINFORCE episodes on Rapier; weights downloaded, reimported, merged and policy playback controls enabled.');
} finally {await browser.close(); await rm(output,{recursive:true,force:true});}

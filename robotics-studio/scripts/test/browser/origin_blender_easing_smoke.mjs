import assert from 'node:assert/strict';
import path from 'node:path';
import puppeteer from 'puppeteer';
const browser = await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox','--disable-dev-shm-usage']});
try {
 const page=await browser.newPage(), errors=[];page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>d.accept());
 await page.setViewport({width:1360,height:900});await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});await (await page.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve('../Capoeira-research-starter.originproj'));
 await page.waitForFunction(()=>document.body.innerText.includes('left_elbow_joint'),{timeout:120000});
 await page.click('button[aria-label="Toolbox"]');await page.click('button[aria-label="Animation"]');await page.waitForSelector('[aria-label="Animation editor"]');
 await page.click('button[aria-label="Select keyframe 0 seconds"]');await page.select('[aria-label="Keyframe interpolation"]','cubic-in');
 await page.waitForFunction(async()=>{const t=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState().allFileContents['origin/animation.json'];return t && JSON.parse(t).frames[0].interpolation==='cubic-in';});
 const result=await page.evaluate(async()=>{const {readAnimation,interpolate}=await import('/src/origin/animation/animation.ts');const text=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState().allFileContents['origin/animation.json'];const frames=readAnimation(text).frames, a=frames[0],b=frames[1], mid=interpolate(frames,(a.time+b.time)/2);return {a:a.pose.left_elbow_joint,b:b.pose.left_elbow_joint,mid:mid.left_elbow_joint};});
 assert.ok(Math.abs(result.mid - (result.a+(result.b-result.a)/8))<1e-9,JSON.stringify(result));
 assert.deepEqual(errors,[]);console.log('Blender cubic interpolation selection, persistence and evaluated pose passed.');
}finally{await browser.close();}

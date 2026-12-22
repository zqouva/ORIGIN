import puppeteer from 'puppeteer';
import path from 'node:path';
import assert from 'node:assert/strict';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox','--disable-dev-shm-usage']});
try{
 const p=await browser.newPage(), errors=[];p.on('pageerror',e=>errors.push(e.message));p.on('console',m=>{if(m.type()==='error')console.log('console',m.text())});
 await p.setViewport({width:1360,height:900});const url=new URL(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/');url.searchParams.set('regressionDebug','1');await p.goto(url.href,{waitUntil:'domcontentloaded',timeout:120000});
 await p.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});await (await p.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve(process.env.ORIGIN_VESPER_PROJECT||'../Vesper-GLB-Performance.originproj'));
 await p.waitForFunction(async()=>{const a=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState();return !!a.assets['meshes/vesper_torso.glb']},{timeout:180000});
 await p.click('button[aria-label="Toolbox"]');await p.click('button[aria-label="Mesh pairing"]');await p.waitForSelector('[aria-label="Mesh pairing"]');
 await p.select('select[aria-label="GLB asset"]','meshes/vesper_torso.glb');
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent.trim()==='Inspect parts').click());
 await p.waitForSelector('select[aria-label="Rigid mesh part"]',{timeout:90000});
 await p.evaluate(()=>document.querySelector('.origin-rig-panel details summary').click());
 await p.waitForSelector('[aria-label="Mesh editing preview"] canvas',{timeout:30000});
 const clickButton=label=>p.evaluate(label=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent===label).click(),label);
 const selectFaces=async()=>{
   await p.$eval('[aria-label="Mesh editing preview"]',e=>e.scrollIntoView({block:'center'}));
   const b=await p.$eval('[aria-label="Mesh editing preview"] canvas',e=>{const r=e.getBoundingClientRect();return{x:r.x,y:r.y,w:r.width,h:r.height}});
   for(let i=0;i<9;i++){await p.mouse.click(b.x+b.w*(.35+.15*(i%3)),b.y+b.h*(.35+.15*Math.floor(i/3)));if(await p.$eval('.origin-rig-panel',e=>/\b[1-9]\d* faces selected/.test(e.innerText)))break;}
   return p.$eval('.origin-rig-panel',e=>Number(e.innerText.match(/(\d+) faces selected/)?.[1]));
 };
 const volumeCount=await selectFaces();assert.ok(volumeCount>0);
 await clickButton('Clear selection');
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel label')].find(x=>x.textContent.includes('Connected brush (shared edges)')).querySelector('input').click());
 const selectedCount=await selectFaces();assert.ok(selectedCount>0&&selectedCount<=volumeCount);console.log('connected selected',selectedCount,'volume',volumeCount);
 assert.ok(selectedCount>0);
 await p.$eval('input[aria-label="Texture paint color"]',e=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,'#ff0000');e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));});
 await clickButton('Paint selected faces onto texture');
 const status=await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent);console.log('paint',status);assert.match(status,/Painted selected UV faces/);
 await clickButton('Undo last edit');assert.match(await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent),/undone/);
 await clickButton('Redo last edit');assert.match(await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent),/redone/);
 await p.select('select[aria-label="Pair target link"]','torso');
 await clickButton('Replace matching visual with edited parts');
 await p.waitForFunction(()=>/Applied 1 visual parts|Could not|locked|changed during export|cannot be replaced/i.test(document.querySelector('.origin-rig-panel [role=status]')?.textContent||''),{timeout:180000});
 assert.match(await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent),/Applied 1 visual parts/);
 const info=await p.evaluate(async()=>{
   const w=(await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState(),a=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState();
   const {GLTFLoader}=await import('/node_modules/three/examples/jsm/loaders/GLTFLoader.js');
   const loader=new GLTFLoader(),visual=w.workspace.components.vesper.robot.links.torso.visual;
   const paths=['meshes/vesper_torso.glb',visual.meshPath],out=[];
   for(const path of paths){
     const model=await loader.parseAsync(await(await fetch(a.assets[path])).arrayBuffer(),'');let found;
     model.scene.traverse(m=>{if(m.isMesh&&!found)found=m});const image=found.material.map.image;
     const canvas=document.createElement('canvas');canvas.width=image.width;canvas.height=image.height;const ctx=canvas.getContext('2d');ctx.drawImage(image,0,0);const pixels=ctx.getImageData(0,0,canvas.width,canvas.height).data;
     out.push({pixels:Array.from(pixels),triangles:(found.geometry.index?.count??found.geometry.attributes.position.count)/3,uv:found.geometry.attributes.uv.count,width:image.width,height:image.height});
   }
   let changed=0,red=0,alphaChanged=0;for(let i=0;i<out[0].pixels.length;i+=4){const a=out[0].pixels,b=out[1].pixels;if(a[i]!==b[i]||a[i+1]!==b[i+1]||a[i+2]!==b[i+2]){changed++;if(b[i]>200&&b[i+1]<20&&b[i+2]<20)red++;}if(a[i+3]!==b[i+3])alphaChanged++;}
   const {exportProject}=await import('/src/features/file-io/utils/projectExport.ts'),{importProject}=await import('/src/features/file-io/utils/projectImport.ts');
   const archive=await exportProject({name:'Texture paint test',lang:'en',workspace:w.workspace,workspaceHistory:w.history,assets:{availableFiles:a.availableFiles,assetUrls:a.assets,allFileContents:a.allFileContents,motorLibrary:a.motorLibrary,selectedFileName:a.selectedFile?.name??null}});
   const imported=await importProject(archive.blob);return {changed,red,alphaChanged,width:out[1].width,height:out[1].height,originalTriangles:out[0].triangles,paintedTriangles:out[1].triangles,path:visual.meshPath,savedPath:imported.workspace.components.vesper.robot.links.torso.visual.meshPath,asset:!!imported.assets.assetUrls[visual.meshPath]};
 });
 console.log('painted export',info);assert.ok(info.changed>0&&info.red>0&&info.changed<10000);assert.equal(info.alphaChanged,0);assert.equal(info.paintedTriangles,info.originalTriangles);assert.equal(info.path,info.savedPath);assert.ok(info.asset);assert.deepEqual(errors,[]);
 console.log('texture paint smoke passed');
} finally {await browser.close();}

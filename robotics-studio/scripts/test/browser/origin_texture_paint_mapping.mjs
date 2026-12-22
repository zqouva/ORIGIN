import puppeteer from 'puppeteer';
import assert from 'node:assert/strict';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS?JSON.parse(process.env.ORIGIN_BROWSER_ARGS):['--no-sandbox','--disable-dev-shm-usage']});
try {
 const p=await browser.newPage(); await p.goto(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
 const result=await p.evaluate(async()=>{
  const transformed=await (await fetch('/src/origin/rigging/texturePaint.ts')).text();
  const modulePath=transformed.match(/from \"([^\"]*three\.js\?[^\"]+)\"/)?.[1]; if(!modulePath)throw new Error('Cannot resolve Three.js');
  const THREE=await import(modulePath);
  const historyPath='/src/origin/rigging/meshEditHistory.ts';
  const historySource=await (await fetch(historyPath)).text();
  const texturePath=historySource.match(/from \"([^\"]*texturePaint\.ts[^\"]*)\"/)?.[1]; if(!texturePath)throw new Error('Cannot resolve paint module');
  const {paintSelectedTexture}=await import(texturePath);
  const {MeshEditHistory}=await import(historyPath);
  const image=document.createElement('canvas');image.width=image.height=64;const c=image.getContext('2d');c.fillStyle='#00ff00';c.fillRect(0,0,64,64);
  const texture=new THREE.CanvasTexture(image);texture.flipY=false;texture.colorSpace=THREE.SRGBColorSpace;
  const source=new THREE.Mesh(new THREE.PlaneGeometry(2,2),new THREE.MeshBasicMaterial({map:texture}));
  const painted=paintSelectedTexture(source,new Set([0]),'#ff0000',1);
  const renderer=new THREE.WebGLRenderer({antialias:false});renderer.setSize(64,64);const scene=new THREE.Scene(),camera=new THREE.OrthographicCamera(-1,1,1,-1,.1,10);camera.position.z=2;camera.updateMatrixWorld();scene.add(painted);
  const target=new THREE.WebGLRenderTarget(64,64);renderer.setRenderTarget(target);renderer.render(scene,camera);const pixels=new Uint8Array(64*64*4);renderer.readRenderTargetPixels(target,0,0,64,64,pixels);
  const ray=new THREE.Raycaster(), samples=[];
  for(const [x,y] of [[10,14],[10,50],[50,10],[50,46]]){ray.setFromCamera(new THREE.Vector2((x+.5)/32-1,(y+.5)/32-1),camera);const hit=ray.intersectObject(painted)[0];const i=4*(y*64+x);samples.push({face:hit?.faceIndex,r:pixels[i],g:pixels[i+1],b:pixels[i+2]});}
  const before=c.getImageData(0,0,64,64).data;let originalRed=0;for(let i=0;i<before.length;i+=4)if(before[i]>200)originalRed++;
  scene.remove(painted);
  const historyScene=new THREE.Scene(), h=new MeshEditHistory(historyScene); historyScene.add(source);h.apply({parent:historyScene,original:source,pieces:[painted]});h.undo();let disposed=0;painted.material.map.addEventListener('dispose',()=>disposed++);const other=source.clone();other.geometry=source.geometry.clone();h.apply({parent:historyScene,original:source,pieces:[other]});
  target.dispose();renderer.dispose();renderer.forceContextLoss();return {samples,originalRed,disposed,sourceTextureSame:source.material.map===texture};
 });
 console.log('paint mapping',result);assert.equal(result.originalRed,0);assert.equal(result.disposed,1);assert.ok(result.sourceTextureSame);
 assert.ok(result.samples.some(s=>s.face===0&&s.r>200&&s.g<50));assert.ok(result.samples.some(s=>s.face===1&&s.g>200&&s.r<50));
 assert.ok(result.samples.every(s=>s.face===0?s.r>200&&s.g<50:s.face===1?s.g>200&&s.r<50:false));
 console.log('texture mapping passed');
} finally {await browser.close();}

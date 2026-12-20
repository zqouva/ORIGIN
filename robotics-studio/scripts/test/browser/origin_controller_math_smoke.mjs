// Verify the actual Vite/browser modules (including the CommonJS QP solver).
import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS?JSON.parse(process.env.ORIGIN_BROWSER_ARGS):['--no-sandbox','--disable-dev-shm-usage']});
try {
 const page=await browser.newPage();
 await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3001/',{waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('button[aria-label="File"]',{timeout:120000});
 const result=await page.evaluate(async()=>{
   const {solveWeightedWbc}=await import('/src/origin/lab/controllers/legged/weightedWbc.ts');
   const {ContactKalmanEstimator}=await import('/src/origin/lab/controllers/legged/contactEstimator.ts');
   const {SwingTrajectoryPlanner}=await import('/src/origin/lab/controllers/legged/swingTrajectory.ts');
   const {optimizeDial}=await import('/src/origin/lab/controllers/dial/optimizer.ts');
   const n=7, mass=Array.from({length:n},(_,i)=>Array.from({length:n},(_,j)=>Number(i===j))), jacobian=Array.from({length:3},(_,i)=>Array.from({length:n},(_,j)=>Number(i===j)));
   const model={mass,nonlinear:[0,0,9,0,0,0,2],jacobian,jacobianDot:jacobian.map(row=>row.map(()=>0)),velocity:Array(n).fill(0),contacts:[true],torqueLimits:[10],friction:.5};
   const targets={baseAcceleration:Array(6).fill(0),contactForces:[0,0,9],swingPosition:[0,0,0],swingVelocity:[0,0,0],measuredPosition:[0,0,0],measuredVelocity:[0,0,0],swingKp:2,swingKd:3,weights:{base:1,swing:1,contactForce:1}};
   const wbc=solveWeightedWbc(model,targets);
   const estimator=new ContactKalmanEstimator(1,{imuPosition:.03,imuVelocity:.04,footProcess:.05,footPosition:.01,footVelocity:.02,footHeight:.03,footRadius:.02});
   const estimate=estimator.update({dt:.02,accelerationWorld:[0,0,0],contacts:[true],footPositionsRelativeWorld:[[0,0,-.48]],footVelocitiesRelativeWorld:[[0,0,0]],footHeights:[0]});
   const swing=new SwingTrajectoryPlanner({eventTimes:[1,1.2],contacts:[[true],[false],[true]],liftOffHeights:[[0,0,0]],touchDownHeights:[[0,0,0]]},{liftOffVelocity:0,touchDownVelocity:0,swingHeight:.1,swingTimeScale:.2});
   const plan=optimizeDial([[0],[0],[0]],{samples:2,horizon:4,nodes:3,iterations:2,initialIterations:3,temperature:.2,horizonFactor:.9,trajectoryFactor:.5,sigma:.35},()=>.3,actions=>-actions.reduce((s,a)=>s+(a[0]-.3)**2,0),true);
   return {force:wbc.forces[2],violation:wbc.maxViolation,height:estimate.position[2],swing:swing.sample(0,1.1).position,passes:plan.passes};
 });
 assert.ok(Math.abs(result.force-9)<1e-5); assert.ok(result.violation<1e-6); assert.ok(result.height>0.4); assert.ok(Math.abs(result.swing-.1)<1e-8); assert.equal(result.passes,3);
 console.log('Browser WBC QP, contact estimator, swing trajectory and DIAL diffusion passed.');
} finally {await browser.close();}

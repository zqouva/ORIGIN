/**
 * Contact-aided linear Kalman filter adapted from legged_control's
 * legged_estimation/src/LinearKalmanFilter.cpp (BSD-3-Clause). Kinematics,
 * contact sensing and world-frame acceleration must be supplied by the caller;
 * ROS odometry/TF correction and Pinocchio are not provided here.
 */
type Mat = number[][];
const zeros = (r:number,c:number): Mat => Array.from({length:r},()=>Array(c).fill(0) as number[]);
const identity = (n:number): Mat => Array.from({length:n},(_,i)=>Array.from({length:n},(_,j)=>Number(i===j)));
const transpose = (a:Mat): Mat => a[0].map((_,j)=>a.map(row=>row[j]));
const mul = (a:Mat,b:Mat): Mat => a.map(row=>b[0].map((_,j)=>row.reduce((sum,x,k)=>sum+x*b[k][j],0)));
const matvec = (a:Mat,x:number[]): number[] => a.map(row=>row.reduce((sum,v,i)=>sum+v*x[i],0));

// S is a symmetric positive-definite innovation covariance. Fail closed if not.
function cholesky(a: Mat): Mat {
  const n=a.length, l=zeros(n,n);
  for(let i=0;i<n;i++) for(let j=0;j<=i;j++) {
    let v=a[i][j]; for(let k=0;k<j;k++) v-=l[i][k]*l[j][k];
    if(i===j) { if(!(v>1e-14)) throw new Error('Estimator innovation covariance is not positive definite.'); l[i][j]=Math.sqrt(v); }
    else l[i][j]=v/l[j][j];
  }
  return l;
}
function solve(l:Mat,b:number[]):number[] {
  const n=b.length, y=Array(n).fill(0) as number[], x=Array(n).fill(0) as number[];
  for(let i=0;i<n;i++) { let s=b[i]; for(let k=0;k<i;k++) s-=l[i][k]*y[k]; y[i]=s/l[i][i]; }
  for(let i=n-1;i>=0;i--) { let s=y[i]; for(let k=i+1;k<n;k++) s-=l[k][i]*x[k]; x[i]=s/l[i][i]; }
  return x;
}
export interface ContactEstimatorNoise {
  imuPosition: number; imuVelocity: number; footProcess: number;
  footPosition: number; footVelocity: number; footHeight: number; footRadius: number;
}
export interface ContactObservation {
  dt: number; accelerationWorld: number[]; contacts: boolean[];
  footPositionsRelativeWorld: number[][]; footVelocitiesRelativeWorld: number[][]; footHeights: number[];
}
export interface ContactEstimate { position:number[]; velocity:number[]; footPositions:number[][]; covariance:Mat }

export class ContactKalmanEstimator {
  private x:number[]; private p:Mat; private readonly c:Mat;
  constructor(readonly feet:number, readonly noise:ContactEstimatorNoise) {
    if(!Number.isInteger(feet) || feet<1 || feet>12 || !Object.values(noise).every(Number.isFinite) || [noise.imuPosition,noise.imuVelocity,noise.footProcess,noise.footPosition,noise.footVelocity,noise.footHeight].some(v=>v<=0) || noise.footRadius<0) throw new Error('Invalid contact estimator settings.');
    const n=6+3*feet, dim=3*feet; this.x=Array(n).fill(0); this.p=identity(n).map(row=>row.map(v=>100*v)); this.c=zeros(7*feet,n);
    for(let foot=0;foot<feet;foot++) for(let axis=0;axis<3;axis++) {
      const k=3*foot+axis; this.c[k][axis]=1; this.c[k][6+k]=-1; this.c[dim+k][3+axis]=1;
    }
    for(let foot=0;foot<feet;foot++) this.c[2*dim+foot][6+3*foot+2]=1;
  }
  update(o:ContactObservation):ContactEstimate {
    const nf=this.feet, dim=3*nf, n=6+dim, m=7*nf;
    if(!Number.isFinite(o.dt) || o.dt<=0 || o.dt>1 || o.accelerationWorld.length!==3 || !o.accelerationWorld.every(Number.isFinite) || o.contacts.length!==nf || o.contacts.some(v=>typeof v!=='boolean') || o.footHeights.length!==nf || !o.footHeights.every(Number.isFinite) || [o.footPositionsRelativeWorld,o.footVelocitiesRelativeWorld].some(rows=>rows.length!==nf || rows.some(row=>row.length!==3 || !row.every(Number.isFinite)))) throw new Error('Invalid contact estimator observation.');
    const a=identity(n), q=Array(n).fill(0) as number[], r=Array(m).fill(0) as number[], y=Array(m).fill(0) as number[];
    for(let axis=0;axis<3;axis++) { a[axis][3+axis]=o.dt; q[axis]=o.dt/20*this.noise.imuPosition; q[3+axis]=o.dt*9.81/20*this.noise.imuVelocity; }
    for(let foot=0;foot<nf;foot++) {
      const factor=o.contacts[foot]?1:100;
      for(let axis=0;axis<3;axis++) {
        const k=3*foot+axis; q[6+k]=o.dt*this.noise.footProcess*factor;
        r[k]=this.noise.footPosition*factor; r[dim+k]=this.noise.footVelocity*factor;
        y[k]=-o.footPositionsRelativeWorld[foot][axis]+(axis===2?this.noise.footRadius:0);
        y[dim+k]=-o.footVelocitiesRelativeWorld[foot][axis];
      }
      r[2*dim+foot]=this.noise.footHeight*factor; y[2*dim+foot]=o.footHeights[foot];
    }
    const xp=matvec(a,this.x);
    for(let axis=0;axis<3;axis++) { xp[axis]+=.5*o.dt**2*o.accelerationWorld[axis]; xp[3+axis]+=o.dt*o.accelerationWorld[axis]; }
    const pm=mul(mul(a,this.p),transpose(a)); for(let i=0;i<n;i++) pm[i][i]+=q[i];
    const pc=mul(pm,transpose(this.c)), s=mul(this.c,pc); for(let i=0;i<m;i++) s[i][i]+=r[i];
    const l=cholesky(s), innovation=matvec(this.c,xp).map((v,i)=>y[i]-v);
    // Solving S * k_i^T = (P C^T)_i^T avoids explicitly inverting S.
    const gain=pc.map(row=>solve(l,row));
    const correction=matvec(gain,innovation), nextX=xp.map((v,i)=>v+correction[i]);
    const kc=mul(gain,this.c), nextP=mul(kc.map((row,i)=>row.map((v,j)=>(i===j?1:0)-v)),pm);
    for(let i=0;i<n;i++) for(let j=0;j<i;j++) nextP[i][j]=nextP[j][i]=(nextP[i][j]+nextP[j][i])/2;
    if(!nextX.every(Number.isFinite) || nextP.some(row=>!row.every(Number.isFinite))) throw new Error('Non-finite contact estimate.');
    this.x=nextX; this.p=nextP;
    return { position:nextX.slice(0,3), velocity:nextX.slice(3,6), footPositions:Array.from({length:nf},(_,i)=>nextX.slice(6+3*i,9+3*i)), covariance:nextP.map(row=>[...row]) };
  }
}

/** MuJoCo (Apache-2.0) browser physics and model derivatives.
 * The generalized coordinates and velocities here are MuJoCo's, not Pinocchio's
 * Euler-coordinate convention. They must be transformed before use by WBC. */
import type { MainModule, MjData, MjModel } from '@mujoco/mujoco';
export type MujocoAsset = { path:string; bytes:Uint8Array };
export type MujocoDynamics = { mass:number[][]; bias:number[]; passive:number[]; velocity:number[]; jacobian:number[][]; jacobianDot:number[][] };
const rows=(flat:ArrayLike<number>,r:number,c:number):number[][]=>Array.from({length:r},(_,i)=>Array.from({length:c},(_,j)=>flat[i*c+j]));

export class MujocoPhysics {
  private disposed=false;
  private constructor(readonly mj:MainModule, readonly model:MjModel, readonly data:MjData) {}
  static create(mj:MainModule, xml:string, assets:MujocoAsset[]=[]):MujocoPhysics {
    if (!xml.trim() || xml.length>5_000_000 || assets.length>500) throw new Error('Invalid MuJoCo model size.');
    const names=new Set<string>(); let total=0;
    for(const a of assets) {
      total+=a.bytes.byteLength;
      if (!a.path || a.path.startsWith('/') || a.path.split(/[\\/]/).includes('..') || names.has(a.path) || total>100_000_000) throw new Error('Invalid MuJoCo asset path or size.');
      names.add(a.path);
    }
    const vfs=new mj.MjVFS(); let model:MjModel | undefined, data:MjData | undefined;
    try {
      for(const asset of assets) vfs.addBuffer(asset.path,asset.bytes);
      model=mj.MjModel.from_xml_string(xml,vfs);
      if(!model || model.nv<1 || model.nv>300 || model.ngeom>2000) throw new Error('Unsupported MuJoCo model dimensions.');
      data=new mj.MjData(model); mj.mj_forward(model,data);
      return new MujocoPhysics(mj,model,data);
    } catch (e) { data?.delete(); model?.delete(); throw e; } finally { vfs.delete(); }
  }
  private alive():void {if(this.disposed) throw new Error('MuJoCo session is closed.');}
  get isClosed():boolean {return this.disposed;}
  get timestep():number {this.alive();return this.model.opt.timestep;}
  step(controls?:number[], count=1):void {
    this.alive();
    if(!Number.isInteger(count)||count<1||count>1000 || (controls && (controls.length!==this.model.nu || !controls.every(Number.isFinite)))) throw new Error('Invalid MuJoCo controls.');
    if(controls) this.data.ctrl.set(controls);
    for(let i=0;i<count;i++) this.mj.mj_step(this.model,this.data);
  }
  snapshot():number[] {
    this.alive(); const spec=this.mj.mjtState.mjSTATE_INTEGRATION.value, buf=new this.mj.DoubleBuffer(this.mj.mj_stateSize(this.model,spec));
    try {this.mj.mj_getState(this.model,this.data,buf,spec);return Array.from(buf.GetView() as Float64Array);} finally {buf.delete();}
  }
  restore(state:number[]):void {
    this.alive();const spec=this.mj.mjtState.mjSTATE_INTEGRATION.value;
    if(state.length!==this.mj.mj_stateSize(this.model,spec)||!state.every(Number.isFinite)) throw new Error('Invalid MuJoCo snapshot.');
    this.mj.mj_setState(this.model,this.data,state,spec);this.mj.mj_forward(this.model,this.data);
  }
  reset():void {this.alive();this.mj.mj_resetData(this.model,this.data);this.mj.mj_forward(this.model,this.data);}
  /** MuJoCo M(q), qfrc_bias, qfrc_passive and exact point Jacobian/Jdot.
   * Bias excludes passive forces. Contact forces are not included in bias. */
  dynamics(siteNames:string[]):MujocoDynamics {
    this.alive();if(siteNames.length>32) throw new Error('Too many MuJoCo sites.');
    const {mj,model,data}=this,n=model.nv; mj.mj_forward(model,data);
    const massBuf=new mj.DoubleBuffer(n*n), jacBuf=new mj.DoubleBuffer(3*n), rotBuf=new mj.DoubleBuffer(3*n);
    try {
      mj.mj_fullM(model,data,massBuf);const mass=rows(massBuf.GetView(),n,n), jacobian:number[][]=[],jacobianDot:number[][]=[];
      for(const name of siteNames) {
        const id=mj.mj_name2id(model,mj.mjtObj.mjOBJ_SITE.value,name);
        if(id<0) throw new Error(`MuJoCo site not found: ${name}`);
        mj.mj_jacSite(model,data,jacBuf,rotBuf,id);jacobian.push(...rows(jacBuf.GetView(),3,n));
        const point=Array.from((data.site_xpos as Float64Array).slice(id*3,id*3+3));
        mj.mj_jacDot(model,data,jacBuf,rotBuf,point,model.site_bodyid[id]);jacobianDot.push(...rows(jacBuf.GetView(),3,n));
      }
      return {mass,bias:Array.from(data.qfrc_bias as Float64Array),passive:Array.from(data.qfrc_passive as Float64Array),velocity:Array.from(data.qvel as Float64Array),jacobian,jacobianDot};
    } finally {massBuf.delete();jacBuf.delete();rotBuf.delete();}
  }
  close():void {if(!this.disposed){this.disposed=true;this.data.delete();this.model.delete();}}
}

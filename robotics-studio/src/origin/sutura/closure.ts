/** Boundary refinement. States can be merged only if no permitted input word tells them apart. */
export type Machine={ read:number[]; actions: number[][] }
function label<T>(values:T[]){
  const names=new Map<T,number>()
  return values.map(v=>{if(!names.has(v)) names.set(v,names.size);return names.get(v)!})
}
// Count unordered colliding pairs in linear time; each action counts separately.
function pairs(values:string[]|number[]){
  let total=0;const counts=new Map<number|string,number>()
  for(const x of values){const c=counts.get(x)??0;total+=c;counts.set(x,c+1)}
  return total
}
export function refine(m:Machine){
  let q=label(m.read)
  const rounds:{states:number;tension:number}[]=[]
  for(;;){
    const before=pairs(q)
    const t=m.actions.reduce((sum,A)=>sum+before-pairs(q.map((b,i)=>b+':'+q[A[i]])),0)
    rounds.push({states:new Set(q).size,tension:t})
    if(t===0)return {core:q,rounds}
    q=label(q.map((b,i)=>[b,...m.actions.map(A=>q[A[i]])].join(':')))
  }
}
export type Action='tap'|'turn'|'cut'|'mix'
export type Read='parity'|'pair'|'one'|'random'
export type Spec={n:number; read:Read; actions:Action[]; seed:number}
export type Row={mask:bigint;word:Action[]}
export const bits=(n:number)=>(1n<<BigInt(n))-1n
export function observation({n,read,seed}:Spec){
  if(read==='one')return 1n
  if(read==='pair')return 3n
  if(read==='parity')return bits(n)
  let x=BigInt(seed)|1n,m=0n
  for(let i=0;i<n;i++) {
    x=(x*1664525n+1013904223n)&4294967295n
    m=(m<<1n)|(x>>31n)
  }
  return m||1n
}
// Component zero = low bit. New cell i reads old cell i+1 on a turn.
export function forward(x:bigint,a:Action,n:number){
  const turn=(x>>1n)|((x&1n)<<BigInt(n-1))
  return a==='tap'?x^1n:a==='cut'?x&~1n:a==='turn'?turn:x^turn
}
// Difference of two executions cancels the common affine offset (e.g. a tap).
export function pullback(m:bigint,a:Action,n:number){
  const back=((m<<1n)&bits(n))|(m>>BigInt(n-1))
  return a==='tap'?m:a==='cut'?m&~1n:a==='turn'?back:m^back
}
export function weight(m:bigint){let k=0;for(;m;m&=m-1n) k++;return k}
class Space {
  pivots=new Map<bigint,bigint>()
  reduce(m:bigint){
    while(m){const row=this.pivots.get(m & -m);if(row===undefined)break;m^=row}
    return m
  }
  add(m:bigint){const r=this.reduce(m);if(!r)return false;this.pivots.set(r&-r,r);return true}
}
/** Expand only independent tests. The stored rows are actual experiments, not reduced combinations. */
export function closeRing(spec:Spec){
  const {n,actions}=spec
  const space=new Space(), initial=observation(spec),basis:Row[]=[{mask:initial,word:[]}]
  let union=initial,tests=1
  space.add(initial)
  for(let index=0;index<basis.length;index++){
    const row=basis[index]
    for(const a of actions){
      const m=pullback(row.mask,a,n);tests++
      if(space.add(m)){basis.push({mask:m,word:[a,...row.word]});union|=m}
    }
  }
  const rank=basis.length,local=weight(union),layers=[0]
  for(const row of basis) layers[row.word.length]=(layers[row.word.length]??0)+1
  // A collision now that can be distinguished tomorrow (if rank > 1).
  let witness:undefined|{x:bigint;y:bigint;word:Action[];a:number;b:number}
  if(basis.length>1){
    const r=basis[1], p=initial&-initial
    const nonparallel=(r.mask&p)? r.mask^initial:r.mask
    const v=nonparallel&-nonparallel
    const y=(initial&v)? v|p : v
    const run=(x:bigint)=>weight(r.word.reduce((z,a)=>forward(z,a,n),x)&initial)%2
    witness={x:0n,y,word:r.word,a:run(0n),b:run(y)}
  }
  return {rank,local,saved:local-rank,basis,tests,layers,witness,initial, states:1n<<BigInt(rank)}
}
/** Independent check: certify lower bound with actual distinguishing words, upper bound by closure. */
export function verifyBasis(spec:Spec,basis:Row[]){
  const c=observation(spec),space=new Space()
  for(const row of basis){
    if(row.word.some(a=>!spec.actions.includes(a)))return false
    const read=row.word.reduceRight((m,a)=>pullback(m,a,spec.n),c)
    if(read!==row.mask || !space.add(read))return false
  }
  return !space.reduce(c) && basis.every(({mask})=>spec.actions.every(a=>!space.reduce(pullback(mask,a,spec.n))))
}
export function ringMachine(spec:Spec):Machine{
  if(spec.n>12) throw new RangeError('Refine directly only on small rings')
  const c=observation(spec), xs=Array.from({length:2**spec.n},(_,i)=>BigInt(i))
  return {read:xs.map(x=>weight(x&c)%2),actions:spec.actions.map(a=>xs.map(x=>Number(forward(x,a,spec.n))))}
}
export function ringProof(spec:Spec,result:ReturnType<typeof closeRing>){
  return {model:'SUTURA/ring-v1',spec,convention:'Cell 0 = least significant bit. Masks in hexadecimal. Read the XOR of the selected cells. Words in execution order.',
    readMask:result.initial.toString(16),memoryBits:result.rank,localBits:result.local,
    basis:result.basis.map(({mask,word})=>({mask:mask.toString(16),word}))}
}

/*!
 * liquid-glass-gl — WebGL2 optical Liquid Glass & spring-physics UI bar.
 * Dual-depth Snell refraction (n=1.46/1.49), 7-tap cone RGB dispersion, Schlick Fresnel rims.
 * @license MIT
 */

export function createLiquidGlass(nav, opts = {}) {
  const doc = document,
    win = window;
  const { abs, exp, max, min, round, hypot, sign } = Math;
  const clamp = (v, a = 0, b = 1) => min(b, max(a, v));
  const mix = (a, b, t) => a + (b - a) * t;
  const damp = (v, vel, target, w, z, dt) => {
    vel += ((target - v) * w * w - 2 * w * z * vel) * dt;
    return [v + vel * dt, vel];
  };

  const actionEl = opts.actionButton || null;
  const items = opts.tabs
    ? [...opts.tabs]
    : [...nav.children].filter((el) => el !== actionEl && el.matches('button,a,[role="tab"]'));
  const count = items.length;
  if (!count) throw new Error('createLiquidGlass requires at least one child tab element');

  // Calibrated design coordinate system (186-unit resting plate height)
  const hasAction = !!actionEl,
    textMode = !!opts.textLabels;
  const customPitch = typeof opts.pitch === 'number' && Number.isFinite(opts.pitch) && opts.pitch > 0;
  const pitch = customPitch ? opts.pitch : textMode ? 464 : 212;
  const preset4 = hasAction && count === 4 && !textMode && !customPitch;
  const barHalfW = preset4 ? 471 : (count * pitch + (textMode ? 76 : 94)) * 0.5;
  const W = preset4 ? 1316 : round(barHalfW * 2 + 124 + (hasAction ? 250 : 0)),
    H = 254,
    barCY = 126;
  const barCX = hasAction ? (preset4 ? 557 : round(barHalfW + 86)) : W * 0.5;
  const actionCX = hasAction ? (preset4 ? 1157 : round(barCX + barHalfW + 129)) : 0;
  const restW = textMode ? pitch + 24 : min(282, round(pitch * 1.33));
  const slotW = textMode ? pitch : 96,
    slotH = textMode ? 128 : 96,
    totalSlots = count * 2 + (hasAction ? 1 : 0);

  const centers = items.map((_, i) => barCX + (i - (count - 1) * 0.5) * pitch);
  const minX = centers[0] - 15,
    maxX = centers[count - 1] + (hasAction ? 23 : 15);
  const expandX = (i) =>
    i === 0 ? minX : i === count - 1 ? maxX : barCX + (i - (count - 1) * 0.5) * (pitch + 10);
  const nearest = (u) => clamp(round((u - centers[0]) / pitch), 0, count - 1);
  const inTabBand = (u, y) =>
    hypot(u - clamp(u, centers[0] - 60, centers[count - 1] + 60), y - barCY) < 106;
  const rubber = (px) => {
    const k = clamp(px, minX, maxX),
      o = px - k;
    return k + sign(o) * 32 * (1 - exp(-abs(o) * 0.009));
  };

  const DEFAULT_ACCENT = [47 / 255, 95 / 255, 238 / 255];
  const state = Object.assign(
    {
      refraction: 1,
      dispersion: 1,
      rim: 1,
      elasticity: 1,
      speed: 1,
      mode: 'dark',
      scrollY: 0,
      scrollWrap: true,
      transparent: false,
      dprCap: 2.25,
      hold: false,
      outline: false,
      fixedSize: null,
      syncRect: false,
      hoverSlide: false,
      source: null,
      atlas: null,
      onSelect: null,
      onAction: null,
      onUnsupported: null,
      accent: DEFAULT_ACCENT.slice(),
      font: '500 56px -apple-system, BlinkMacSystemFont, "Inter", sans-serif',
    },
    opts,
  );

  const ATTRS = ['draggable', 'tabindex', 'aria-current', 'aria-selected'];
  const allEls = actionEl ? [...items, actionEl] : items;
  const prevNavCss = nav.style.cssText;
  const prevSnap = allEls.map((el) => ({
    css: el.style.cssText,
    attrs: ATTRS.map((a) => (el.hasAttribute(a) ? el.getAttribute(a) : null)),
  }));
  const pos = getComputedStyle(nav).position;
  nav.style.cssText +=
    `;position:${pos === 'static' ? 'relative' : pos};touch-action:${state.transparent ? 'pan-y' : 'none'}` +
    `;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;-webkit-tap-highlight-color:transparent`;

  const canvas = doc.createElement('canvas');
  canvas.setAttribute('aria-hidden', 'true');
  canvas.style.cssText =
    'position:absolute;inset:0;width:100%;height:100%;display:block;' +
    'pointer-events:none;border-radius:inherit;opacity:0;transition:opacity .12s';
  nav.prepend(canvas);

  const placeHit = (el, left, w) => {
    el.draggable = false;
    el.style.cssText +=
      `;position:absolute;top:10%;height:80%;width:${(w / W) * 100}%;left:${(left / W) * 100}%` +
      `;background:none;border:0;padding:0;margin:0;cursor:pointer;display:grid;place-items:center` +
      `;color:rgba(255,255,255,.9);-webkit-touch-callout:none;-webkit-tap-highlight-color:transparent`;
  };
  items.forEach((el, i) => placeHit(el, centers[i] - pitch * 0.5, pitch));
  if (actionEl) placeHit(actionEl, actionCX - 93, 186);

  // Two-pass calibrated WebGL2 optical shaders
  const VS = `#version 300 es
void main(){vec2 v=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(v*2.-1.,0.,1.);}`;
  const COMMON = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform sampler2D uScene,uGlyphs,uPlate;
uniform vec4 uBar,uPose,uFx,uEnv,uGeom,uCrop,uAccent,uAct;
uniform vec2 uSize,uDim,uSlot;
out vec4 color;
float lum(vec3 x){return dot(x,vec3(.213,.715,.072));}
float gauss(float x){return exp(-x*x);}
vec2 px(){return vec2(gl_FragCoord.x,uSize.y-gl_FragCoord.y)*uDim/uSize;}
float aa(){return max(.48,.62*uDim.x/uSize.x);}
float inside(float d){return 1.-smoothstep(-aa(),aa(),d);}
float capsule(vec2 q,vec2 b){return length(vec2(max(abs(q.x)-b.x+b.y,0.),q.y))-b.y;}
float continuous(vec2 q,vec2 b){
  vec2 h=abs(q)/b.y;
  float a=max(0.,h.x-b.x/b.y+1.22)/1.22;
  return(pow(pow(a,2.28)+pow(h.y,2.28),1./2.28)-1.)*b.y;
}
vec2 normalOf(vec2 q,vec2 b){return normalize(vec2(q.x-clamp(q.x,-b.x+b.y,b.x-b.y),q.y)+vec2(0.,.001));}
float flagBit(float i){return mod(floor(uEnv.w/exp2(i)),2.);}
vec3 bg(vec2 p,float lv){
  vec2 uv=uCrop.xy+(p/uDim)*uCrop.zw;
  uv.y+=uEnv.x/max(1.,uEnv.z);
  uv=flagBit(2.)>.5?vec2(uv.x,fract(uv.y)):clamp(uv,vec2(.001),vec2(.999));
  return textureLod(uScene,uv,lv).rgb;
}
float tabIdx(vec2 p){
  float hs=(uGeom.w-1.)*.5;
  return clamp(floor(((p.x-uGeom.x-uBar.y)/uBar.x)/uGeom.z+hs+.5),0.,uGeom.w-1.);
}
float glyph(vec2 p,float i,float z){
  vec2 hs=uSlot*.5,xy=p/z+hs;
  if(any(greaterThan(abs(xy-hs),hs-vec2(2.))))return 0.;
  return textureLod(uGlyphs,(xy+vec2(i*uSlot.x,0.))/vec2(uAct.w*uSlot.x,uSlot.y),0.).r;
}
float icon(vec2 p,float on){
  float i=tabIdx(p),hs=(uGeom.w-1.)*.5;
  vec2 loc=vec2(p.x-(uGeom.x+uBar.y+(i-hs)*uGeom.z*uBar.x),p.y-126.);
  return glyph(loc,on>.5?uGeom.w+i:i,uBar.x*(1.+on*uFx.x*.144));
}`;

  const BASE_FS = `
void main(){
  vec2 p=px(),q=p-vec2(uGeom.x+uBar.y,126.),bounds=vec2(uGeom.y,93.)*uBar.x;
  vec3 base=bg(p,0.);
  float l=clamp(uBar.z,0.,1.05),d=continuous(q,bounds)+.62*l*abs(q.y/93.);
  vec2 n=normalOf(q,bounds);
  bool isOrb=false;
  if(uAct.z>.5){
    vec2 cc=p-vec2(uAct.x,126.);
    float dc=length(cc)-(93.+24.*uAct.y);
    if(dc<d){q=cc;d=dc;n=normalize(cc+vec2(0.,.001));l=uAct.y;isOrb=true;}
  }
  float dir=abs(n.y),light=uBar.w;
  float sh=(.36+.05*l)*exp(-max(0.,d)*.95)+(.027+.02*l)*exp(-max(0.,d-2.*n.y)*.09);
  vec3 result=base*(1.-sh*(.73+.27*n.y));
  if(d<1.5){
    float depth=max(0.,-d),bevel=max(0.,1.-depth/31.);
    vec3 N=normalize(vec3(n*bevel,sqrt(max(.002,1.-bevel*bevel))));
    vec3 T=refract(vec3(0.,0.,-1.),N,1./1.46);
    vec2 uv=p+T.xy*(-35./T.z)*uFx.y;
    vec3 sharp=bg(uv,1.3),broad=bg(uv,5.85),ambient=mix(bg(uv,3.18),broad,.67);
    vec3 mat=mix(vec3(.102+.05*l),vec3(.88+.06*l),light);
    vec3 s=mix(mat,ambient,.47)+.125*(sharp-ambient);
    s=mix(s,mat,.17*smoothstep(.2,.6,abs(light-lum(broad))));
    float edge=(.202+.055*l)*exp(-.46*depth)+.028*exp(-.096*depth),core=gauss((depth-.61)/.94);
    s+=uFx.w*(core*(.064+.044*l)+edge)*(.11+.89*pow(dir,3.))*(1.-.51*light);
    s+=uFx.w*(ambient-.05)*gauss(depth/9.)*.14;
    if(isOrb){
      float g=glyph(p-vec2(uAct.x,126.),uAct.w-1.,1.+.23*uAct.y);
      s=mix(s,mix(vec3(.985),vec3(.065),light),g);
    }
    result=mix(result,s,inside(d));
  }
  color=vec4(result,1.);
}`;

  const LENS_FS = `
vec3 samplePlate(vec2 p){return textureLod(uPlate,vec2(p.x/uDim.x,1.-p.y/uDim.y),0.).rgb;}
vec3 sampleCone(vec2 p,vec2 t,vec2 n,float b){
  vec2 u=b*t,v=b*.42*n;
  return samplePlate(p)*.30
    +(samplePlate(p+u+v)+samplePlate(p-u-v))*.195
    +(samplePlate(p-u*1.97+v)+samplePlate(p+u*1.97-v))*.11
    +(samplePlate(p-u*3.31)+samplePlate(p+u*3.31))*.045;
}
float iconSoft(vec2 p,vec2 u,float sp){
  vec2 v=vec2(-u.y,u.x);
  return .38*icon(p,1.)+.155*(icon(p+u*sp,1.)+icon(p-u*sp,1.)+icon(p+v*sp,1.)+icon(p-v*sp,1.));
}
void main(){
  vec2 p=px(),q=p-uPose.xy,b=uPose.zw,bp=p-vec2(uGeom.x+uBar.y,126.);
  float lift=uFx.x,light=uBar.w,trans=flagBit(1.);
  float d=mix(continuous(q,b),capsule(q,b),smoothstep(0.,.82,lift));
  float dp=continuous(bp,vec2(uGeom.y,93.)*uBar.x)+.62*clamp(uBar.z,0.,1.05)*abs(bp.y/93.);
  float dc=uAct.z>.5?length(p-vec2(uAct.x,126.))-(93.+24.*uAct.y):900.,outA=1.,solid=1.;
  if(trans>.5){
    float dm=min(min(dp,dc),d);
    if(dm>28.){color=vec4(0.);return;}
    solid=max(max(inside(dp),inside(dc)),inside(d));
    float shA=(.36+.05*lift)*exp(-max(0.,dm)*.62)+.06*exp(-max(0.,dm-2.)*.11);
    outA=clamp(solid+shA*(1.-solid),0.,1.);
  }
  vec3 base=samplePlate(p);
  vec3 plain=mix(base,mix(vec3(.985),vec3(.065),light),icon(p,0.)*inside(dp));
  vec2 n=normalOf(q,b);
  if(d>1.&&lift>.002)plain*=1.-lift*(.17*exp(-d*.55)+.035*exp(-max(d-n.y*3.,0.)*.10));
  vec3 result=plain;
  if(d<=1.4){
    vec3 well=mix(base*.50,mix(base,vec3(1.),.52),light);
    vec3 ink=uAccent.w>.5?uAccent.rgb:mix(uAccent.rgb+vec3(.006,0.,-.012),vec3(.035,.27,.83),light);
    if(uAccent.w<.5&&light<.5)ink=mix(ink,vec3(.40,.76,1.),smoothstep(.12,.39,lum(base)));
    if(lift<.002){
      result=mix(plain,mix(well,ink,icon(p,1.)),inside(d));
    }else{
      float h=max(-d,0.),a=clamp(1.-h/43.,0.,1.);
      vec3 N=vec3(n*a,sqrt(max(.00001,1.-a*a))),T=refract(vec3(0.,0.,-1.),N,1./1.49);
      float ray=clamp(length(T.xy)/max(.01,-T.z)*1.102,0.,1.);
      float edge=gauss((h-9.)/10.5),ab=uFx.z*lift;
      vec2 plateUV=p+n*(11.85*smoothstep(0.,.247,ray)-29.*exp(-h*.225))*uFx.y*lift;
      vec2 t=vec2(n.y,-n.x);
      vec2 dx=t*ab*(1.5*ray+15.8*smoothstep(0.,4.,h)*(1.-smoothstep(13.,26.,h)))+n*(.82*ray*ab);
      float cone=lift*(.34+1.01*edge+.54*ray);
      vec3 orig=sampleCone(plateUV,t,n,cone);
      vec3 disp=vec3(sampleCone(plateUV+dx,t,n,cone*1.45).r,orig.g,sampleCone(plateUV-dx,t,n,cone*1.45).b);
      float ct=smoothstep(.04,.55,max(max(disp.r,disp.b),orig.g)-min(min(disp.r,disp.b),orig.g));
      vec3 glass=mix(orig,disp,clamp(.31+.25*ct,0.,.63));
      glass=mix(glass,vec3(lum(glass)),ct*.18)*(1.-.15*edge*ct);
      glass=mix(well,glass+vec3(.012+.006*light),smoothstep(.04,.83,lift));
      float rim=gauss((h-1.)/1.1),vert=pow(abs(n.y),3.),f=.04+.96*pow(1.-N.z,5.);
      float str=uFx.w*lift*(.83+.30*clamp(lum(base)*3.,0.,1.));
      glass+=str*(.015*gauss((h-4.)/3.)-.014*gauss((h-12.)/11.));
      glass+=str*ab*vec3(max(n.x*n.y,0.),.18,max(-n.x*n.y,0.))*.046*edge;
      glass+=str*vert*(.19*rim+.10*f+.035*exp(-h*.16))
        *(vec3(.92,1.02,1.04)+.13*vec3(-n.x,n.x,-n.y)*ab)*(1.-.48*light);
      vec2 nearUV=p-n*uFx.y*lift*ray*(36.-5.*ray);
      nearUV.y-=(p.y-126.)*.43*(1.-vert)*ray*uFx.y*lift;
      float blur=.59+lift*(.71+3.50*ray),mask=iconSoft(nearUV,n,blur);
      vec2 sp=t*(.42+3.3*ray)*ab;
      vec3 cov=vec3(iconSoft(nearUV+sp,n,blur),mask,iconSoft(nearUV-sp,n,blur));
      glass=mix(glass,ink,mix(vec3(mask),cov,.60))*(1.-lift*rim*(.61-.46*vert));
      result=mix(plain,glass,inside(d));
    }
  }
  if(flagBit(3.)>.5){
    if(abs(dp)<1.||abs(dc)<1.)result=mix(result,vec3(.15,1.,.88),.81);
    if(abs(d)<1.||length(q)<3.)result=vec3(1.,.51,.04);
  }
  color=trans>.5?vec4(mix(vec3(0.),result,solid)*outA,outA):vec4(result,1.);
}`;

  function buildGlyphAtlas(limit = 16384) {
    if (state.atlas) return state.atlas;
    let ss = textMode ? 2 : 1;
    while (ss > 0.5 && totalSlots * slotW * ss > limit) ss *= 0.5;
    const scale = min(ss, limit / max(1, totalSlots * slotW)),
      c = doc.createElement('canvas');
    c.width = max(1, min(limit, round(totalSlots * slotW * scale)));
    c.height = max(1, round(slotH * scale));
    const ctx = c.getContext('2d');
    ctx.scale(c.width / (totalSlots * slotW), c.height / slotH);
    ctx.fillStyle = '#000';
    ctx.fillRect(0, 0, totalSlots * slotW, slotH);
    ctx.lineCap = ctx.lineJoin = 'round';
    const drawSlot = (el, idx, active) => {
      ctx.save();
      ctx.translate(idx * slotW + slotW * 0.5, slotH * 0.5);
      const svg =
        !textMode &&
        ((active && el.querySelector('svg[data-active-icon]')) ||
          el.querySelector('svg:not([data-active-icon])') ||
          el.querySelector('svg'));
      if (svg) {
        const vb = (svg.getAttribute('viewBox') || '0 0 24 24').split(/[\s,]+/).map(Number),
          s = 58 / max(vb[2] || 24, vb[3] || 24);
        ctx.scale(s, s);
        ctx.translate(-(vb[0] + (vb[2] || 24) * 0.5), -(vb[1] + (vb[3] || 24) * 0.5));
        for (const n of svg.querySelectorAll('path,circle,rect,line,polyline,polygon')) {
          const g = (a) => n.getAttribute(a),
            t = n.localName,
            p = new Path2D(t === 'path' ? g('d') || '' : undefined);
          if (t === 'circle') p.arc(+g('cx'), +g('cy'), +g('r'), 0, 6.2832);
          else if (t === 'rect')
            p.roundRect(+g('x') || 0, +g('y') || 0, +g('width'), +g('height'), +g('rx') || 0);
          else if (t === 'line') {
            p.moveTo(+g('x1'), +g('y1'));
            p.lineTo(+g('x2'), +g('y2'));
          } else if (t === 'polyline' || t === 'polygon') {
            const pts = (g('points') || '')
              .trim()
              .split(/[\s,]+/)
              .map(Number);
            for (let k = 0; k < pts.length - 1; k += 2)
              k ? p.lineTo(pts[k], pts[k + 1]) : p.moveTo(pts[k], pts[k + 1]);
            if (t === 'polygon') p.closePath();
          }
          const fill = g('fill'),
            stroke = g('stroke');
          const hasFill =
            (fill && fill !== 'none') ||
            (!fill && svg.getAttribute('fill') && svg.getAttribute('fill') !== 'none');
          ctx.fillStyle = ctx.strokeStyle = n.hasAttribute('data-cut') ? '#000' : '#fff';
          if (hasFill) ctx.fill(p);
          if (stroke !== 'none' && (!hasFill || stroke)) {
            ctx.lineWidth = parseFloat(g('stroke-width') || svg.getAttribute('stroke-width') || '2');
            ctx.stroke(p);
          }
        }
      } else {
        ctx.fillStyle = '#fff';
        ctx.font = textMode ? state.font : '600 32px system-ui';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText((el.textContent || '').trim(), 0, 2);
      }
      ctx.restore();
    };
    items.forEach((el, i) => {
      drawSlot(el, i, false);
      drawSlot(el, count + i, true);
    });
    if (actionEl) drawSlot(actionEl, count * 2, false);
    return c;
  }

  let gl,
    progs = [],
    texScene,
    texGlyphs,
    texPlate,
    fbo,
    parallelExt;
  let ready = false,
    supported = true,
    destroyed = false,
    inView = true,
    visible = !doc.hidden;
  let curW = 0,
    curH = 0,
    srcW = W,
    srcH = 2048,
    srcVersion = 0,
    plateKey = '',
    maxTex = 16384;
  let videoHandle = 0,
    videoEl = null,
    videoFallbackFn = null,
    pendingImg = null,
    pendingImgFn = null;
  let srcToken = 0,
    observedSource = null,
    suppressClickUntil = 0;
  const stats = { frames: 0, pass1Runs: 0, pass1Skips: 0, restFastFrames: 0, bootMs: 0 };

  const tapPath = [
    0, 0, 282, 162,       0.017, 0.11, 294, 170,  0.034, 0.21, 306, 180,
    0.067, 0.308, 316, 186, 0.083, 0.415, 326, 189, 0.1, 0.505, 336, 191,
    0.117, 0.59, 346, 194,  0.15, 0.717, 360, 192,  0.183, 0.815, 362, 193,
    0.2, 0.892, 354, 190,   0.234, 0.945, 336, 186, 0.267, 0.976, 319, 181,
    0.3, 1.01, 299, 172,    0.366, 1.034, 268, 174, 0.433, 1.04, 266, 174,
    0.535, 1.01, 278, 165,  0.65, 1, 282, 162,
  ];
  const sampleTap = (t) => {
    let i = 4;
    while (i < tapPath.length - 4 && tapPath[i] < t) i += 4;
    const v = clamp((t - tapPath[i - 4]) / (tapPath[i] - tapPath[i - 4]));
    return { w: mix(tapPath[i - 2], tapPath[i + 2], v), h: mix(tapPath[i - 1], tapPath[i + 3], v) };
  };

  let selected = max(
    0,
    items.findIndex(
      (e) => e.getAttribute('aria-current') === 'page' || e.getAttribute('aria-selected') === 'true',
    ),
  );
  let x = centers[selected],
    vx = 0,
    goal = x,
    press = 0,
    dp = 0,
    elastic = 0,
    de = 0,
    distort = 0,
    vd = 0;
  let amountTap = 0,
    velTap = 0,
    tilt = 0,
    velTilt = 0,
    glide = -1,
    clock = 0,
    commit = null;
  let actPress = 0,
    actVel = 0,
    actHeld = false,
    scrollSpeed = 0,
    pointer = null,
    hoverIdx = -1,
    raf = 0,
    last = 0,
    overridePose = null;
  const reduced = win.matchMedia('(prefers-reduced-motion: reduce)');

  const wake = () => {
    if (!raf && ready && !destroyed && inView && visible) raf = requestAnimationFrame(tick);
  };
  const bindTex = (u, t) => {
    gl.activeTexture(gl.TEXTURE0 + u);
    gl.bindTexture(gl.TEXTURE_2D, t);
  };
  const setDomColors = (col) =>
    allEls.forEach((e) => {
      e.style.color = col;
    });
  const uploadGlyphs = (img) => {
    if (!gl || !texGlyphs) return;
    bindTex(1, texGlyphs);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, gl.RED, gl.UNSIGNED_BYTE, img);
    plateKey = '';
  };
  const mkTex = (u, mips) => {
    const t = gl.createTexture();
    bindTex(u, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, mips ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, mips ? gl.REPEAT : gl.CLAMP_TO_EDGE);
    return t;
  };
  const mkProg = (fs) => {
    const p = gl.createProgram(),
      sh = (ty, s) => {
        const k = gl.createShader(ty);
        gl.shaderSource(k, s);
        gl.compileShader(k);
        return k;
      };
    const v = sh(gl.VERTEX_SHADER, VS),
      f = sh(gl.FRAGMENT_SHADER, COMMON + fs);
    gl.attachShader(p, v);
    gl.attachShader(p, f);
    gl.linkProgram(p);
    return { prog: p, v, f, u: null };
  };
  const detachMedia = () => {
    if (pendingImg && pendingImgFn) pendingImg.removeEventListener('load', pendingImgFn);
    if (videoEl) {
      if (videoHandle && videoEl.cancelVideoFrameCallback) videoEl.cancelVideoFrameCallback(videoHandle);
      if (videoFallbackFn) videoEl.removeEventListener('timeupdate', videoFallbackFn);
    }
    pendingImg = pendingImgFn = videoEl = videoFallbackFn = null;
    videoHandle = 0;
  };
  const observeSource = (el) => {
    if (observedSource === el) return;
    if (observedSource)
      try {
        ro.unobserve(observedSource);
      } catch {}
    observedSource = null;
    if (el instanceof Element)
      try {
        ro.observe(el);
        observedSource = el;
      } catch {}
  };
  const seedPlaceholder = () => {
    if (!gl || !texScene) return;
    srcW = W;
    srcH = H;
    bindTex(0, texScene);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA,
      1,
      1,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      new Uint8Array([13, 13, 16, 255]),
    );
    gl.generateMipmap(gl.TEXTURE_2D);
    srcVersion++;
    plateKey = '';
  };

  function resizeCanvas() {
    if (!gl || !texPlate) return;
    const r = nav.getBoundingClientRect(),
      dpr = min(win.devicePixelRatio || 1, state.dprCap);
    const [w, h] = state.fixedSize || [clamp(round((r.width || 440) * dpr), 256, W * 2), 0],
      hh = h || max(64, round((w * H) / W));
    if (w === curW && hh === curH) return;
    curW = w;
    curH = hh;
    canvas.width = w;
    canvas.height = hh;
    bindTex(2, texPlate);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, hh, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.viewport(0, 0, w, hh);
    plateKey = '';
  }

  function uploadSource(el, attachVid = false) {
    if (!gl || !texScene) return;
    if (attachVid) detachMedia();
    else if (pendingImg && pendingImgFn) {
      pendingImg.removeEventListener('load', pendingImgFn);
      pendingImg = pendingImgFn = null;
    }
    const token = ++srcToken;
    if (!el) return seedPlaceholder();
    const isVid = el.tagName === 'VIDEO';
    if (attachVid && isVid) {
      videoEl = el;
      const step = () => {
        if (destroyed || videoEl !== el) return;
        if (inView && visible && ready) {
          uploadSource(el);
          wake();
        }
        if (el.requestVideoFrameCallback) videoHandle = el.requestVideoFrameCallback(step);
      };
      if (el.requestVideoFrameCallback) videoHandle = el.requestVideoFrameCallback(step);
      else {
        videoFallbackFn = step;
        el.addEventListener('timeupdate', step);
      }
    }
    if (isVid && el.readyState < 2) return;
    if (el.tagName === 'IMG' && (!el.complete || !el.naturalWidth)) {
      seedPlaceholder();
      pendingImg = el;
      pendingImgFn = () => {
        if (!destroyed && token === srcToken && state.source === el) {
          uploadSource(el);
          wake();
        }
      };
      return el.addEventListener('load', pendingImgFn, { once: true });
    }
    srcW = isVid ? el.videoWidth : el.naturalWidth || el.width || W;
    srcH = isVid ? el.videoHeight : el.naturalHeight || el.height || H;
    if (!srcW || !srcH) return;
    try {
      bindTex(0, texScene);
      gl.texParameteri(
        gl.TEXTURE_2D,
        gl.TEXTURE_WRAP_T,
        state.scrollWrap && !isVid ? gl.REPEAT : gl.CLAMP_TO_EDGE,
      );
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, el);
      gl.generateMipmap(gl.TEXTURE_2D);
      srcVersion++;
      plateKey = '';
    } catch (err) {
      state.onUnsupported?.(err);
    }
  }

  const failGL = (err) => {
    ready = supported = false;
    canvas.style.opacity = '0';
    setDomColors('rgba(255,255,255,.9)');
    state.onUnsupported?.(err);
  };

  function initGL() {
    const t0 = performance.now();
    curW = curH = 0;
    plateKey = '';
    gl = canvas.getContext('webgl2', {
      alpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      premultipliedAlpha: true,
      powerPreference: 'high-performance',
    });
    if (!gl) return failGL(new Error('WebGL2 unavailable'));
    gl.disable(gl.BLEND);
    gl.disable(gl.DITHER);
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    maxTex = gl.getParameter(gl.MAX_TEXTURE_SIZE) || 4096;
    parallelExt = gl.getExtension('KHR_parallel_shader_compile');
    progs = [mkProg(BASE_FS), mkProg(LENS_FS)];

    const finishInit = () => {
      if (destroyed || !gl || gl.isContextLost()) return;
      if (
        parallelExt &&
        progs.some((p) => !gl.getProgramParameter(p.prog, parallelExt.COMPLETION_STATUS_KHR))
      )
        return void requestAnimationFrame(finishInit);
      for (const item of progs) {
        if (!gl.getProgramParameter(item.prog, gl.LINK_STATUS))
          return failGL(
            new Error(
              gl.getProgramInfoLog(item.prog) || gl.getShaderInfoLog(item.f) || 'Shader link failed',
            ),
          );
        gl.deleteShader(item.v);
        gl.deleteShader(item.f);
        gl.useProgram(item.prog);
        ['uScene', 'uGlyphs', 'uPlate'].forEach((n, i) =>
          gl.uniform1i(gl.getUniformLocation(item.prog, n), i),
        );
        item.u = [
          'uBar',
          'uPose',
          'uFx',
          'uEnv',
          'uGeom',
          'uCrop',
          'uSize',
          'uDim',
          'uAccent',
          'uSlot',
          'uAct',
        ].map((n) => gl.getUniformLocation(item.prog, n));
      }
      texScene = mkTex(0, true);
      texGlyphs = mkTex(1, false);
      uploadGlyphs(buildGlyphAtlas(maxTex));
      texPlate = mkTex(2, false);
      fbo = gl.createFramebuffer();
      resizeCanvas();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texPlate, 0);
      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE)
        return failGL(new Error('Framebuffer incomplete'));
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      observeSource(state.source);
      uploadSource(state.source, true);
      ready = supported = true;
      stats.bootMs = performance.now() - t0;
      setDomColors('transparent');
      canvas.style.opacity = '1';
      render(overridePose || livePose());
      wake();
    };
    finishInit();
  }

  function select(i, fire = true) {
    const prev = selected;
    selected = i;
    items.forEach((e, j) => {
      e.setAttribute('aria-current', j === i ? 'page' : 'false');
      e.setAttribute('aria-selected', j === i ? 'true' : 'false');
      e.tabIndex = j === i ? 0 : -1;
    });
    if (fire && prev !== i) state.onSelect?.(i, items[i]);
  }
  const startGlide = (i) => {
    glide = clock;
    goal = centers[i];
    vx = (goal - x) * 4.268;
  };

  function finish(i = nearest(x), tap = false) {
    goal = centers[i];
    const dist = abs(x - goal);
    if (!ready || (reduced.matches && !state.hold)) {
      select(i);
      commit = null;
      glide = -1;
      x = goal;
      vx = press = dp = elastic = de = distort = vd = 0;
      return wake();
    }
    commit = {
      index: i,
      due: clock + (dist > 132 ? 0.102 : 0.066),
      until: clock + (tap ? 0.097 : 0),
      tap,
    };
    if (tap && dist > 20 && glide < 0 && !state.hold) startGlide(i);
    if (!tap && dist < 18) glide = -1;
    wake();
  }

  function advance(dt) {
    clock += dt;
    if (commit && commit.due <= clock) {
      select(commit.index);
      if (clock >= commit.until) commit = null;
    }
    const dragging = pointer?.kind === 'tab',
      tap = commit && commit.until > clock;
    const hovering = !dragging && !tap && !reduced.matches && state.hoverSlide && hoverIdx >= 0;
    const target = dragging || state.hold || tap ? 1 : hovering ? 0.42 : 0;
    if (!dragging && !commit)
      goal = hovering ? centers[hoverIdx] : state.hold ? expandX(selected) : centers[selected];
    [amountTap, velTap] = damp(amountTap, velTap, tap ? 1 : 0, 39, 0.87, dt);
    [tilt, velTilt] = damp(
      tilt,
      velTilt,
      dragging ? clamp(pointer.dy, -36, 36) * 0.075 : 0,
      36,
      0.86,
      dt,
    );
    if (glide >= 0 && (clock - glide > 0.65 || (dragging && clock - glide > 0.245))) glide = -1;
    [x, vx] =
      glide >= 0
        ? damp(x, vx, goal, 10.14, 0.714, dt)
        : damp(x, vx, goal, dragging ? 52 : 18, dragging ? 0.9 : 0.7, dt);
    [press, dp] = damp(press, dp, target, target ? 30 : 22, target ? 0.79 : 0.82, dt);
    [actPress, actVel] = damp(actPress, actVel, actHeld ? 1 : 0, 28, 0.74, dt);
    [elastic, de] = damp(
      elastic,
      de,
      clamp(51 * clamp((min(abs(vx), 2350) - 185) / 1790) - 1.29 * max(minX - x, x - maxX, 0), -42, 54) *
        (dragging ? 1 : 0.77),
      31,
      0.76,
      dt,
    );
    [distort, vd] = damp(
      distort,
      vd,
      clamp((x - centers[0] + 14) * 0.0086, -1, 5.85) * press,
      32,
      0.86,
      dt,
    );
    if (abs(scrollSpeed) > 0.02) {
      state.scrollY += scrollSpeed * dt;
      scrollSpeed *= exp(-6.4 * dt);
    }
    if (state.scrollWrap && srcH > 0) state.scrollY = ((state.scrollY % srcH) + srcH) % srcH;
  }

  function livePose() {
    const z = clamp(press, 0, 1.06),
      strain = elastic * state.elasticity,
      extra = amountTap * min(1, abs(vx) / 1180);
    const out = {
      x,
      y: barCY + tilt * z + 8 * z * amountTap,
      w: restW + z * (66 + strain) + 12 * extra * state.elasticity,
      h: 162 + z * (56 - 0.89 * strain) - 9 * extra,
      z,
      g: 1 + 0.0475 * z * (1 - 0.4 * amountTap) + 0.0035 * z * clamp((x - (barCX - 17)) / 335),
      shift: distort,
      act: clamp(actPress, 0, 1.1),
    };
    if (glide >= 0) {
      const t = clock - glide,
        shape = sampleTap(t),
        amt = clamp((shape.w - 282) / 68),
        bl = pointer?.kind === 'tab' ? 1 - clamp((t - 0.105) / 0.14) : 1;
      out.y = mix(out.y, barCY + 8.4 * amt, bl);
      out.w = mix(out.w, restW + (shape.w - 282) * state.elasticity, bl);
      out.h = mix(out.h, shape.h, bl);
      out.z = mix(out.z, amt, bl);
      out.g = mix(out.g, 1 + 0.025 * amt, bl);
      out.shift *= 1 - bl;
    }
    return out;
  }

  function render(s) {
    if (!ready) return;
    resizeCanvas();
    const light = state.mode === 'light' ? 1 : 0,
      flags = (state.transparent ? 2 : 0) + (state.scrollWrap ? 4 : 0) + (state.outline ? 8 : 0);
    let c0 = 0,
      c1 = 0,
      c2 = W / max(1, srcW),
      c3 = H / max(1, srcH);
    if (state.syncRect && state.source?.getBoundingClientRect) {
      const nb = nav.getBoundingClientRect(),
        sb = state.source.getBoundingClientRect();
      if (sb.width > 0 && sb.height > 0 && srcW > 0 && srcH > 0) {
        const sAsp = srcW / srcH,
          bAsp = sb.width / sb.height,
          rW = sAsp > bAsp ? sb.height * sAsp : sb.width,
          rH = sAsp > bAsp ? sb.height : sb.width / sAsp;
        c0 = (nb.left - (sb.left - (rW - sb.width) * 0.5)) / rW;
        c1 = (nb.top - (sb.top - (rH - sb.height) * 0.5)) / rH;
        c2 = nb.width / rW;
        c3 = nb.height / rH;
      }
    }
    const zc = clamp(s.z),
      ac = state.accent || DEFAULT_ACCENT,
      actVal = s.act ?? clamp(actPress, 0, 1.1);
    const customAc =
      abs(ac[0] - DEFAULT_ACCENT[0]) + abs(ac[1] - DEFAULT_ACCENT[1]) + abs(ac[2] - DEFAULT_ACCENT[2]) >
      0.01
        ? 1
        : 0;
    const key = [
      srcVersion,
      curW,
      curH,
      flags,
      light,
      round(state.scrollY * 4),
      round(s.g * 2e3),
      round(s.shift * 4),
      round(s.z * 500),
      round(actVal * 500),
      round(state.refraction * 100),
      round(state.rim * 100),
      round(c0 * 1e4),
      round(c1 * 1e4),
      round(c2 * 1e4),
      round(c3 * 1e4),
    ].join('|');
    const pass = (i) => {
      const { prog, u } = progs[i];
      gl.useProgram(prog);
      gl.bindFramebuffer(gl.FRAMEBUFFER, i ? null : fbo);
      bindTex(2, i ? texPlate : null);
      gl.uniform4f(u[0], s.g, s.shift, s.z, light);
      gl.uniform4f(u[1], s.x, s.y, s.w * 0.5, s.h * 0.5);
      gl.uniform4f(u[2], zc, state.refraction, state.dispersion, state.rim);
      gl.uniform4f(u[3], state.scrollY, srcW, srcH, flags);
      gl.uniform4f(u[4], barCX, barHalfW, pitch, count);
      gl.uniform4f(u[5], c0, c1, c2, c3);
      gl.uniform2f(u[6], curW, curH);
      gl.uniform2f(u[7], W, H);
      gl.uniform4f(u[8], ac[0], ac[1], ac[2], customAc);
      gl.uniform2f(u[9], slotW, slotH);
      gl.uniform4f(u[10], actionCX, actVal, hasAction ? 1 : 0, totalSlots);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
    if (key !== plateKey) {
      pass(0);
      plateKey = key;
      stats.pass1Runs++;
    } else stats.pass1Skips++;
    pass(1);
    stats.frames++;
    if (zc < 0.002) stats.restFastFrames++;
  }

  function tick(now) {
    raf = 0;
    if (!ready || destroyed) return;
    const delta = clamp((now - (last || now - 8.33)) * 0.001, 0, 0.05) * state.speed;
    last = now;
    if (!overridePose)
      for (let r = delta; r > 1e-7; ) {
        const dt = min(0.004, r);
        advance(dt);
        r -= dt;
      }
    render(overridePose || livePose());
    const moving =
      !overridePose &&
      (glide >= 0 ||
        commit ||
        pointer?.kind === 'tab' ||
        actHeld ||
        abs(goal - x) > 0.005 ||
        abs(scrollSpeed) > 0.5 ||
        abs(vx) +
          abs(dp) +
          abs(de) +
          abs(vd) +
          abs(velTilt) +
          abs(velTap) +
          abs(actPress) +
          abs(actVel) >
          0.006);
    if (moving) wake();
    else last = 0;
  }

  const unbind = [],
    on = (t, ev, fn, opt) => {
      t.addEventListener(ev, fn, opt);
      unbind.push(() => t.removeEventListener(ev, fn, opt));
    };
  const coords = (e) => {
    const r = nav.getBoundingClientRect();
    return [((e.clientX - r.left) * W) / r.width, ((e.clientY - r.top) * H) / r.height];
  };

  const onUp = (e, cancel = false) => {
    const p = pointer;
    if (!p || e.pointerId !== p.id) return;
    pointer = null;
    try {
      if (p.captured && nav.hasPointerCapture(p.id)) nav.releasePointerCapture(p.id);
    } catch {}
    const ts = typeof e.timeStamp === 'number' ? e.timeStamp : performance.now(),
      recent = ts - p.time < 86;
    if (p.moved) suppressClickUntil = performance.now() + 80;
    if (p.kind === 'tab') {
      const dur = (ts - p.at) * 0.001 * state.speed,
        idx = cancel
          ? selected
          : p.moved
            ? nearest(goal + (recent ? clamp(p.v * 0.053, -135, 135) : 0))
            : p.index;
      if (cancel) glide = -1;
      finish(idx, !cancel && !p.moved && dur < 0.15);
      if (commit?.tap) commit.until = clock + max(0, 0.105 - dur);
    } else if (p.kind === 'action') {
      const fire = !cancel && actHeld;
      actHeld = false;
      if (fire) state.onAction?.(actionEl);
    } else if (!cancel && recent && !state.transparent) scrollSpeed = p.v;
    wake();
  };

  on(nav, 'pointerdown', (e) => {
    if (!ready || pointer || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const [u, y] = coords(e),
      inOrb = hasAction && hypot(u - actionCX, y - barCY) < 106,
      kind = inOrb ? 'action' : inTabBand(u, y) ? 'tab' : 'scroll';
    if (kind === 'scroll' && state.transparent) return;
    const isAnchor = !!(e.target instanceof Element && e.target.closest('a[href]'));
    pointer = {
      id: e.pointerId,
      kind,
      x: u,
      y,
      cx: e.clientX,
      cy: e.clientY,
      touch: e.pointerType === 'touch',
      last: u,
      ly: y,
      at: e.timeStamp,
      time: e.timeStamp,
      v: 0,
      dy: 0,
      index: nearest(u),
      moved: false,
      captured: false,
    };
    if (!isAnchor)
      try {
        nav.setPointerCapture(e.pointerId);
        pointer.captured = true;
      } catch {}
    scrollSpeed = 0;
    if (kind === 'tab') {
      commit = null;
      glide = -1;
      goal = pointer.index === selected ? expandX(selected) : centers[pointer.index];
      if (pointer.index !== selected && !state.hold && !reduced.matches) startGlide(pointer.index);
    } else if (kind === 'action') actHeld = true;
    wake();
  });

  on(nav, 'pointermove', (e) => {
    const p = pointer;
    if (!p) {
      if (state.hoverSlide && !reduced.matches && e.pointerType === 'mouse' && ready) {
        const [u, y] = coords(e),
          idx = inTabBand(u, y) ? nearest(u) : -1;
        if (idx !== hoverIdx) {
          hoverIdx = idx;
          wake();
        }
      }
      return;
    }
    if (p.id !== e.pointerId) return;
    const [u, y] = coords(e),
      cdx = e.clientX - p.cx,
      cdy = e.clientY - p.cy,
      sec = max(0.004, (e.timeStamp - p.time) / 1000);
    p.dy = y - p.y;
    if (p.kind === 'action') {
      actHeld = hypot(u - actionCX, y - barCY) < 130;
      return wake();
    }
    if (!p.moved) {
      const slop = p.touch ? 10 : 6,
        vIntent = abs(cdy) > (p.touch ? 18 : 12) && abs(cdy) > abs(cdx) * 1.45;
      if (vIntent && state.transparent) return onUp(e, true);
      const wantScroll = !state.transparent && vIntent;
      if (p.kind === 'tab' ? abs(cdx) > slop || wantScroll : hypot(cdx, cdy) > slop) {
        p.moved = true;
        glide = -1;
        if (!p.captured)
          try {
            nav.setPointerCapture(p.id);
            p.captured = true;
          } catch {}
        if (wantScroll && p.kind !== 'scroll') {
          goal = centers[selected];
          p.kind = 'scroll';
        }
      }
    }
    if (p.kind === 'scroll' && p.moved) {
      state.scrollY += p.ly - y;
      p.v = mix(p.v, clamp((p.ly - y) / sec, -2800, 2800), 0.38);
    } else if (p.kind === 'tab' && p.moved) {
      p.v = mix(p.v, clamp((u - p.last) / sec, -3500, 3500), 0.35);
      goal = rubber(u);
    }
    p.time = e.timeStamp;
    p.last = u;
    p.ly = y;
    wake();
  });

  on(nav, 'pointerleave', () => {
    if (hoverIdx >= 0) {
      hoverIdx = -1;
      wake();
    }
  });
  on(nav, 'dragstart', (e) => e.preventDefault());
  on(nav, 'pointerup', onUp);
  ['pointercancel', 'lostpointercapture'].forEach((ev) => on(nav, ev, (e) => onUp(e, true)));
  on(
    nav,
    'wheel',
    (e) => {
      if (state.transparent || e.ctrlKey) return;
      e.preventDefault();
      scrollSpeed = 0;
      state.scrollY +=
        (abs(e.deltaY) > abs(e.deltaX) ? e.deltaY : e.deltaX) * (e.deltaMode === 1 ? 32 : 1.5);
      wake();
    },
    { passive: false },
  );
  on(win, 'blur', () => {
    if (pointer) onUp({ pointerId: pointer.id, timeStamp: performance.now() }, true);
  });
  on(
    win,
    'scroll',
    () => {
      if (state.syncRect) {
        plateKey = '';
        wake();
      }
    },
    { capture: true, passive: true },
  );
  on(doc, 'visibilitychange', () => {
    visible = !doc.hidden;
    if (visible) wake();
  });
  on(canvas, 'webglcontextlost', (e) => {
    e.preventDefault();
    ready = false;
    canvas.style.opacity = '0';
    setDomColors('rgba(255,255,255,.9)');
  });
  on(canvas, 'webglcontextrestored', () => {
    progs = [];
    plateKey = '';
    curW = curH = 0;
    initGL();
  });

  items.forEach((el, i) => {
    on(el, 'click', (e) => {
      if (performance.now() < suppressClickUntil) e.preventDefault();
      else if (!ready || !e.detail) finish(i, true);
    });
    on(el, 'keydown', (e) => {
      const j = {
        ArrowRight: (i + 1) % count,
        ArrowLeft: (i + count - 1) % count,
        Home: 0,
        End: count - 1,
      }[e.key];
      if (j != null) {
        e.preventDefault();
        items[j].focus();
        finish(j, true);
      }
    });
  });
  if (actionEl)
    on(actionEl, 'click', (e) => {
      if (performance.now() < suppressClickUntil) return e.preventDefault();
      if (!ready || !e.detail) {
        if (ready) {
          actPress = 1;
          actVel = 0;
        }
        state.onAction?.(actionEl);
        wake();
      }
    });

  const ro = new ResizeObserver(() => {
    plateKey = '';
    wake();
  });
  ro.observe(nav);
  const io = new IntersectionObserver((e) => {
    inView = e[0]?.isIntersecting !== false;
    if (inView) wake();
  });
  io.observe(nav);
  select(selected, false);
  requestAnimationFrame(() => {
    if (!destroyed) initGL();
  });

  return {
    state,
    stats,
    canvas,
    centers,
    dimensions: { width: W, height: H },
    get ready() {
      return ready;
    },
    get supported() {
      return supported;
    },
    get selected() {
      return selected;
    },
    get pose() {
      return overridePose || livePose();
    },
    wake,
    refreshAtlas() {
      if (ready) {
        uploadGlyphs(buildGlyphAtlas(maxTex));
        wake();
      }
    },
    select(i, silent = false) {
      if (typeof i !== 'number' || !Number.isFinite(i)) return;
      const idx = clamp(round(i), 0, count - 1);
      if (!silent) return finish(idx, true);
      commit = null;
      glide = -1;
      select(idx, false);
      goal = centers[selected];
      if (!ready || (reduced.matches && !state.hold)) {
        x = goal;
        vx = press = dp = elastic = de = distort = vd = 0;
      }
      wake();
    },
    setScroll(y) {
      if (typeof y === 'number' && Number.isFinite(y)) {
        state.scrollY = y;
        scrollSpeed = 0;
        wake();
      }
    },
    setSource(el, cfg) {
      if (cfg) Object.assign(state, cfg);
      state.source = el;
      observeSource(el);
      if (ready) {
        uploadSource(el, true);
        wake();
      }
    },
    setAtlas(img) {
      state.atlas = img;
      if (ready) {
        uploadGlyphs(img);
        wake();
      }
    },
    step(dt) {
      for (let r = dt * state.speed; r > 1e-7; ) {
        const s = min(0.004, r);
        advance(s);
        r -= s;
      }
      render(overridePose || livePose());
    },
    renderPose(pose) {
      overridePose = pose;
      if (ready && pose) render(pose);
      else if (!pose) wake();
    },
    pulseAction(held) {
      actHeld = !!held;
      wake();
    },
    destroy() {
      destroyed = true;
      ready = false;
      if (raf) cancelAnimationFrame(raf);
      detachMedia();
      observeSource(null);
      ro.disconnect();
      io.disconnect();
      unbind.forEach((f) => f());
      if (gl) {
        [texScene, texGlyphs, texPlate].forEach((t) => t && gl.deleteTexture(t));
        if (fbo) gl.deleteFramebuffer(fbo);
        progs.forEach((p) => p.prog && gl.deleteProgram(p.prog));
        gl.getExtension('WEBGL_lose_context')?.loseContext();
      }
      canvas.remove();
      nav.style.cssText = prevNavCss;
      allEls.forEach((el, i) => {
        el.style.cssText = prevSnap[i].css;
        ATTRS.forEach((a, k) =>
          prevSnap[i].attrs[k] === null
            ? el.removeAttribute(a)
            : el.setAttribute(a, prevSnap[i].attrs[k]),
        );
      });
    },
  };
}

export default createLiquidGlass;

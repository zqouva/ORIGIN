import { useEffect, useRef } from 'react';
import type { OriginStyle } from './appearance';

// Both upstream renderers sample the supplied artwork, not arbitrary DOM pixels.
export default function OpticalSurface({ style }: { style: Extract<OriginStyle, 'prism' | 'loom'> }) {
  const output = useRef<HTMLCanvasElement>(null), art = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = output.current, artwork = art.current, host = canvas?.parentElement;
    if (!canvas || !artwork || !host || !window.matchMedia) return;
    const preference = window.matchMedia('(prefers-reduced-motion: reduce), (prefers-reduced-transparency: reduce), (forced-colors: active)');
    let cleanup: (() => void) | undefined, cancelled = false, generation = 0;
    const mount = async () => {
      const token = ++generation; cleanup?.(); cleanup = undefined;
      if (preference.matches) return;
      if (style === 'loom') {
        const [{ mountSurface }, { default: shader }] = await Promise.all([import('./vendor/glassloom/surface.mjs'), import('./vendor/glassloom/glass.wgsl?raw')]);
        if (cancelled || token !== generation) return;
        const surface = mountSurface({ art: artwork, canvas, target: host, shader, pixelRatio: Math.min(window.devicePixelRatio || 1, 1.5), backdropKey: () => true,
          appearance: () => document.documentElement.classList.contains('dark') ? 'dark' : 'light',
          material: () => ({ radius: Math.min(16, host.clientHeight / 2), strength: .55 }),
          paintBackdrop(element, dark) { const ctx = element.getContext('2d'); if (!ctx) return; const g = ctx.createLinearGradient(0, 0, element.width, element.height); g.addColorStop(0, dark ? '#1a2942' : '#aec7e6'); g.addColorStop(.55, dark ? '#374b71' : '#d9dff0'); g.addColorStop(1, dark ? '#343250' : '#c2b6dc'); ctx.fillStyle = g; ctx.fillRect(0, 0, element.width, element.height); },
          onState: ({ backend }) => { if (backend) host.dataset.opticalBackend = backend; else delete host.dataset.opticalBackend; },
        });
        const themeObserver = new MutationObserver(() => surface.invalidate());
        themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
        cleanup = () => { themeObserver.disconnect(); surface.destroy(); delete host.dataset.opticalBackend; };
      } else {
        const [THREE, shaders] = await Promise.all([import('three'), import('./vendor/archis-shader')]);
        if (cancelled || token !== generation) return;
        let renderer: InstanceType<typeof THREE.WebGLRenderer>;
        try { renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: false }); }
        catch { return; }
        const context = artwork.getContext('2d');
        if (!context) { renderer.dispose(); return; }
        artwork.width = 1200; artwork.height = 240;
        const paintArtwork = () => { const dark = document.documentElement.classList.contains('dark'); const g = context.createLinearGradient(0, 0, 1200, 240); g.addColorStop(0, dark ? '#253f5d' : '#c3d6eb'); g.addColorStop(.5, dark ? '#728eaf' : '#ecedfa'); g.addColorStop(1, dark ? '#4a476e' : '#d4c9e9'); context.fillStyle = g; context.fillRect(0, 0, 1200, 240); };
        paintArtwork();
        const texture = new THREE.CanvasTexture(artwork); const scene = new THREE.Scene(); const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
        const material = new THREE.ShaderMaterial({ vertexShader: shaders.vertexShader, fragmentShader: shaders.fragmentShader, transparent: true, uniforms: {
          uResolution: { value: new THREE.Vector2(1, 1) }, uGlassCenter: { value: new THREE.Vector2(.5, .5) }, uGlassSize: { value: new THREE.Vector2(1, 1) },
          uRadius: { value: 16 }, uBezel: { value: 14 }, uThickness: { value: 20 }, uIOR: { value: 2.1 }, uBlur: { value: 1.5 }, uSpecular: { value: .5 }, uTint: { value: .08 }, uShadow: { value: 0 }, uBgTex: { value: texture }, uBgAspect: { value: 5 },
        } });
        const geometry = new THREE.PlaneGeometry(2, 2); scene.add(new THREE.Mesh(geometry, material));
        const draw = () => { const w = host.clientWidth, h = host.clientHeight; if (!w || !h) return; renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5)); renderer.setSize(w, h, false); material.uniforms.uResolution.value.set(w, h); material.uniforms.uGlassCenter.value.set(w / 2, h / 2); material.uniforms.uGlassSize.value.set(w, h); material.uniforms.uRadius.value = Math.min(16, h / 2); renderer.render(scene, camera); host.dataset.opticalBackend = 'WebGL'; };
        const observer = new ResizeObserver(draw); observer.observe(host);
        const themeObserver = new MutationObserver(() => { paintArtwork(); texture.needsUpdate = true; draw(); });
        themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] }); draw();
        cleanup = () => { themeObserver.disconnect(); observer.disconnect(); geometry.dispose(); material.dispose(); texture.dispose(); renderer.dispose(); delete host.dataset.opticalBackend; };
      }
    };
    const update = () => { void mount().catch(() => { /* Keep the CSS fallback. */ }); };
    preference.addEventListener('change', update); update();
    return () => { cancelled = true; generation++; preference.removeEventListener('change', update); cleanup?.(); };
  }, [style]);
  return <><canvas ref={art} className="origin-optical-art" aria-hidden="true" /><canvas ref={output} className="origin-optical-output" aria-hidden="true" /></>;
}

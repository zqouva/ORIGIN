// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: adaptive glass surface
// @purpose: defer the WebGL glass engine and use CSS glass on constrained screens
// @timestamp: 2026-12-06
import { lazy, Suspense, useEffect, useState } from 'react';
import { useOriginStyle } from './appearance';

const OpticalSurface = lazy(() => import('./OpticalSurface'));
const GlassLayer = lazy(() => import('./liquid-glass/glass-layer').then(({ GlassLayer }) => ({ default: GlassLayer })));

type GlassSurfaceProps = { blur: number; tint: number; header?: boolean };

export function GlassSurface({ blur, tint, header = false }: GlassSurfaceProps) {
  const style = useOriginStyle();
  const [enabled, setEnabled] = useState(false);
  useEffect(() => {
    const size = window.matchMedia('(min-width: 768px) and (prefers-reduced-motion: no-preference)');
    const reducedTransparency = window.matchMedia('(prefers-reduced-transparency: reduce)');
    const update = () => setEnabled(size.matches && !reducedTransparency.matches);
    update();
    size.addEventListener('change', update);
    reducedTransparency.addEventListener('change', update);
    return () => { size.removeEventListener('change', update); reducedTransparency.removeEventListener('change', update); };
  }, []);
  if (!enabled || style === 'linear' || style === 'liquid') return null;
  if (header && (style === 'prism' || style === 'loom')) return <Suspense fallback={null}><OpticalSurface style={style} /></Suspense>;
  return style === 'studio' ? <Suspense fallback={null}><GlassLayer material="clear" blur={blur} tint={tint} swell={false} /></Suspense> : null;
}

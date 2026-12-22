import { useEffect, useRef, useState } from 'react';
import { useOriginStyle } from '../appearance';
import type { LiquidGlassInstance } from '../vendor/liquid-glass-gl/liquid-glass';

export type LabTab = 'contact' | 'design' | 'rules' | 'overview';
const tabs: LabTab[] = ['contact', 'design', 'rules', 'overview'];

export function LabTabs({ tab, onChange }: { tab: LabTab; onChange: (tab: LabTab) => void }) {
  const style = useOriginStyle();
  const [canAnimate, setCanAnimate] = useState(false);
  useEffect(() => {
    if (!window.matchMedia) return;
    const preference = window.matchMedia('(prefers-reduced-motion: reduce), (prefers-reduced-transparency: reduce), (forced-colors: active)');
    const update = () => setCanAnimate(!preference.matches);
    update(); preference.addEventListener('change', update);
    return () => preference.removeEventListener('change', update);
  }, []);
  const host = useRef<HTMLElement>(null), instance = useRef<LiquidGlassInstance | null>(null);
  const select = useRef(onChange); select.current = onChange;
  const currentTab = useRef(tab); currentTab.current = tab;
  useEffect(() => {
    if (style !== 'liquid' || !host.current || !canAnimate) return;
    let cancelled = false;
    const nav = host.current;
    void import('../vendor/liquid-glass-gl/liquid-glass.js').then(({ default: createLiquidGlass }) => {
      if (cancelled) return;
      const source = document.createElement('canvas'); source.width = 1200; source.height = 260;
      const ctx = source.getContext('2d');
      if (!ctx) return;
      const gradient = ctx.createLinearGradient(0, 0, source.width, source.height);
      gradient.addColorStop(0, '#18283c'); gradient.addColorStop(.48, '#4c6092'); gradient.addColorStop(1, '#413a60');
      ctx.fillStyle = gradient; ctx.fillRect(0, 0, source.width, source.height);
      const glass = createLiquidGlass(nav, { source, transparent: true, textLabels: true, mode: 'dark', dprCap: 1.5, onSelect: (index) => select.current(tabs[index]) });
      instance.current = glass;
      glass.select(tabs.indexOf(currentTab.current), true);
      document.fonts?.ready.then(() => { if (!cancelled) glass.refreshAtlas(); });
    }).catch(() => { /* CSS tabs remain usable. */ });
    return () => { cancelled = true; instance.current?.destroy(); instance.current = null; };
  }, [style, canAnimate]);
  useEffect(() => { instance.current?.select(tabs.indexOf(tab), true); }, [tab]);
  return <nav ref={host} className={`origin-lab-tabs${style === 'liquid' ? ' origin-lab-tabs--liquid' : ''}`} aria-label="Lab sections">
    {tabs.map((item) => <button key={item} type="button" aria-pressed={tab === item} onClick={() => onChange(item)}>{item}</button>)}
  </nav>;
}

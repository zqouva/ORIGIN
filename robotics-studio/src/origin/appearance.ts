import { useSyncExternalStore } from 'react';

export type OriginStyle = 'linear' | 'studio' | 'liquid' | 'prism' | 'loom';
const styles: OriginStyle[] = ['linear', 'studio', 'liquid', 'prism', 'loom'];
const key = 'origin-interface-style';
let fallback: OriginStyle = 'linear';
export function getOriginStyle(): OriginStyle {
  try {
    const value = typeof window === 'undefined' ? null : window.localStorage.getItem(key);
    return styles.includes(value as OriginStyle) ? value as OriginStyle : fallback;
  } catch { return fallback; }
}
export function setOriginStyle(value: OriginStyle) {
  if (!styles.includes(value)) return;
  fallback = value;
  try { window.localStorage.setItem(key, value); } catch { /* Preference still works for this session. */ }
  if (typeof window !== 'undefined') window.dispatchEvent(new window.Event('origin-style-change'));
}
function subscribe(callback: () => void) {
  window.addEventListener('origin-style-change', callback);
  window.addEventListener('storage', callback);
  return () => { window.removeEventListener('origin-style-change', callback); window.removeEventListener('storage', callback); };
}
export function useOriginStyle() { return useSyncExternalStore(subscribe, getOriginStyle, () => 'linear'); }

export function mountSurface(options: {
  art: HTMLCanvasElement;
  canvas: HTMLCanvasElement;
  target: HTMLElement;
  shader: string;
  material: () => { radius: number; strength: number };
  paintBackdrop: (canvas: HTMLCanvasElement, dark: boolean) => void;
  backdropKey?: () => boolean;
  appearance?: () => 'light' | 'dark';
  pixelRatio?: number;
  onState?: (state: { backend: string | null; reason: string | null }) => void;
}): { invalidate(): void; destroy(): void };

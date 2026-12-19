export type LiquidGlassMode = 'dark' | 'light';
export type LiquidGlassSource = HTMLImageElement | HTMLVideoElement | HTMLCanvasElement;

export interface LiquidGlassPose {
  x: number;
  y: number;
  w: number;
  h: number;
  z: number;
  g: number;
  shift: number;
  act?: number;
}

/** Mutable runtime properties safe to update via instance.state or setSource(el, cfg). */
export interface LiquidGlassSourceConfig {
  mode?: LiquidGlassMode;
  scrollY?: number;
  scrollWrap?: boolean;
  refraction?: number;
  dispersion?: number;
  rim?: number;
  elasticity?: number;
  speed?: number;
  accent?: [number, number, number];
  transparent?: boolean;
  syncRect?: boolean;
  hoverSlide?: boolean;
  dprCap?: number;
  hold?: boolean;
  outline?: boolean;
  font?: string;
}

export interface LiquidGlassOptions extends LiquidGlassSourceConfig {
  source?: LiquidGlassSource | null;
  tabs?: ArrayLike<HTMLElement>;
  actionButton?: HTMLElement | null;
  textLabels?: boolean;
  pitch?: number;
  fixedSize?: [number, number] | null;
  atlas?: HTMLImageElement | HTMLCanvasElement | null;
  onSelect?: (index: number, element: HTMLElement) => void;
  onAction?: (element: HTMLElement) => void;
  onUnsupported?: (error: unknown) => void;
}

export interface LiquidGlassState extends Required<LiquidGlassSourceConfig> {
  source: LiquidGlassSource | null;
  atlas: HTMLImageElement | HTMLCanvasElement | null;
  fixedSize: [number, number] | null;
  onSelect: ((index: number, element: HTMLElement) => void) | null;
  onAction: ((element: HTMLElement) => void) | null;
  onUnsupported: ((error: unknown) => void) | null;
}

export interface LiquidGlassStats {
  frames: number;
  pass1Runs: number;
  pass1Skips: number;
  restFastFrames: number;
  bootMs: number;
}

export interface LiquidGlassInstance {
  readonly state: LiquidGlassState;
  readonly stats: LiquidGlassStats;
  readonly canvas: HTMLCanvasElement;
  readonly centers: readonly number[];
  readonly dimensions: { width: number; height: number };
  readonly ready: boolean;
  readonly supported: boolean;
  readonly selected: number;
  readonly pose: LiquidGlassPose;
  wake(): void;
  refreshAtlas(): void;
  select(index: number, silent?: boolean): void;
  setScroll(y: number): void;
  setSource(el: LiquidGlassSource | null, cfg?: Partial<LiquidGlassSourceConfig>): void;
  setAtlas(img: HTMLImageElement | HTMLCanvasElement): void;
  step(dtSeconds: number): void;
  renderPose(pose: LiquidGlassPose | null): void;
  pulseAction(held: boolean): void;
  destroy(): void;
}

export function createLiquidGlass(
  container: HTMLElement,
  options?: LiquidGlassOptions,
): LiquidGlassInstance;
export default createLiquidGlass;

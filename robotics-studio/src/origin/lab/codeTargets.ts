import { create } from 'zustand';

export type CodeTarget = { id: string; name: string; position: number };
type State = { componentId: string | null; targets: Record<string, CodeTarget>; clear: () => void; setTargets: (componentId: string, targets: CodeTarget[]) => void };
/** Virtual motor targets only; deliberately has no hardware transport. */
export const useCodeTargets = create<State>(set => ({ componentId: null, targets: {}, clear: () => set({ componentId: null, targets: {} }),
  setTargets: (componentId, updates) => set(state => ({ componentId, targets: { ...(state.componentId === componentId ? state.targets : {}), ...Object.fromEntries(updates.map(target => [target.id, target])) } })) }));

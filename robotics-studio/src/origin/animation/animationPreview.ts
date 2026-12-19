import { create } from 'zustand';

// Viewer-only override: never mutates the robot workspace or its undo history.
export const useAnimationPreview = create<{
  pose: Record<string, number> | null;
  setPose: (pose: Record<string, number> | null) => void;
}>((set) => ({ pose: null, setPose: (pose) => set({ pose }) }));

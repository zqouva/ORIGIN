import { create } from 'zustand';

type Runner = { componentId: string; language: string; run: () => void; stop: () => void };
type State = { runner: Runner | null; running: boolean; register: (runner: Runner | null) => void; setRunning: (running: boolean) => void };
export const useCodeRunner = create<State>(set => ({ runner: null, running: false, register: runner => set({runner}), setRunning: running => set({running}) }));

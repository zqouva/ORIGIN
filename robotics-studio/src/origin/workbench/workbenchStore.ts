import { create } from 'zustand';
export type WorkbenchTool = 'animation' | 'rigging' | 'layers' | 'simulation' | 'code' | 'boundary' | 'overview' | 'vault';
export const useWorkbenchStore = create<{ tool: WorkbenchTool | null; open: (tool: WorkbenchTool) => void; close: () => void }>((set) => ({ tool: null, open: (tool) => set({ tool }), close: () => set({ tool: null }) }));

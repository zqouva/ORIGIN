declare module 'quadprog' {
  export function solveQP(d: number[][], dv: number[], a: number[][], b: number[], meq?: number): {
    solution?: number[]; message: string; iterations?: number[];
  };
}

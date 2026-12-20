/**
 * Quadratic not-a-knot interpolant adapted from jax-cosmo's
 * InterpolatedUnivariateSpline(k=2), MIT, Differentiable Universe Initiative.
 * See licenses/jax-cosmo/LICENSE. Source revision c4f249f3712f2c4fe4b526274baad41a48e187ac.
 */
function solve(matrix: number[][], rhs: number[]): number[] {
  const a = matrix.map((row, i) => [...row, rhs[i]]), n = rhs.length;
  for (let i = 0; i < n; i++) {
    let pivot = i;
    for (let j = i + 1; j < n; j++) if (Math.abs(a[j][i]) > Math.abs(a[pivot][i])) pivot = j;
    if (Math.abs(a[pivot][i]) < 1e-14) throw new Error('Singular spline system.');
    [a[i], a[pivot]] = [a[pivot], a[i]];
    for (let j = i + 1; j < n; j++) {
      const scale = a[j][i] / a[i][i];
      for (let k = i; k <= n; k++) a[j][k] -= scale * a[i][k];
    }
  }
  const result = Array(n).fill(0) as number[];
  for (let i = n - 1; i >= 0; i--) {
    let value = a[i][n];
    for (let j = i + 1; j < n; j++) value -= a[i][j] * result[j];
    result[i] = value / a[i][i];
  }
  return result;
}

export function quadraticSpline(x: number[], y: number[], queries: number[]): number[] {
  if (x.length < 3 || x.length !== y.length || ![...x, ...y, ...queries].every(Number.isFinite) || x.some((value, i) => i > 0 && value <= x[i - 1])) throw new Error('Invalid spline inputs.');
  const n = x.length, knots = [x[0] - (x[1] - x[0]) / 2, ...x.slice(1).map((v, i) => (x[i] + v) / 2), x[n - 1] + (x[n - 1] - x[n - 2]) / 2];
  const h = knots.slice(1).map((value, i) => value - knots[i]);
  const dt = x.map((value, i) => value - knots[i]);
  const matrix = Array.from({ length: n + 1 }, () => Array(n + 1).fill(0) as number[]);
  matrix[0][0] = 1; matrix[0][1] = -(1 + h[0] / h[1]); matrix[0][2] = h[0] / h[1];
  matrix[n][n] = 1; matrix[n][n - 1] = -(1 + h[n - 1] / h[n - 2]); matrix[n][n - 2] = h[n - 1] / h[n - 2];
  for (let i = 1; i < n; i++) {
    matrix[i][i - 1] = h[i - 1] - 2 * dt[i - 1] + dt[i - 1] ** 2 / h[i - 1];
    matrix[i][i] = 2 * dt[i] - dt[i] ** 2 / h[i] - dt[i - 1] ** 2 / h[i - 1] + h[i - 1];
    matrix[i][i + 1] = dt[i] ** 2 / h[i];
  }
  const coefficients = solve(matrix, [0, ...y.slice(1).map((value, i) => 2 * (value - y[i])), 0]);
  return queries.map(query => {
    let i = 0;
    while (i < n - 1 && query >= knots[i + 1]) i++;
    const t = query - knots[i], b = coefficients[i], c = (coefficients[i + 1] - b) / (2 * h[i]);
    return y[i] - b * dt[i] - c * dt[i] ** 2 + b * t + c * t ** 2;
  });
}

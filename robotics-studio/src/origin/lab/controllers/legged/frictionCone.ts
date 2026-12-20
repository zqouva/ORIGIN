/**
 * Local-force friction cone from legged_control / OCS2's
 * FrictionConeConstraint.cpp, BSD-3-Clause, pinned at
 * a7f381c0367e98e31c01336e678eef47e304d40d.
 * See licenses/legged-control/LICENSE and licenses/legged-control/OCS2-LICENSE.
 * Surface rotation and full state/input block embedding are not implemented.
 */
export interface FrictionConfig { coefficient: number; regularization: number; gripperForce: number; hessianShift: number }
export function frictionCone(force: [number, number, number], config: FrictionConfig) {
  const [x, y, z] = force, {coefficient: mu, regularization: reg, gripperForce, hessianShift} = config;
  if (![x,y,z,mu,reg,gripperForce,hessianShift].every(Number.isFinite) || mu <= 0 || reg <= 0 || hessianShift < 0) throw new Error('Invalid friction cone.');
  const square = x*x + y*y + reg, norm = Math.sqrt(square), denom = square * norm;
  return {
    value: mu * (z + gripperForce) - norm,
    gradient: [-x/norm, -y/norm, mu],
    // Matches the upstream quadratic approximation's diagonal regularization.
    hessian: [[-(y*y+reg)/denom-hessianShift, x*y/denom, 0], [x*y/denom, -(x*x+reg)/denom-hessianShift, 0], [0, 0, -hessianShift]],
  };
}

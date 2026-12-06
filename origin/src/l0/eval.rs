//! L0.3 — evaluation.
//!
//! A pure, deterministic, fuel-bounded interpreter. Checked terms terminate by
//! construction (guarded recursion only), so fuel exists to bound *hostile or
//! unchecked* input and to give the search budget a hard ceiling rather than to
//! rescue the semantics.

use crate::l0::term::{Lit, Prim, Term, Ty};

/// Evaluation nesting limit. Chosen so that a fixed 1 MiB worker stack cannot be
/// overflowed by a debug build: an unevaluable input traps instead of killing the
/// process. Every program this substrate expresses nests in the tens.
pub const MAX_DEPTH: u32 = 192;


#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Nat(u64),
    Bool(bool),
    Sym(u32),
    Closure(Vec<Value>, Ty, Term),
    /// A primitive partially applied to `arity - remaining` arguments.
    Partial(Prim, Vec<Value>),
    /// A fixpoint value waiting for its `Nat` argument.
    Fix(Vec<Value>, Term),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trap {
    Fuel,
    Stuck(String),
    Unbound(u32),
    NotCallable(String),
}

impl std::fmt::Display for Trap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Trap::Fuel => f.write_str("out of fuel"),
            Trap::Stuck(m) => write!(f, "stuck: {m}"),
            Trap::Unbound(i) => write!(f, "unbound variable #{i}"),
            Trap::NotCallable(v) => write!(f, "cannot call {v}"),
        }
    }
}

impl Value {
    pub fn as_nat(&self) -> Option<u64> {
        match self {
            Value::Nat(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
    /// Reify back to a term (closures are printed structurally, which is what
    /// higher-order examples need).
    pub fn to_term(&self) -> Term {
        match self {
            Value::Nat(n) => Term::nat(*n),
            Value::Bool(b) => Term::boolean(*b),
            Value::Sym(s) => Term::Lit(Lit::Sym(*s)),
            Value::Closure(_, _, t) => t.clone(),
            Value::Partial(p, _) => Term::prim(*p),
            Value::Fix(_, t) => t.clone(),
        }
    }
}

pub struct Machine {
    pub fuel: u64,
    pub steps: u64,
    pub max_depth: u32,
}

pub fn eval(term: &Term, fuel: u64) -> Result<Value, Trap> {
    let mut m = Machine {
        fuel,
        steps: 0,
        max_depth: 0,
    };
    m.run(term, &mut Vec::new(), 0)
}

/// Evaluate and report how much fuel it took.
pub fn eval_counted(term: &Term, fuel: u64) -> Result<(Value, u64), Trap> {
    let mut m = Machine {
        fuel,
        steps: 0,
        max_depth: 0,
    };
    let v = m.run(term, &mut Vec::new(), 0)?;
    Ok((v, m.steps))
}

impl Machine {
    fn tick(&mut self) -> Result<(), Trap> {
        if self.fuel == 0 {
            return Err(Trap::Fuel);
        }
        self.fuel -= 1;
        self.steps += 1;
        Ok(())
    }

    pub fn run(&mut self, term: &Term, env: &mut Vec<Value>, depth: u32) -> Result<Value, Trap> {
        if depth > self.max_depth {
            self.max_depth = depth;
        }
        // A hard nesting limit, chosen to sit well inside a 2 MiB worker stack
        // in a debug build. Every legitimate program here nests in the tens; an
        // input that reaches this is not a program this substrate accepts.
        if depth > MAX_DEPTH {
            return Err(Trap::Stuck("depth limit".into()));
        }
        self.tick()?;
        match term {
            Term::Var(i) => {
                let n = env.len();
                if (*i as usize) < n {
                    Ok(env[n - 1 - *i as usize].clone())
                } else {
                    Err(Trap::Unbound(*i))
                }
            }
            Term::Lit(Lit::Nat(n)) => Ok(Value::Nat(*n)),
            Term::Lit(Lit::Bool(b)) => Ok(Value::Bool(*b)),
            Term::Lit(Lit::Sym(s)) => Ok(Value::Sym(*s)),
            Term::Prim(p) => {
                if p.arity() == 0 {
                    self.apply_prim(*p, &[], depth)
                } else {
                    Ok(Value::Partial(*p, Vec::new()))
                }
            }
            Term::Lam(ty, body) => Ok(Value::Closure(env.clone(), ty.clone(), body.as_ref().clone())),
            Term::Let(a, b) => {
                let va = self.run(a, env, depth + 1)?;
                env.push(va);
                let vb = self.run(b, env, depth + 1);
                env.pop();
                vb
            }
            Term::App(f, x) => {
                let vf = self.run(f, env, depth + 1)?;
                let vx = self.run(x, env, depth + 1)?;
                self.apply(vf, vx, depth)
            }
            Term::Match(scrut, arms) => {
                let v = self.run(scrut, env, depth + 1)?;
                match v {
                    Value::Nat(0) => self.run(&arms[0], env, depth + 1),
                    Value::Nat(n) => {
                        env.push(Value::Nat(n - 1));
                        let r = self.run(&arms[1], env, depth + 1);
                        env.pop();
                        r
                    }
                    Value::Bool(false) => self.run(&arms[0], env, depth + 1),
                    Value::Bool(true) => self.run(&arms[1], env, depth + 1),
                    other => Err(Trap::Stuck(format!(
                        "match on {}",
                        kind(&other)
                    ))),
                }
            }
            Term::Fix(inner) => Ok(Value::Fix(env.clone(), inner.as_ref().clone())),
        }
    }

    fn apply(&mut self, f: Value, x: Value, depth: u32) -> Result<Value, Trap> {
        self.tick()?;
        match f {
            Value::Closure(mut env, _, body) => {
                env.push(x);
                self.run(&body, &mut env, depth + 1)
            }
            Value::Partial(p, mut args) => {
                args.push(x);
                self.apply_prim(p, &args, depth)
            }
            Value::Fix(env, inner) => {
                let Value::Nat(n) = x else {
                    return Err(Trap::Stuck("fix applied to a non-Nat".into()));
                };
                let Term::Lam(_, lam2) = &inner else {
                    return Err(Trap::Stuck("fix body is not a lambda".into()));
                };
                let Term::Lam(_, body) = lam2.as_ref() else {
                    return Err(Trap::Stuck("fix body is not a double lambda".into()));
                };
                let Term::Match(_, arms) = body.as_ref() else {
                    return Err(Trap::Stuck("fix body is not a match".into()));
                };
                // The term is `Lam Lam Match`, so both binders are real: #1 is the
                // fixpoint and #0 is the argument. The succ arm adds the
                // predecessor, which makes the fixpoint #2 and the argument #1.
                let snapshot = env.clone();
                let mut env = env;
                env.push(Value::Fix(snapshot, inner.clone()));
                env.push(Value::Nat(n));
                if n == 0 {
                    self.run(&arms[0], &mut env, depth + 1)
                } else {
                    env.push(Value::Nat(n - 1));
                    self.run(&arms[1], &mut env, depth + 1)
                }
            }
            other => Err(Trap::NotCallable(kind(&other).to_string())),
        }
    }

    fn apply_prim(&mut self, p: Prim, args: &[Value], depth: u32) -> Result<Value, Trap> {
        self.tick()?;
        if args.len() < p.arity() {
            return Ok(Value::Partial(p, args.to_vec()));
        }
        let a = &args[0];
        let nat = |v: &Value| -> Result<u64, Trap> {
            v.as_nat()
                .ok_or_else(|| Trap::Stuck(format!("{} wants a Nat", p.name())))
        };
        let out = match p {
            Prim::Inc => Value::Nat(nat(a)?.saturating_add(1)),
            Prim::Dec => Value::Nat(nat(a)?.saturating_sub(1)),
            Prim::Double => Value::Nat(nat(a)?.saturating_mul(2)),
            Prim::Half => Value::Nat(nat(a)? / 2),
            Prim::Mod2 => Value::Nat(nat(a)? % 2),
            Prim::IsEven => Value::Bool(nat(a)? % 2 == 0),
            Prim::Gt3 => Value::Bool(nat(a)? > 3),
            Prim::Not => Value::Bool(!a.as_bool().ok_or_else(|| Trap::Stuck("not wants a Bool".into()))?),
            Prim::Add => Value::Nat(nat(a)?.saturating_add(nat(&args[1])?)),
            Prim::Ite => {
                if a.as_bool().ok_or_else(|| Trap::Stuck("ite wants a Bool".into()))? {
                    args[1].clone()
                } else {
                    args[2].clone()
                }
            }
        };
        let _ = depth;
        Ok(out)
    }
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Nat(_) => "Nat",
        Value::Bool(_) => "Bool",
        Value::Sym(_) => "Sym",
        Value::Closure(..) => "a function",
        Value::Partial(..) => "a partial primitive",
        Value::Fix(..) => "a fixpoint",
    }
}

/// Normalise a closed term to a printable term.
pub fn normalize(term: &Term, fuel: u64) -> Result<Term, Trap> {
    Ok(eval(term, fuel)?.to_term())
}

/// Behaviour of `f : Nat -> Nat` over a probe battery. This vector is the
/// observation used for equivalence: two programs are the same object here iff
/// no probe separates them.
pub fn behaviour(term: &Term, probes: &[u64], fuel: u64) -> Option<Vec<u64>> {
    let mut out = Vec::with_capacity(probes.len());
    for p in probes {
        let v = eval(&Term::app(term.clone(), Term::nat(*p)), fuel).ok()?;
        out.push(v.as_nat()?);
    }
    Some(out)
}

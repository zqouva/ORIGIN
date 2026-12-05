//! L0.1 — structural terms.
//!
//! ORIGIN's substrate is a small typed term language. Terms are the only thing
//! the machines below L4 are allowed to manipulate: no strings, no keys, no
//! embeddings. A term is a value; two terms that print the same are the same
//! term (this is what makes the index in `index.rs` and the quotient in
//! `search.rs` sound).

use std::fmt;

/// Types of the L0 fragment. Arrow is right-associative.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    Nat,
    Bool,
    Sym,
    Fun(Box<Ty>, Box<Ty>),
}

impl Ty {
    pub fn arrow(a: Ty, b: Ty) -> Ty {
        Ty::Fun(Box::new(a), Box::new(b))
    }
    pub fn is_fun(&self) -> bool {
        matches!(self, Ty::Fun(..))
    }
}

impl Ty {
    fn feed(&self, h: &mut u64) {
        fn put(h: &mut u64, byte: u8) {
            *h ^= byte as u64;
            *h = h.wrapping_mul(0x100_0000_01b3);
        }
        match self {
            Ty::Nat => put(h, 1),
            Ty::Bool => put(h, 2),
            Ty::Sym => put(h, 3),
            Ty::Fun(a, b) => {
                put(h, 4);
                a.feed(h);
                b.feed(h);
            }
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Nat => f.write_str("Nat"),
            Ty::Bool => f.write_str("Bool"),
            Ty::Sym => f.write_str("Sym"),
            Ty::Fun(a, b) => write!(f, "{a} -> {b}"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lit {
    Nat(u64),
    Bool(bool),
    Sym(u32),
}

/// The primitive basis. Ten operations, deliberately: every one is total on its
/// domain, so a stuck term is always a bug rather than a partiality.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prim {
    Inc,
    Dec,
    Double,
    Half,
    Mod2,
    Not,
    IsEven,
    Gt3,
    Add,
    Ite,
}

impl Prim {
    pub const ALL: [Prim; 10] = [
        Prim::Inc,
        Prim::Dec,
        Prim::Double,
        Prim::Half,
        Prim::Mod2,
        Prim::Not,
        Prim::IsEven,
        Prim::Gt3,
        Prim::Add,
        Prim::Ite,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Prim::Inc => "inc",
            Prim::Dec => "dec",
            Prim::Double => "double",
            Prim::Half => "half",
            Prim::Mod2 => "mod2",
            Prim::Not => "not",
            Prim::IsEven => "is_even",
            Prim::Gt3 => "gt3",
            Prim::Add => "add",
            Prim::Ite => "ite",
        }
    }

    pub fn from_name(s: &str) -> Option<Prim> {
        Prim::ALL.iter().copied().find(|p| p.name() == s)
    }

    /// Domain types followed by the result type.
    pub fn sig(self) -> (&'static [Ty], Ty) {
        use Ty::{Bool, Nat};
        match self {
            Prim::Inc | Prim::Dec | Prim::Double | Prim::Half | Prim::Mod2 => {
                (&[Nat], Nat)
            }
            Prim::Not => (&[Bool], Bool),
            Prim::IsEven | Prim::Gt3 => (&[Nat], Bool),
            Prim::Add => (&[Nat, Nat], Nat),
            Prim::Ite => (&[Bool, Nat, Nat], Nat),
        }
    }

    /// The signature type, shared domain types are `'static` so this allocates
    /// only the arrows.
    pub fn ty(self) -> Ty {
        let (dom, res) = self.sig();
        let mut t = res;
        for d in dom.iter().rev() {
            t = Ty::arrow(d.clone(), t);
        }
        t
    }

    pub fn arity(self) -> usize {
        self.sig().0.len()
    }
}

/// A term. De Bruijn indices: `Var(0)` is the innermost binder.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Term {
    Var(u32),
    /// Annotated abstraction: without unification there is no honest way to
    /// infer a parameter type, so every binder carries its domain.
    Lam(Ty, Box<Term>),
    App(Box<Term>, Box<Term>),
    Let(Box<Term>, Box<Term>),
    Lit(Lit),
    Prim(Prim),
    /// Structural case. On a `Nat` scrutinee: `[zero, succ]` and the succ arm
    /// binds one variable (the predecessor). On a `Bool`: `[false, true]`.
    Match(Box<Term>, Vec<Term>),
    /// Guarded recursion. The only legal shape is
    /// `Fix(Lam(Lam(Match(Var(0), [base, step]))))`, where inside `step` the
    /// fixpoint is `Var(2)`, the argument `Var(1)` and the predecessor `Var(0)`;
    /// the fixpoint may appear only applied to the predecessor.
    /// `check::guard` enforces exactly that, which is what makes evaluation
    /// total on Nat.
    Fix(Box<Term>),
}

impl Term {
    pub fn var(i: u32) -> Term {
        Term::Var(i)
    }
    pub fn nat(n: u64) -> Term {
        Term::Lit(Lit::Nat(n))
    }
    pub fn boolean(b: bool) -> Term {
        Term::Lit(Lit::Bool(b))
    }
    pub fn app(f: Term, x: Term) -> Term {
        Term::App(Box::new(f), Box::new(x))
    }
    /// `f x1 x2 ... xn`
    pub fn apps(f: Term, args: impl IntoIterator<Item = Term>) -> Term {
        args.into_iter().fold(f, Term::app)
    }
    pub fn prim(p: Prim) -> Term {
        Term::Prim(p)
    }
    pub fn lam(param: Ty, body: Term) -> Term {
        Term::Lam(param, Box::new(body))
    }

    /// Node count. Caps at `u32::MAX` so huge cyclic-looking structures still
    /// report a number.
    pub fn size(&self) -> u32 {
        match self {
            Term::Var(_) | Term::Lit(_) | Term::Prim(_) => 1,
            Term::Lam(_, t) | Term::Fix(t) => 1 + t.size(),
            Term::App(a, b) | Term::Let(a, b) => 1 + a.size() + b.size(),
            Term::Match(s, arms) => 1 + s.size() + arms.iter().map(Term::size).sum::<u32>(),
        }
    }

    pub fn depth(&self) -> u32 {
        match self {
            Term::Var(_) | Term::Lit(_) | Term::Prim(_) => 1,
            Term::Lam(_, t) | Term::Fix(t) => 1 + t.depth(),
            Term::App(a, b) | Term::Let(a, b) => 1 + a.depth().max(b.depth()),
            Term::Match(s, arms) => {
                1 + arms.iter().map(Term::depth).fold(s.depth(), u32::max)
            }
        }
    }

    /// Highest free de Bruijn index + 1, or 0 if closed.
    pub fn free_vars(&self, depth: u32) -> u32 {
        match self {
            Term::Var(i) => {
                if *i >= depth {
                    *i - depth + 1
                } else {
                    0
                }
            }
            Term::Lit(_) | Term::Prim(_) => 0,
            Term::Lam(_, t) => t.free_vars(depth + 1),
            Term::Fix(t) => t.free_vars(depth + 1),
            Term::App(a, b) | Term::Let(a, b) => a.free_vars(depth).max(b.free_vars(depth)),
            Term::Match(s, arms) => arms
                .iter()
                .map(|a| a.free_vars(depth))
                .fold(s.free_vars(depth), u32::max),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.free_vars(0) == 0
    }

    /// Canonical, structure-only identity. Used for dedupe and for the index.
    /// Two terms with equal digests are structurally equal (FNV-1a over a
    /// tag-prefixed post-order encoding; collisions are possible in principle,
    /// so `index.rs` always confirms equality structurally).
    pub fn digest(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        self.feed(&mut h);
        h
    }

    fn feed(&self, h: &mut u64) {
        fn put(h: &mut u64, byte: u8) {
            *h ^= byte as u64;
            *h = h.wrapping_mul(0x100_0000_01b3);
        }
        fn put_u64(h: &mut u64, v: u64) {
            for b in v.to_le_bytes() {
                put(h, b);
            }
        }
        match self {
            Term::Var(i) => {
                put(h, 1);
                put_u64(h, *i as u64);
            }
            Term::Lit(Lit::Nat(n)) => {
                put(h, 2);
                put_u64(h, *n);
            }
            Term::Lit(Lit::Bool(b)) => {
                put(h, 3);
                put(h, *b as u8);
            }
            Term::Lit(Lit::Sym(s)) => {
                put(h, 4);
                put_u64(h, *s as u64);
            }
            Term::Prim(p) => {
                put(h, 5);
                put(h, *p as u8);
            }
            Term::Lam(ty, t) => {
                put(h, 6);
                ty.feed(h);
                t.feed(h);
            }
            Term::App(a, b) => {
                put(h, 7);
                a.feed(h);
                b.feed(h);
            }
            Term::Let(a, b) => {
                put(h, 8);
                a.feed(h);
                b.feed(h);
            }
            Term::Match(s, arms) => {
                put(h, 9);
                put_u64(h, arms.len() as u64);
                s.feed(h);
                for a in arms {
                    a.feed(h);
                }
            }
            Term::Fix(t) => {
                put(h, 10);
                t.feed(h);
            }
        }
    }
}

impl fmt::Display for Term {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Term::Var(i) => write!(f, "#{i}"),
            Term::Lit(Lit::Nat(n)) => write!(f, "{n}"),
            Term::Lit(Lit::Bool(b)) => write!(f, "{b}"),
            Term::Lit(Lit::Sym(s)) => write!(f, "sym{s}"),
            Term::Prim(p) => f.write_str(p.name()),
            Term::Lam(ty, t) => {
                write!(f, "(fn {ty} {t})")
            }
            Term::App(a, b) => write!(f, "({a} {b})"),
            Term::Let(a, b) => write!(f, "(let {b} = {a})"),
            Term::Match(s, arms) => {
                write!(f, "(match {s} [")?;
                for (i, a) in arms.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" ")?;
                    }
                    write!(f, "{a}")?;
                }
                f.write_str("])")
            }
            Term::Fix(t) => write!(f, "(fix {t})"),
        }
    }
}

/// The guarded-recursion shape, decomposed. `None` if the term is not
/// `Lam(Lam(Match(Var(0), [base, step])))`.
pub fn as_guarded_fix(t: &Term) -> Option<(&Term, &Term)> {
    let Term::Fix(outer) = t else { return None };
    let Term::Lam(_, inner) = outer.as_ref() else {
        return None;
    };
    let Term::Lam(_, body) = inner.as_ref() else {
        return None;
    };
    let Term::Match(scrut, arms) = body.as_ref() else {
        return None;
    };
    if !matches!(scrut.as_ref(), Term::Var(0)) || arms.len() != 2 {
        return None;
    }
    Some((&arms[0], &arms[1]))
}

/// Build `Nat` recursion: `fix f n = base if n = 0 else step[n-1]`. Inside
/// `step`, `#2` is the fixpoint, `#1` the argument and `#0` the predecessor.
pub fn nat_fold(base: Term, step: Term) -> Term {
    // The outer binder is the fixpoint itself, so its type is the function being
    // defined: `(Nat -> Nat)`. The inner binder is the argument.
    Term::Fix(Box::new(Term::lam(
        Ty::arrow(Ty::Nat, Ty::Nat),
        Term::lam(
            Ty::Nat,
            Term::Match(Box::new(Term::Var(0)), vec![base, step]),
        ),
    )))
}

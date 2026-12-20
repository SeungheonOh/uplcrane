use num_traits::ToPrimitive;
use std::fmt;

use crate::ast::{Builtin, Constant, EvalError, Program, Term};
use crate::runtime::{MAX_FIXNUM, MIN_FIXNUM};

pub type FuncId = u32;
pub type LocalId = u32;
pub type ConstId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarRef {
    Local(LocalId),
    Env(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuncKind {
    Entry,
    Closure,
    Delay,
    CaseTarget(usize),
    Loop(usize),
}

#[derive(Debug, Clone)]
pub struct IrFunc {
    pub id: FuncId,
    pub kind: FuncKind,
    pub param: Option<LocalId>,
    pub env_len: u32,
    pub num_locals: u32,
    pub body: IrExpr,
    /// Optional readback metadata for conformance Term discharge on escaped closures/delays.
    pub readback: Option<ReadbackInfo>,
}

#[derive(Debug, Clone)]
pub struct ReadbackInfo {
    pub ast_body: Term,
    /// For each env slot `0..env_len`, the 1-based outer De Bruijn index it binds.
    pub capture_rel_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct IrModule {
    pub functions: Vec<IrFunc>,
    pub entry: FuncId,
    pub constants: Vec<Constant>,
}

#[derive(Debug, Clone)]
pub struct DirectCaseTarget {
    pub func_id: FuncId,
    pub arity: usize,
    pub captures: Vec<VarRef>,
}

#[derive(Debug, Clone)]
pub struct IrCaseBranch {
    pub direct: Option<DirectCaseTarget>,
    pub fallback: IrExpr,
}

#[derive(Debug, Clone)]
pub struct InlineCaseBranch {
    pub field_locals: Vec<LocalId>,
    pub body: Box<IrExpr>,
    pub fallback: Option<Box<IrExpr>>,
}

#[derive(Debug, Clone)]
pub enum IrExpr {
    Var(VarRef),
    Fixnum(i64),
    Bool(bool),
    Unit,
    Const(ConstId),
    Error,
    BuiltinVal(Builtin),
    MakeClosure {
        func_id: FuncId,
        captures: Vec<VarRef>,
    },
    MakeDelay {
        func_id: FuncId,
        captures: Vec<VarRef>,
    },
    Let {
        local: LocalId,
        rhs: Box<IrExpr>,
        body: Box<IrExpr>,
        steps: u32,
    },
    AddSteps {
        steps: u32,
        inner: Box<IrExpr>,
    },
    Apply {
        func: Box<IrExpr>,
        arg: Box<IrExpr>,
    },
    Force {
        expr: Box<IrExpr>,
    },
    SaturatedBuiltin {
        builtin: Builtin,
        args: Vec<IrExpr>,
        steps: u32,
    },
    IfThenElse {
        cond: Box<IrExpr>,
        then_branch: Box<IrExpr>,
        else_branch: Box<IrExpr>,
        steps: u32,
    },
    ChooseList {
        list: Box<IrExpr>,
        nil_branch: Box<IrExpr>,
        cons_branch: Box<IrExpr>,
        steps: u32,
    },
    Constr {
        tag: u64,
        fields: Vec<IrExpr>,
    },
    Case {
        scrutinee: Box<IrExpr>,
        branches: Vec<IrCaseBranch>,
    },
    InlineCase {
        scrutinee: Box<IrExpr>,
        branches: Vec<InlineCaseBranch>,
    },
    CallCaseTarget {
        func_id: FuncId,
        env_captures: Vec<VarRef>,
        arg_vars: Vec<VarRef>,
    },
    LoopContinue {
        args: Vec<IrExpr>,
        steps: u32,
    },
    CallLoop {
        func_id: FuncId,
        env_captures: Vec<VarRef>,
        self_call: bool,
        args: Vec<IrExpr>,
        steps: u32,
    },
    UnboundVar(String),
}

impl Drop for IrExpr {
    /// Dismantle deep IR bodies iteratively: `Let` chains mirror the
    /// source term's sequence depth (thousands), and derived drop
    /// recursion overflows 2 MiB test-thread stacks.
    fn drop(&mut self) {
        if matches!(
            self,
            IrExpr::Var(_)
                | IrExpr::Fixnum(_)
                | IrExpr::Bool(_)
                | IrExpr::Unit
                | IrExpr::Const(_)
                | IrExpr::Error
                | IrExpr::BuiltinVal(_)
                | IrExpr::MakeClosure { .. }
                | IrExpr::MakeDelay { .. }
                | IrExpr::CallCaseTarget { .. }
                | IrExpr::UnboundVar(_)
        ) {
            return;
        }
        // `IrExpr` implements `Drop`, so children cannot be moved out
        // of an owned expr; swap each child slot for an `Error` shell
        // and queue the extracted child instead.
        fn take_children(expr: &mut IrExpr, work: &mut Vec<IrExpr>) {
            fn take_box(slot: &mut Box<IrExpr>) -> IrExpr {
                *std::mem::replace(slot, Box::new(IrExpr::Error))
            }
            match expr {
                IrExpr::Let { rhs, body, .. } => {
                    let rhs = take_box(rhs);
                    let body = take_box(body);
                    work.push(rhs);
                    work.push(body);
                }
                IrExpr::AddSteps { inner, .. } => work.push(take_box(inner)),
                IrExpr::Apply { func, arg } => {
                    let func = take_box(func);
                    let arg = take_box(arg);
                    work.push(func);
                    work.push(arg);
                }
                IrExpr::Force { expr } => work.push(take_box(expr)),
                IrExpr::SaturatedBuiltin { args, .. } => {
                    work.extend(std::mem::take(args))
                }
                IrExpr::IfThenElse {
                    cond,
                    then_branch,
                    else_branch,
                    ..
                } => {
                    let cond = take_box(cond);
                    let then_branch = take_box(then_branch);
                    let else_branch = take_box(else_branch);
                    work.push(cond);
                    work.push(then_branch);
                    work.push(else_branch);
                }
                IrExpr::ChooseList {
                    list,
                    nil_branch,
                    cons_branch,
                    ..
                } => {
                    let list = take_box(list);
                    let nil_branch = take_box(nil_branch);
                    let cons_branch = take_box(cons_branch);
                    work.push(list);
                    work.push(nil_branch);
                    work.push(cons_branch);
                }
                IrExpr::Constr { fields, .. } => work.extend(std::mem::take(fields)),
                IrExpr::Case {
                    scrutinee,
                    branches,
                } => {
                    let scrutinee = take_box(scrutinee);
                    work.push(scrutinee);
                    work.extend(
                        std::mem::take(branches)
                            .into_iter()
                            .map(|b| b.fallback),
                    );
                }
                IrExpr::InlineCase {
                    scrutinee,
                    branches,
                } => {
                    let scrutinee = take_box(scrutinee);
                    work.push(scrutinee);
                    for branch in std::mem::take(branches) {
                        work.push(*branch.body);
                        if let Some(fallback) = branch.fallback {
                            work.push(*fallback);
                        }
                    }
                }
                IrExpr::LoopContinue { args, .. } => {
                    work.extend(std::mem::take(args))
                }
                IrExpr::CallLoop { args, .. } => work.extend(std::mem::take(args)),
                _ => {}
            }
        }
        let mut work: Vec<IrExpr> = Vec::new();
        take_children(self, &mut work);
        while let Some(mut expr) = work.pop() {
            take_children(&mut expr, &mut work);
        }
    }
}

/// Maximum live loop-carried variables for Tier-2 `FuncKind::Loop` detection.
pub const MAX_LOOP_ARITY: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CombKind {
    Z1,
    Z2,
    SelfPass,
}

impl CombKind {
    fn entry_steps(self) -> u32 {
        match self {
            CombKind::Z1 => 12,
            CombKind::Z2 => 16,
            CombKind::SelfPass => 8,
        }
    }

    fn backedge_overhead(self) -> u32 {
        match self {
            CombKind::Z1 | CombKind::Z2 => 12,
            CombKind::SelfPass => 4,
        }
    }

    fn needs_self_arg(self) -> bool {
        matches!(self, CombKind::SelfPass)
    }
}

#[derive(Clone)]
struct LoopScope {
    func_id: FuncId,
    comb: CombKind,
    arity: usize,
}

#[derive(Clone)]
struct LetLoopBinding {
    func_id: FuncId,
    arity: usize,
    capture_abs_depths: Vec<usize>,
}

struct FuncScope {
    id: FuncId,
    kind: FuncKind,
    param: Option<LocalId>,
    base_binding_len: usize,
    next_local: u32,
    captures: Vec<VarRef>,
    capture_abs_depths: Vec<usize>,
    capture_by_abs_depth: Vec<(usize, u32)>,
    local_by_abs_depth: Vec<(usize, LocalId)>,
}

struct Lowerer {
    functions: Vec<Option<IrFunc>>,
    func_stack: Vec<FuncScope>,
    binding_count: usize,
    constants: Vec<Constant>,
    keep_readback: bool,
    comb_by_abs_depth: Vec<(usize, CombKind)>,
    /// Bindings holding a `Constr(0, [...])` whose fields may be combinators:
    /// abs depth -> per-field combinator kind (for `Case` propagation).
    packed_comb_by_abs_depth: Vec<(usize, Vec<Option<CombKind>>)>,
    active_loops_by_self: Vec<(usize, LoopScope)>,
    let_loops_by_abs_depth: Vec<(usize, LetLoopBinding)>,
    in_tail: bool,
}

impl Lowerer {
    fn new(keep_readback: bool) -> Self {
        Self {
            functions: Vec::new(),
            func_stack: Vec::new(),
            binding_count: 0,
            constants: Vec::new(),
            keep_readback,
            comb_by_abs_depth: Vec::new(),
            packed_comb_by_abs_depth: Vec::new(),
            active_loops_by_self: Vec::new(),
            let_loops_by_abs_depth: Vec::new(),
            in_tail: false,
        }
    }

    fn alloc_case_target(&mut self, arity: usize) -> FuncId {
        let id = self.functions.len() as FuncId;
        self.functions.push(None);
        self.func_stack.push(FuncScope {
            id,
            kind: FuncKind::CaseTarget(arity),
            param: None,
            base_binding_len: self.binding_count,
            next_local: arity as u32,
            captures: Vec::new(),
            capture_abs_depths: Vec::new(),
            capture_by_abs_depth: Vec::new(),
            local_by_abs_depth: Vec::new(),
        });
        id
    }

    fn alloc_loop(&mut self, arity: usize) -> FuncId {
        let id = self.functions.len() as FuncId;
        self.functions.push(None);
        self.func_stack.push(FuncScope {
            id,
            kind: FuncKind::Loop(arity),
            param: None,
            base_binding_len: self.binding_count,
            next_local: arity as u32,
            captures: Vec::new(),
            capture_abs_depths: Vec::new(),
            capture_by_abs_depth: Vec::new(),
            local_by_abs_depth: Vec::new(),
        });
        id
    }

    fn alloc_func(&mut self, kind: FuncKind, has_param: bool) -> FuncId {
        let id = self.functions.len() as FuncId;
        self.functions.push(None);
        let mut next_local = 0;
        let param = if has_param {
            let p = next_local;
            next_local += 1;
            Some(p)
        } else {
            None
        };
        self.func_stack.push(FuncScope {
            id,
            kind,
            param,
            base_binding_len: self.binding_count,
            next_local,
            captures: Vec::new(),
            capture_abs_depths: Vec::new(),
            capture_by_abs_depth: Vec::new(),
            local_by_abs_depth: Vec::new(),
        });
        id
    }

    fn finish_func(&mut self, body: IrExpr, ast_body: Option<&Term>) -> (FuncId, Vec<VarRef>) {
        let (id, captures, _) = self.finish_func_with_depths(body, ast_body);
        (id, captures)
    }

    fn finish_func_with_depths(
        &mut self,
        body: IrExpr,
        ast_body: Option<&Term>,
    ) -> (FuncId, Vec<VarRef>, Vec<usize>) {
        let scope = self.func_stack.pop().expect("func_stack non-empty");
        let id = scope.id;
        let base_binding_len = scope.base_binding_len;
        let capture_rel_indices = if self.keep_readback {
            let mut rels = vec![0usize; scope.captures.len()];
            for &(abs_depth, slot) in &scope.capture_by_abs_depth {
                rels[slot as usize] = base_binding_len - abs_depth;
            }
            rels
        } else {
            Vec::new()
        };
        let captures = scope.captures;
        let capture_abs_depths = scope.capture_abs_depths;
        let readback = if self.keep_readback {
            ast_body.map(|t| ReadbackInfo {
                ast_body: t.clone(),
                capture_rel_indices,
            })
        } else {
            None
        };
        self.functions[id as usize] = Some(IrFunc {
            id,
            kind: scope.kind,
            param: scope.param,
            env_len: captures.len() as u32,
            num_locals: scope.next_local,
            body,
            readback,
        });
        (id, captures, capture_abs_depths)
    }

    fn push_local(&mut self) -> LocalId {
        let abs_depth = self.binding_count;
        self.binding_count += 1;
        let top = self.func_stack.last_mut().unwrap();
        let local = top.next_local;
        top.next_local += 1;
        top.local_by_abs_depth.push((abs_depth, local));
        local
    }

    fn alloc_extra_local(&mut self) -> LocalId {
        let top = self.func_stack.last_mut().unwrap();
        let local = top.next_local;
        top.next_local += 1;
        local
    }

    fn bind_param_at(&mut self, local: LocalId) {
        let abs_depth = self.binding_count;
        self.binding_count += 1;
        let top = self.func_stack.last_mut().unwrap();
        top.local_by_abs_depth.push((abs_depth, local));
    }

    fn pop_binding(&mut self) {
        self.binding_count -= 1;
        let abs_depth = self.binding_count;
        let top = self.func_stack.last_mut().unwrap();
        if top.local_by_abs_depth.last().is_some_and(|&(d, _)| d == abs_depth) {
            top.local_by_abs_depth.pop();
        } else {
            top.local_by_abs_depth.retain(|&(d, _)| d != abs_depth);
        }
        if self.comb_by_abs_depth.last().is_some_and(|&(d, _)| d == abs_depth) {
            self.comb_by_abs_depth.pop();
        }
        if self
            .packed_comb_by_abs_depth
            .last()
            .is_some_and(|&(d, _)| d == abs_depth)
        {
            self.packed_comb_by_abs_depth.pop();
        }
        if self.let_loops_by_abs_depth.last().is_some_and(|&(d, _)| d == abs_depth) {
            self.let_loops_by_abs_depth.pop();
        }
    }

    fn resolve_var_in_func(&mut self, func_idx: usize, abs_depth: usize) -> VarRef {
        if abs_depth >= self.func_stack[func_idx].base_binding_len {
            if let Some(&(_, local)) = self.func_stack[func_idx]
                .local_by_abs_depth
                .iter()
                .rev()
                .find(|&&(d, _)| d == abs_depth)
            {
                return VarRef::Local(local);
            }
        }
        if let Some(&(_, slot)) = self.func_stack[func_idx]
            .capture_by_abs_depth
            .iter()
            .rev()
            .find(|&&(d, _)| d == abs_depth)
        {
            return VarRef::Env(slot);
        }
        let parent_ref = self.resolve_var_in_func(func_idx - 1, abs_depth);
        let scope = &mut self.func_stack[func_idx];
        let slot = scope.captures.len() as u32;
        scope.captures.push(parent_ref);
        scope.capture_abs_depths.push(abs_depth);
        scope.capture_by_abs_depth.push((abs_depth, slot));
        VarRef::Env(slot)
    }

    fn resolve_debruijn(&mut self, index: usize, name: &str) -> Result<VarRef, String> {
        if index == 0 || index > self.binding_count {
            return Err(name.to_owned());
        }
        let abs_depth = self.binding_count - index;
        let top_idx = self.func_stack.len() - 1;
        Ok(self.resolve_var_in_func(top_idx, abs_depth))
    }

    fn intern_const(&mut self, c: &Constant) -> IrExpr {
        match c {
            Constant::Integer(n) => {
                if let Some(small) = n.to_i64()
                    && (MIN_FIXNUM..=MAX_FIXNUM).contains(&small)
                {
                    return IrExpr::Fixnum(small);
                }
            }
            Constant::Bool(b) => return IrExpr::Bool(*b),
            Constant::Unit => return IrExpr::Unit,
            _ => {}
        }
        let id = self.constants.len() as ConstId;
        self.constants.push(c.clone());
        IrExpr::Const(id)
    }

    fn lower_non_tail(&mut self, term: &Term) -> Result<IrExpr, EvalError> {
        let saved = self.in_tail;
        self.in_tail = false;
        let res = self.lower_term(term);
        self.in_tail = saved;
        res
    }

    fn comb_kind_at_abs(&self, abs: usize) -> Option<CombKind> {
        self.comb_by_abs_depth
            .iter()
            .rev()
            .find(|&&(d, _)| d == abs)
            .map(|&(_, ck)| ck)
    }

    fn packed_combs_at_abs(&self, abs: usize) -> Option<Vec<Option<CombKind>>> {
        self.packed_comb_by_abs_depth
            .iter()
            .rev()
            .find(|&&(d, _)| d == abs)
            .map(|(_, fields)| fields.clone())
    }

    /// Per-field combinator kinds if `scrutinee` is a packed
    /// `Constr(0, [...])` literal or a variable bound to one.
    fn packed_combs_for_scrutinee(&self, scrutinee: &Term) -> Vec<Option<CombKind>> {
        match scrutinee {
            Term::Constr { fields, .. } => fields.iter().map(|f| self.detect_comb_ref(f)).collect(),
            Term::Var(v) if v.index >= 1 && v.index <= self.binding_count => {
                let abs = self.binding_count - v.index;
                self.packed_combs_at_abs(abs).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    fn detect_comb_ref(&self, term: &Term) -> Option<CombKind> {
        if let Some(ck) = detect_comb(term) {
            return Some(ck);
        }
        if let Term::Var(v) = term
            && v.index >= 1
            && v.index <= self.binding_count
        {
            let abs = self.binding_count - v.index;
            return self.comb_kind_at_abs(abs);
        }
        // See through `Case (Constr (0, [comb]), [lam f. f])` (and the
        // variable-packed spelling) produced by Compact.prelude-style
        // packing: the whole Case evaluates to the packed combinator.
        if let Term::Case {
            scrutinee,
            branches,
        } = term
            && branches.len() == 1
        {
            let k = count_leading_lams(&branches[0]);
            let mut cur = &branches[0];
            for _ in 0..k {
                match cur {
                    Term::Lam { body, .. } => cur = body,
                    _ => break,
                }
            }
            if let Term::Var(v) = cur {
                if v.index >= 1 && v.index <= k {
                    let field_idx = v.index - 1;
                    return match scrutinee.as_ref() {
                        Term::Constr { fields, .. } if field_idx < fields.len() => {
                            self.detect_comb_ref(&fields[field_idx])
                        }
                        Term::Var(sv) if sv.index >= 1 && sv.index <= self.binding_count => {
                            let abs = self.binding_count - sv.index;
                            self.packed_combs_at_abs(abs)
                                .and_then(|fields| fields.into_iter().nth(field_idx).flatten())
                        }
                        _ => None,
                    };
                }
                if v.index > k {
                    let abs = self.binding_count + k - v.index;
                    return self.comb_kind_at_abs(abs);
                }
            }
        }
        None
    }

    fn try_detect_comb_parts<'a>(
        &self,
        comb_term: &Term,
        m_term: &'a Term,
    ) -> Option<(CombKind, &'a Term, usize)> {
        let comb = self.detect_comb_ref(comb_term)?;
        let Term::Lam {
            body: under_self, ..
        } = m_term
        else {
            return None;
        };
        let mut arity = 0usize;
        let mut loop_body = under_self.as_ref();
        while let Term::Lam { body, .. } = loop_body {
            arity += 1;
            loop_body = body;
            if arity > MAX_LOOP_ARITY {
                return None;
            }
        }
        if arity == 0 {
            return None;
        }
        if !all_occurrences_saturated(
            loop_body,
            arity + 1,
            arity,
            comb.needs_self_arg(),
            false,
            !self.keep_readback,
        ) {
            return None;
        }
        Some((comb, under_self.as_ref(), arity))
    }

    fn try_detect_comb_loop_candidate<'a>(
        &self,
        term: &'a Term,
    ) -> Option<(CombKind, &'a Term, usize)> {
        let Term::Apply(comb_term, m_term) = term else {
            return None;
        };
        self.try_detect_comb_parts(comb_term, m_term)
    }

    fn lower_comb_loop(
        &mut self,
        comb: CombKind,
        under_self: &Term,
        arity: usize,
    ) -> Result<(FuncId, Vec<VarRef>, Vec<usize>), EvalError> {
        let self_abs_depth = self.binding_count;
        self.binding_count += 1;
        let loop_id = self.alloc_loop(arity);
        let mut loop_body = under_self;
        for j in 0..arity {
            self.bind_param_at(j as LocalId);
            match loop_body {
                Term::Lam { body, .. } => loop_body = body,
                _ => unreachable!(),
            }
        }
        self.active_loops_by_self.push((
            self_abs_depth,
            LoopScope {
                func_id: loop_id,
                comb,
                arity,
            },
        ));
        let saved_tail = self.in_tail;
        self.in_tail = true;
        let ir_body_res = self.lower_term(loop_body);
        self.in_tail = saved_tail;
        self.active_loops_by_self.pop();
        for _ in 0..arity {
            self.pop_binding();
        }
        let ir_body = ir_body_res?;
        let (id, outer_captures, capture_abs_depths) =
            self.finish_func_with_depths(ir_body, None);
        self.binding_count -= 1;
        Ok((id, outer_captures, capture_abs_depths))
    }

    fn term_mentions_active_self(&self, term: &Term, extra_depth: usize) -> bool {
        if self.active_loops_by_self.is_empty() {
            return false;
        }
        match term {
            Term::Var(v) => {
                if v.index >= 1 && v.index <= self.binding_count + extra_depth {
                    if v.index > extra_depth {
                        let abs = self.binding_count + extra_depth - v.index;
                        return self.active_loops_by_self.iter().any(|&(d, _)| d == abs);
                    }
                }
                false
            }
            Term::Constant(_) | Term::Error | Term::Builtin(_) => false,
            Term::Delay(inner) | Term::Force(inner) => {
                self.term_mentions_active_self(inner, extra_depth)
            }
            Term::Lam { body, .. } => self.term_mentions_active_self(body, extra_depth + 1),
            Term::Apply(f, a) => {
                self.term_mentions_active_self(f, extra_depth)
                    || self.term_mentions_active_self(a, extra_depth)
            }
            Term::Constr { fields, .. } => fields
                .iter()
                .any(|f| self.term_mentions_active_self(f, extra_depth)),
            Term::Case {
                scrutinee,
                branches,
            } => {
                self.term_mentions_active_self(scrutinee, extra_depth)
                    || branches
                        .iter()
                        .any(|b| self.term_mentions_active_self(b, extra_depth))
            }
        }
    }

    fn lower_inline_case(
        &mut self,
        scrutinee: &Term,
        branches: &[Term],
        field_combs: &[Option<CombKind>],
    ) -> Result<IrExpr, EvalError> {
        let scrutinee_ir = Box::new(self.lower_non_tail(scrutinee)?);
        let saved_tail = self.in_tail;
        let mut out_branches = Vec::with_capacity(branches.len());
        for b in branches {
            let uses_self = self.term_mentions_active_self(b, 0);
            let k = count_leading_lams(b);
            let mut field_locals = Vec::with_capacity(k);
            let mut cur = b;
            for j in 0..k {
                let loc = self.alloc_extra_local();
                field_locals.push(loc);
                let abs_depth = self.binding_count;
                self.bind_param_at(loc);
                if let Some(Some(ck)) = field_combs.get(j) {
                    self.comb_by_abs_depth.push((abs_depth, *ck));
                }
                match cur {
                    Term::Lam { body, .. } => cur = body,
                    _ => unreachable!(),
                }
            }
            self.in_tail = saved_tail;
            let body = Box::new(self.lower_term(cur)?);
            for _ in 0..k {
                self.pop_binding();
            }
            let fallback = if !uses_self {
                self.in_tail = false;
                if k == 0 {
                    Some(Box::new(self.lower_term(b)?))
                } else {
                    Some(Box::new(self.lower_case_branch(b, field_combs)?.fallback))
                }
            } else {
                None
            };
            out_branches.push(InlineCaseBranch {
                field_locals,
                body,
                fallback,
            });
        }
        self.in_tail = saved_tail;
        Ok(IrExpr::InlineCase {
            scrutinee: scrutinee_ir,
            branches: out_branches,
        })
    }

    fn lower_term(&mut self, term: &Term) -> Result<IrExpr, EvalError> {
        match term {
            Term::Var(name) => match self.resolve_debruijn(name.index, &name.text) {
                Ok(vr) => Ok(IrExpr::Var(vr)),
                Err(unbound) => Ok(IrExpr::UnboundVar(unbound)),
            },
            Term::Constant(c) => Ok(self.intern_const(c)),
            Term::Error => Ok(IrExpr::Error),
            Term::Builtin(b) => Ok(IrExpr::BuiltinVal(*b)),
            Term::Delay(inner) => {
                self.alloc_func(FuncKind::Delay, false);
                let saved_tail = self.in_tail;
                self.in_tail = false;
                let body = self.lower_term(inner)?;
                self.in_tail = saved_tail;
                let (func_id, captures) = self.finish_func(body, Some(inner));
                Ok(IrExpr::MakeDelay { func_id, captures })
            }
            Term::Lam { body, .. } => {
                self.alloc_func(FuncKind::Closure, true);
                let param_local = self.func_stack.last().unwrap().param.unwrap();
                self.bind_param_at(param_local);
                let saved_tail = self.in_tail;
                self.in_tail = false;
                let lowered_body = self.lower_term(body)?;
                self.in_tail = saved_tail;
                self.pop_binding();
                let (func_id, captures) = self.finish_func(lowered_body, Some(body));
                Ok(IrExpr::MakeClosure { func_id, captures })
            }
            Term::Constr { tag, fields } => {
                let mut lowered = Vec::with_capacity(fields.len());
                for f in fields {
                    lowered.push(self.lower_non_tail(f)?);
                }
                Ok(IrExpr::Constr {
                    tag: *tag,
                    fields: lowered,
                })
            }
            Term::Case {
                scrutinee,
                branches,
            } => {
                let field_combs = self.packed_combs_for_scrutinee(scrutinee);
                if !self.active_loops_by_self.is_empty()
                    && branches.iter().any(|b| self.term_mentions_active_self(b, 0))
                {
                    return self.lower_inline_case(scrutinee, branches, &field_combs);
                }
                let scrutinee = Box::new(self.lower_non_tail(scrutinee)?);
                let saved_tail = self.in_tail;
                self.in_tail = false;
                let mut lowered_branches = Vec::with_capacity(branches.len());
                for b in branches {
                    lowered_branches.push(self.lower_case_branch(b, &field_combs)?);
                }
                self.in_tail = saved_tail;
                Ok(IrExpr::Case {
                    scrutinee,
                    branches: lowered_branches,
                })
            }
            Term::Force(inner) => {
                // 1. Force-Delay cancellation: (force (delay e)) -> e (+3 CEK steps)
                if let Term::Delay(delayed_body) = inner.as_ref() {
                    let inner_ir = self.lower_term(delayed_body)?;
                    return Ok(IrExpr::AddSteps {
                        steps: 3,
                        inner: Box::new(inner_ir),
                    });
                }

                // 2. Lazy branch fusion for ifThenElse / chooseList
                if let Some((b, args)) = peel_builtin_apply(inner) {
                    if b == Builtin::IfThenElse
                        && args.len() == 3
                        && let (Term::Delay(then_t), Term::Delay(else_t)) = (args[1], args[2])
                    {
                        let cond = Box::new(self.lower_non_tail(args[0])?);
                        let then_branch = Box::new(self.lower_term(then_t)?);
                        let else_branch = Box::new(self.lower_term(else_t)?);
                        return Ok(IrExpr::IfThenElse {
                            cond,
                            then_branch,
                            else_branch,
                            steps: 13,
                        });
                    }
                    if b == Builtin::ChooseList
                        && args.len() == 3
                        && let (Term::Delay(nil_t), Term::Delay(cons_t)) = (args[1], args[2])
                    {
                        let list = Box::new(self.lower_non_tail(args[0])?);
                        let nil_branch = Box::new(self.lower_term(nil_t)?);
                        let cons_branch = Box::new(self.lower_term(cons_t)?);
                        return Ok(IrExpr::ChooseList {
                            list,
                            nil_branch,
                            cons_branch,
                            steps: 15,
                        });
                    }
                }

                let inner_expr = Box::new(self.lower_non_tail(inner)?);
                Ok(IrExpr::Force { expr: inner_expr })
            }
            Term::Apply(_, _) => {
                // Peel left-associative apply spine: [head, arg0, arg1, ...]
                let (head, args) = peel_apply_spine(term);

                // 1. Saturated builtin recognition (exact forces before exact args)
                if let Some((b, b_args)) = peel_builtin_apply(term)
                    && b_args.len() == b.arity() as usize
                {
                    let mut lowered_args = Vec::with_capacity(b_args.len());
                    for a in b_args {
                        lowered_args.push(self.lower_non_tail(a)?);
                    }
                    let steps = (b.force_count() as u32) * 2 + (b.arity() as u32) * 2 + 1;
                    return Ok(IrExpr::SaturatedBuiltin {
                        builtin: b,
                        args: lowered_args,
                        steps,
                    });
                }

                // 1b. Self-call or Let-bound loop call recognition
                if let Term::Var(head_var) = head
                    && head_var.index >= 1
                    && head_var.index <= self.binding_count
                {
                    let target_abs = self.binding_count - head_var.index;
                    if let Some((_, lscope)) = self
                        .active_loops_by_self
                        .iter()
                        .rev()
                        .find(|&&(d, _)| d == target_abs)
                        .cloned()
                    {
                        let arg_offset = if lscope.comb.needs_self_arg() { 1 } else { 0 };
                        let self_arg_ok = if arg_offset == 1 {
                            args.first().is_some_and(|a0| {
                                matches!(a0, Term::Var(v2) if v2.index >= 1 && self.binding_count - v2.index == target_abs)
                            })
                        } else {
                            true
                        };
                        if self_arg_ok && args.len() >= arg_offset + lscope.arity {
                            let mut call_args = Vec::with_capacity(lscope.arity);
                            for a in &args[arg_offset..arg_offset + lscope.arity] {
                                call_args.push(self.lower_non_tail(a)?);
                            }
                            let mut trailing = Vec::with_capacity(args.len() - (arg_offset + lscope.arity));
                            for a in &args[arg_offset + lscope.arity..] {
                                trailing.push(self.lower_non_tail(a)?);
                            }
                            let steps =
                                lscope.comb.backedge_overhead() + 3 * (lscope.arity as u32);
                            let in_same_loop =
                                self.func_stack.last().unwrap().id == lscope.func_id;
                            let mut expr = if self.in_tail && trailing.is_empty() && in_same_loop {
                                IrExpr::LoopContinue {
                                    args: call_args,
                                    steps,
                                }
                            } else {
                                IrExpr::CallLoop {
                                    func_id: lscope.func_id,
                                    env_captures: Vec::new(),
                                    self_call: in_same_loop,
                                    args: call_args,
                                    steps,
                                }
                            };
                            for ta in trailing {
                                expr = IrExpr::Apply {
                                    func: Box::new(expr),
                                    arg: Box::new(ta),
                                };
                            }
                            return Ok(expr);
                        }
                    }

                    if let Some((_, lbind)) = self
                        .let_loops_by_abs_depth
                        .iter()
                        .rev()
                        .find(|&&(d, _)| d == target_abs)
                        .cloned()
                        && args.len() >= lbind.arity
                    {
                        let mut call_args = Vec::with_capacity(lbind.arity);
                        for a in &args[..lbind.arity] {
                            call_args.push(self.lower_non_tail(a)?);
                        }
                        let mut trailing = Vec::with_capacity(args.len() - lbind.arity);
                        for a in &args[lbind.arity..] {
                            trailing.push(self.lower_non_tail(a)?);
                        }
                        let top_idx = self.func_stack.len() - 1;
                        let env_captures = lbind
                            .capture_abs_depths
                            .iter()
                            .map(|&abs_d| self.resolve_var_in_func(top_idx, abs_d))
                            .collect();
                        let steps = 3 * (lbind.arity as u32);
                        let mut expr = IrExpr::CallLoop {
                            func_id: lbind.func_id,
                            env_captures,
                            self_call: false,
                            args: call_args,
                            steps,
                        };
                        for ta in trailing {
                            expr = IrExpr::Apply {
                                func: Box::new(expr),
                                arg: Box::new(ta),
                            };
                        }
                        return Ok(expr);
                    }
                }

                // 1c. Immediate saturated combinator application: [[[comb M] init0] ... init_{k-1}]
                if args.len() >= 2
                    && let Some((comb, under_self, arity)) =
                        self.try_detect_comb_parts(head, args[0])
                    && args.len() > arity
                {
                    let mut init_args = Vec::with_capacity(arity);
                    for a in &args[1..1 + arity] {
                        init_args.push(self.lower_non_tail(a)?);
                    }
                    let mut trailing = Vec::with_capacity(args.len() - (1 + arity));
                    for a in &args[1 + arity..] {
                        trailing.push(self.lower_non_tail(a)?);
                    }
                    let (loop_id, outer_captures, _) =
                        self.lower_comb_loop(comb, under_self, arity)?;
                    let steps = comb.entry_steps() + 3 * (arity as u32);
                    let mut expr = IrExpr::CallLoop {
                        func_id: loop_id,
                        env_captures: outer_captures,
                        self_call: false,
                        args: init_args,
                        steps,
                    };
                    for ta in trailing {
                        expr = IrExpr::Apply {
                            func: Box::new(expr),
                            arg: Box::new(ta),
                        };
                    }
                    return Ok(expr);
                }

                // 2. Immediate beta-reduction (`Let`-lifting): [[(lam x (lam y body)) a] b]
                let lam_count = count_leading_lams(head);
                if lam_count > 0 {
                    let n = lam_count.min(args.len());
                    enum PendingBinding {
                        None,
                        Comb(CombKind),
                        Packed(Vec<Option<CombKind>>),
                        LetLoop(LetLoopBinding),
                    }

                    let mut cur_term = head;
                    for _ in 0..n {
                        match cur_term {
                            Term::Lam { body, .. } => cur_term = body,
                            _ => unreachable!(),
                        }
                    }

                    // Lower all `n` RHS arguments in the OUTER scope before pushing bindings!
                    let mut lowered_rhs = Vec::with_capacity(n);
                    let mut pending_bindings = Vec::with_capacity(n);
                    for (i, arg) in args[..n].iter().enumerate() {
                        if let Some(ck) = self.detect_comb_ref(arg) {
                            lowered_rhs.push(self.lower_non_tail(arg)?);
                            pending_bindings.push(PendingBinding::Comb(ck));
                        } else if let Some((comb, under_self, arity)) =
                            self.try_detect_comb_loop_candidate(arg)
                            && all_occurrences_saturated(
                                cur_term,
                                n - i,
                                arity,
                                false,
                                true,
                                !self.keep_readback,
                            )
                        {
                            let (loop_id, _, capture_abs_depths) =
                                self.lower_comb_loop(comb, under_self, arity)?;
                            lowered_rhs.push(IrExpr::AddSteps {
                                steps: comb.entry_steps(),
                                inner: Box::new(IrExpr::Unit),
                            });
                            pending_bindings.push(PendingBinding::LetLoop(LetLoopBinding {
                                func_id: loop_id,
                                arity,
                                capture_abs_depths,
                            }));
                        } else if let Term::Constr { fields, .. } = arg {
                            let packed: Vec<Option<CombKind>> =
                                fields.iter().map(|f| self.detect_comb_ref(f)).collect();
                            lowered_rhs.push(self.lower_non_tail(arg)?);
                            if packed.iter().any(|c| c.is_some()) {
                                pending_bindings.push(PendingBinding::Packed(packed));
                            } else {
                                pending_bindings.push(PendingBinding::None);
                            }
                        } else {
                            lowered_rhs.push(self.lower_non_tail(arg)?);
                            pending_bindings.push(PendingBinding::None);
                        }
                    }
                    // Lower remaining trailing arguments (if `args.len() > n`) in outer scope too!
                    let mut trailing_args = Vec::with_capacity(args.len() - n);
                    for arg in &args[n..] {
                        trailing_args.push(self.lower_non_tail(arg)?);
                    }

                    let mut locals = Vec::with_capacity(n);
                    for pb in pending_bindings {
                        let abs_depth = self.binding_count;
                        let local = self.push_local();
                        match pb {
                            PendingBinding::Comb(ck) => {
                                self.comb_by_abs_depth.push((abs_depth, ck));
                            }
                            PendingBinding::Packed(fields) => {
                                self.packed_comb_by_abs_depth.push((abs_depth, fields));
                            }
                            PendingBinding::LetLoop(ll) => {
                                self.let_loops_by_abs_depth.push((abs_depth, ll));
                            }
                            PendingBinding::None => {}
                        }
                        locals.push(local);
                    }

                    let mut body_expr = if trailing_args.is_empty() {
                        self.lower_term(cur_term)?
                    } else {
                        self.lower_non_tail(cur_term)?
                    };
                    for _ in 0..n {
                        self.pop_binding();
                    }

                    for (local, rhs) in locals.into_iter().zip(lowered_rhs.into_iter()).rev() {
                        body_expr = IrExpr::Let {
                            local,
                            rhs: Box::new(rhs),
                            body: Box::new(body_expr),
                            steps: 3,
                        };
                    }

                    for arg in trailing_args {
                        body_expr = IrExpr::Apply {
                            func: Box::new(body_expr),
                            arg: Box::new(arg),
                        };
                    }
                    return Ok(body_expr);
                }

                // 3. General application chain
                let mut acc = self.lower_non_tail(head)?;
                for arg in args {
                    let arg_ir = self.lower_non_tail(arg)?;
                    acc = IrExpr::Apply {
                        func: Box::new(acc),
                        arg: Box::new(arg_ir),
                    };
                }
                Ok(acc)
            }
        }
    }

    fn lower_case_branch(
        &mut self,
        branch: &Term,
        field_combs: &[Option<CombKind>],
    ) -> Result<IrCaseBranch, EvalError> {
        let k = count_leading_lams(branch);
        if k == 0 {
            let fallback = self.lower_term(branch)?;
            return Ok(IrCaseBranch {
                direct: None,
                fallback,
            });
        }

        // 1. Lower the branch body ONCE into a FuncKind::CaseTarget(k) function.
        let mut cur = branch;
        for _ in 0..k {
            match cur {
                Term::Lam { body, .. } => cur = body,
                _ => unreachable!(),
            }
        }

        self.alloc_case_target(k);
        for j in 0..k {
            let abs_depth = self.binding_count;
            self.bind_param_at(j as LocalId);
            if let Some(Some(ck)) = field_combs.get(j) {
                self.comb_by_abs_depth.push((abs_depth, *ck));
            }
        }
        let body = self.lower_term(cur)?;
        for _ in 0..k {
            self.pop_binding();
        }
        let case_rel_indices = if self.keep_readback {
            let scope = self.func_stack.last().unwrap();
            let base = scope.base_binding_len;
            let mut rels = vec![0usize; scope.captures.len()];
            for &(abs_depth, slot) in &scope.capture_by_abs_depth {
                rels[slot as usize] = base - abs_depth;
            }
            rels
        } else {
            Vec::new()
        };
        let (target_id, captures) = self.finish_func(body, None);

        // Collect AST body pointers for each curried lambda layer if readback is enabled
        let mut lam_bodies: Vec<&Term> = Vec::new();
        if self.keep_readback {
            let mut b = branch;
            for _ in 0..k {
                match b {
                    Term::Lam { body, .. } => {
                        lam_bodies.push(body);
                        b = body;
                    }
                    _ => break,
                }
            }
        }

        // 2. Synthesize a tiny k-deep currying closure chain that forwards to `target_id`
        //    without duplicating `body` (handles rare runtime `fields_len != k`).
        let c = captures.len();
        let mut next_fn_id: Option<FuncId> = None;
        for i in (0..k).rev() {
            let fn_id = self.functions.len() as FuncId;
            let env_len = (c + i) as u32;
            let curry_body = match next_fn_id {
                None => {
                    let env_captures = (0..c).map(|j| VarRef::Env(j as u32)).collect();
                    let arg_vars = (c..c + i)
                        .map(|j| VarRef::Env(j as u32))
                        .chain(std::iter::once(VarRef::Local(0)))
                        .collect();
                    IrExpr::CallCaseTarget {
                        func_id: target_id,
                        env_captures,
                        arg_vars,
                    }
                }
                Some(child_id) => {
                    let child_captures = (0..c + i)
                        .map(|j| VarRef::Env(j as u32))
                        .chain(std::iter::once(VarRef::Local(0)))
                        .collect();
                    IrExpr::MakeClosure {
                        func_id: child_id,
                        captures: child_captures,
                    }
                }
            };
            let readback = if self.keep_readback {
                let mut rels: Vec<usize> = case_rel_indices.iter().map(|r| r + i).collect();
                for arg_j in 0..i {
                    rels.push(i - arg_j);
                }
                Some(ReadbackInfo {
                    ast_body: lam_bodies[i].clone(),
                    capture_rel_indices: rels,
                })
            } else {
                None
            };
            self.functions.push(Some(IrFunc {
                id: fn_id,
                kind: FuncKind::Closure,
                param: Some(0),
                env_len,
                num_locals: 1,
                body: curry_body,
                readback,
            }));
            next_fn_id = Some(fn_id);
        }

        let fallback = IrExpr::MakeClosure {
            func_id: next_fn_id.unwrap(),
            captures: captures.clone(),
        };

        Ok(IrCaseBranch {
            direct: Some(DirectCaseTarget {
                func_id: target_id,
                arity: k,
                captures,
            }),
            fallback,
        })
    }
}

fn detect_comb(term: &Term) -> Option<CombKind> {
    let Term::Lam { body, .. } = term else {
        return None;
    };
    let Term::Apply(left, right) = body.as_ref() else {
        return None;
    };
    if matches!(left.as_ref(), Term::Var(v) if v.index == 1)
        && matches!(right.as_ref(), Term::Var(v) if v.index == 1)
    {
        return Some(CombKind::SelfPass);
    }
    if is_z_half(left) && is_z_half(right) {
        return Some(CombKind::Z1);
    }
    if is_self_apply_lam(left) && is_z_half(right) {
        return Some(CombKind::Z2);
    }
    None
}

fn is_self_apply_lam(term: &Term) -> bool {
    let Term::Lam { body, .. } = term else {
        return false;
    };
    matches!(
        body.as_ref(),
        Term::Apply(a, b)
            if matches!(a.as_ref(), Term::Var(v) if v.index == 1)
                && matches!(b.as_ref(), Term::Var(v) if v.index == 1)
    )
}

fn is_z_half(term: &Term) -> bool {
    let Term::Lam { body, .. } = term else {
        return false;
    };
    let Term::Apply(f, vlam) = body.as_ref() else {
        return false;
    };
    if !matches!(f.as_ref(), Term::Var(v) if v.index == 2) {
        return false;
    }
    let Term::Lam { body: vbody, .. } = vlam.as_ref() else {
        return false;
    };
    let Term::Apply(xx, vvar) = vbody.as_ref() else {
        return false;
    };
    if !matches!(vvar.as_ref(), Term::Var(v) if v.index == 1) {
        return false;
    }
    matches!(
        xx.as_ref(),
        Term::Apply(x1, x2)
            if matches!(x1.as_ref(), Term::Var(v) if v.index == 2)
                && matches!(x2.as_ref(), Term::Var(v) if v.index == 2)
    )
}

fn mentions_var(term: &Term, target_rel: usize) -> bool {
    match term {
        Term::Var(v) => v.index == target_rel,
        Term::Constant(_) | Term::Error | Term::Builtin(_) => false,
        Term::Delay(inner) | Term::Force(inner) => mentions_var(inner, target_rel),
        Term::Lam { body, .. } => mentions_var(body, target_rel + 1),
        Term::Apply(f, a) => mentions_var(f, target_rel) || mentions_var(a, target_rel),
        Term::Constr { fields, .. } => fields.iter().any(|f| mentions_var(f, target_rel)),
        Term::Case {
            scrutinee,
            branches,
        } => {
            mentions_var(scrutinee, target_rel)
                || branches.iter().any(|b| mentions_var(b, target_rel))
        }
    }
}

fn all_occurrences_saturated(
    term: &Term,
    target_rel: usize,
    arity: usize,
    needs_self_arg: bool,
    allow_in_closures: bool,
    allow_case_with_var: bool,
) -> bool {
    match term {
        Term::Var(v) => v.index != target_rel,
        Term::Constant(_) | Term::Error | Term::Builtin(_) => true,
        Term::Delay(inner) => {
            if allow_in_closures {
                all_occurrences_saturated(
                    inner,
                    target_rel,
                    arity,
                    needs_self_arg,
                    true,
                    allow_case_with_var,
                )
            } else {
                !mentions_var(inner, target_rel)
            }
        }
        Term::Lam { body, .. } => {
            if allow_in_closures {
                all_occurrences_saturated(
                    body,
                    target_rel + 1,
                    arity,
                    needs_self_arg,
                    true,
                    allow_case_with_var,
                )
            } else {
                !mentions_var(body, target_rel + 1)
            }
        }
        Term::Constr { fields, .. } => fields.iter().all(|f| {
            all_occurrences_saturated(
                f,
                target_rel,
                arity,
                needs_self_arg,
                allow_in_closures,
                allow_case_with_var,
            )
        }),
        Term::Case {
            scrutinee,
            branches,
        } => {
            if !all_occurrences_saturated(
                scrutinee,
                target_rel,
                arity,
                needs_self_arg,
                allow_in_closures,
                allow_case_with_var,
            ) {
                return false;
            }
            if allow_in_closures {
                return branches.iter().all(|b| {
                    all_occurrences_saturated(
                        b,
                        target_rel,
                        arity,
                        needs_self_arg,
                        true,
                        allow_case_with_var,
                    )
                });
            }
            if branches.iter().any(|b| mentions_var(b, target_rel)) {
                if !allow_case_with_var {
                    return false;
                }
                for b in branches {
                    let k = count_leading_lams(b);
                    let mut cur = b;
                    for _ in 0..k {
                        if let Term::Lam { body, .. } = cur {
                            cur = body;
                        }
                    }
                    if !all_occurrences_saturated(
                        cur,
                        target_rel + k,
                        arity,
                        needs_self_arg,
                        false,
                        allow_case_with_var,
                    ) {
                        return false;
                    }
                }
            }
            true
        }
        Term::Force(inner) => {
            if let Some((b, args)) = peel_builtin_apply(inner) {
                if (b == Builtin::IfThenElse || b == Builtin::ChooseList)
                    && args.len() == 3
                    && let (Term::Delay(t1), Term::Delay(t2)) = (args[1], args[2])
                {
                    return all_occurrences_saturated(
                        args[0],
                        target_rel,
                        arity,
                        needs_self_arg,
                        allow_in_closures,
                        allow_case_with_var,
                    ) && all_occurrences_saturated(
                        t1,
                        target_rel,
                        arity,
                        needs_self_arg,
                        allow_in_closures,
                        allow_case_with_var,
                    ) && all_occurrences_saturated(
                        t2,
                        target_rel,
                        arity,
                        needs_self_arg,
                        allow_in_closures,
                        allow_case_with_var,
                    );
                }
            }
            all_occurrences_saturated(
                inner,
                target_rel,
                arity,
                needs_self_arg,
                allow_in_closures,
                allow_case_with_var,
            )
        }
        Term::Apply(_, _) => {
            let (head, args) = peel_apply_spine(term);
            if let Term::Var(v) = head
                && v.index == target_rel
            {
                let arg_off = if needs_self_arg { 1 } else { 0 };
                if arg_off == 1 {
                    let Some(Term::Var(v2)) = args.first().copied() else {
                        return false;
                    };
                    if v2.index != target_rel {
                        return false;
                    }
                }
                if args.len() < arg_off + arity {
                    return false;
                }
                return args[arg_off..].iter().all(|a| {
                    all_occurrences_saturated(
                        a,
                        target_rel,
                        arity,
                        needs_self_arg,
                        allow_in_closures,
                        allow_case_with_var,
                    )
                });
            }

            let lam_count = count_leading_lams(head);
            if lam_count > 0 {
                let n = lam_count.min(args.len());
                if !args.iter().all(|a| {
                    all_occurrences_saturated(
                        a,
                        target_rel,
                        arity,
                        needs_self_arg,
                        allow_in_closures,
                        allow_case_with_var,
                    )
                }) {
                    return false;
                }
                let mut cur = head;
                for _ in 0..n {
                    if let Term::Lam { body, .. } = cur {
                        cur = body;
                    }
                }
                if lam_count == n || allow_in_closures {
                    return all_occurrences_saturated(
                        cur,
                        target_rel + n,
                        arity,
                        needs_self_arg,
                        allow_in_closures,
                        allow_case_with_var,
                    );
                } else {
                    return !mentions_var(cur, target_rel + n);
                }
            }

            all_occurrences_saturated(
                head,
                target_rel,
                arity,
                needs_self_arg,
                allow_in_closures,
                allow_case_with_var,
            ) && args.iter().all(|a| {
                all_occurrences_saturated(
                    a,
                    target_rel,
                    arity,
                    needs_self_arg,
                    allow_in_closures,
                    allow_case_with_var,
                )
            })
        }
    }
}

fn peel_apply_spine<'a>(mut term: &'a Term) -> (&'a Term, Vec<&'a Term>) {
    let mut args = Vec::new();
    while let Term::Apply(f, a) = term {
        args.push(&**a);
        term = f;
    }
    args.reverse();
    (term, args)
}

fn count_leading_lams(mut term: &Term) -> usize {
    let mut count = 0;
    while let Term::Lam { body, .. } = term {
        count += 1;
        term = body;
    }
    count
}

/// Checks if `term` is `Force^k(Builtin(b))` applied to `args`, where `k == b.force_count()`.
fn peel_builtin_apply<'a>(term: &'a Term) -> Option<(Builtin, Vec<&'a Term>)> {
    let (head, args) = peel_apply_spine(term);
    let mut forces = 0u8;
    let mut cur = head;
    while let Term::Force(inner) = cur {
        forces = forces.saturating_add(1);
        cur = inner;
    }
    if let Term::Builtin(b) = cur
        && forces == b.force_count()
        && args.len() <= b.arity() as usize
    {
        Some((*b, args))
    } else {
        None
    }
}

pub fn lower_program(prog: &Program) -> Result<IrModule, EvalError> {
    lower_program_on_large_stack(prog, false)
}

pub fn lower_program_with_readback(prog: &Program) -> Result<IrModule, EvalError> {
    lower_program_on_large_stack(prog, true)
}

/// `lower_term` recurses along let/Apply chains that generated programs
/// nest thousands deep, overflowing default 2 MiB test-thread stacks;
/// run the lowering on a dedicated 64 MiB-stack thread.
fn lower_program_on_large_stack(
    prog: &Program,
    keep_readback: bool,
) -> Result<IrModule, EvalError> {
    // wasm32 has no threads; the host links a large stack instead.
    #[cfg(target_arch = "wasm32")]
    {
        return lower_program_impl(prog, keep_readback);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        const STACK_BYTES: usize = 64 * 1024 * 1024;
        return std::thread::scope(|scope| {
            match std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || lower_program_impl(prog, keep_readback))
            {
                Ok(handle) => match handle.join() {
                    Ok(result) => result,
                    Err(panic) => std::panic::resume_unwind(panic),
                },
                Err(e) => Err(EvalError::TypeError(format!(
                    "cannot spawn IR lowering thread: {e}"
                ))),
            }
        });
    }
}

fn lower_program_impl(prog: &Program, keep_readback: bool) -> Result<IrModule, EvalError> {
    let mut lowerer = Lowerer::new(keep_readback);
    let entry = lowerer.alloc_func(FuncKind::Entry, false);
    let body = lowerer.lower_term(&prog.term)?;
    lowerer.finish_func(body, None);
    let functions = lowerer
        .functions
        .into_iter()
        .map(|f| f.expect("all functions finalized"))
        .collect();
    Ok(IrModule {
        functions,
        entry,
        constants: lowerer.constants,
    })
}

impl fmt::Display for IrModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "; CCIR Module ({} functions, {} constants, entry=fn{})", self.functions.len(), self.constants.len(), self.entry)?;
        for func in &self.functions {
            writeln!(
                f,
                "fn{}({:?}, env_len={}, locals={}, param={:?}):",
                func.id, func.kind, func.env_len, func.num_locals, func.param
            )?;
            writeln!(f, "  {:?}", func.body)?;
        }
        Ok(())
    }
}

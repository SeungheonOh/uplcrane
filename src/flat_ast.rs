use num_traits::ToPrimitive;

use crate::ast::{Builtin, Constant, Name, Program, Term, Version};
use crate::flat::{BitReader, FlatError, decode_constant_value, decode_flat_type};
use crate::runtime::{MAX_FIXNUM, MIN_FIXNUM};

pub type NodeId = u32;

#[derive(Debug, Clone, Copy)]
pub enum FlatNode {
    Var(u32),
    Delay(NodeId),
    Lam(NodeId),
    Apply(NodeId, NodeId),
    Force(NodeId),
    Fixnum(i64),
    Bool(bool),
    Unit,
    Const(u32),
    Error,
    Builtin(Builtin),
    Constr { tag: u64, start: u32, len: u32 },
    Case { scrutinee: NodeId, start: u32, len: u32 },
}

#[derive(Debug, Clone)]
pub struct FlatAst {
    pub version: Version,
    pub nodes: Vec<FlatNode>,
    pub node_end: Vec<u32>,
    pub children: Vec<NodeId>,
    pub constants: Vec<Constant>,
}

impl FlatAst {
    pub fn from_program(prog: &Program) -> Self {
        let mut ast = Self {
            version: prog.version,
            nodes: Vec::with_capacity(256),
            node_end: Vec::with_capacity(256),
            children: Vec::new(),
            constants: Vec::new(),
        };
        ast.push_term(&prog.term);
        ast
    }

    fn push_term(&mut self, term: &Term) -> NodeId {
        let idx = self.nodes.len() as NodeId;
        self.nodes.push(FlatNode::Unit);
        self.node_end.push(0);
        let node = match term {
            Term::Var(name) => FlatNode::Var(name.index as u32),
            Term::Delay(inner) => {
                let c = self.push_term(inner);
                FlatNode::Delay(c)
            }
            Term::Lam { body, .. } => {
                let c = self.push_term(body);
                FlatNode::Lam(c)
            }
            Term::Apply(f, a) => {
                let fi = self.push_term(f);
                let ai = self.push_term(a);
                FlatNode::Apply(fi, ai)
            }
            Term::Force(inner) => {
                let c = self.push_term(inner);
                FlatNode::Force(c)
            }
            Term::Error => FlatNode::Error,
            Term::Builtin(b) => FlatNode::Builtin(*b),
            Term::Constant(c) => match c {
                Constant::Integer(n) => {
                    if let Some(small) = n.to_i64()
                        && (MIN_FIXNUM..=MAX_FIXNUM).contains(&small)
                    {
                        FlatNode::Fixnum(small)
                    } else {
                        let cid = self.constants.len() as u32;
                        self.constants.push(c.clone());
                        FlatNode::Const(cid)
                    }
                }
                Constant::Bool(b) => FlatNode::Bool(*b),
                Constant::Unit => FlatNode::Unit,
                _ => {
                    let cid = self.constants.len() as u32;
                    self.constants.push(c.clone());
                    FlatNode::Const(cid)
                }
            },
            Term::Constr { tag, fields } => {
                let mut ids = Vec::with_capacity(fields.len());
                for f in fields {
                    ids.push(self.push_term(f));
                }
                let start = self.children.len() as u32;
                let len = ids.len() as u32;
                self.children.extend_from_slice(&ids);
                FlatNode::Constr {
                    tag: *tag,
                    start,
                    len,
                }
            }
            Term::Case {
                scrutinee,
                branches,
            } => {
                let s = self.push_term(scrutinee);
                let mut ids = Vec::with_capacity(branches.len());
                for br in branches {
                    ids.push(self.push_term(br));
                }
                let start = self.children.len() as u32;
                let len = ids.len() as u32;
                self.children.extend_from_slice(&ids);
                FlatNode::Case {
                    scrutinee: s,
                    start,
                    len,
                }
            }
        };
        self.nodes[idx as usize] = node;
        self.node_end[idx as usize] = self.nodes.len() as u32;
        idx
    }

    pub fn to_term(&self, id: NodeId) -> Term {
        match self.nodes[id as usize] {
            FlatNode::Var(idx) => Term::Var(Name::debruijn(idx as usize)),
            FlatNode::Delay(inner) => Term::Delay(Box::new(self.to_term(inner))),
            FlatNode::Lam(body) => Term::Lam {
                param: String::from("_"),
                body: Box::new(self.to_term(body)),
            },
            FlatNode::Apply(f, a) => {
                Term::Apply(Box::new(self.to_term(f)), Box::new(self.to_term(a)))
            }
            FlatNode::Force(inner) => Term::Force(Box::new(self.to_term(inner))),
            FlatNode::Fixnum(n) => Term::Constant(Constant::Integer(n.into())),
            FlatNode::Bool(b) => Term::Constant(Constant::Bool(b)),
            FlatNode::Unit => Term::Constant(Constant::Unit),
            FlatNode::Const(cid) => Term::Constant(self.constants[cid as usize].clone()),
            FlatNode::Error => Term::Error,
            FlatNode::Builtin(b) => Term::Builtin(b),
            FlatNode::Constr { tag, start, len } => {
                let slice = &self.children[start as usize..(start + len) as usize];
                let fields = slice.iter().map(|&c| self.to_term(c)).collect();
                Term::Constr { tag, fields }
            }
            FlatNode::Case {
                scrutinee,
                start,
                len,
            } => {
                let slice = &self.children[start as usize..(start + len) as usize];
                let branches = slice.iter().map(|&b| self.to_term(b)).collect();
                Term::Case {
                    scrutinee: Box::new(self.to_term(scrutinee)),
                    branches,
                }
            }
        }
    }

    /// Scans `nodes[body_id .. node_end[body_id]]` in a single linear pass to collect
    /// deduplicated 1-based outer De Bruijn indices relative to the enclosing `Lam` (`init_depth = 1`)
    /// or `Delay` (`init_depth = 0`).
    #[inline]
    pub fn free_vars(
        &self,
        body_id: NodeId,
        init_depth: u32,
        lam_ends_buf: &mut Vec<u32>,
        out: &mut Vec<u32>,
    ) {
        lam_ends_buf.clear();
        out.clear();
        let end = self.node_end[body_id as usize];
        let mut i = body_id;
        while i < end {
            while let Some(&lam_end) = lam_ends_buf.last() {
                if i >= lam_end {
                    lam_ends_buf.pop();
                } else {
                    break;
                }
            }
            match self.nodes[i as usize] {
                FlatNode::Var(db) => {
                    let depth = init_depth + lam_ends_buf.len() as u32;
                    if db > depth {
                        let rel = db - depth;
                        if !out.contains(&rel) {
                            out.push(rel);
                        }
                    }
                }
                FlatNode::Lam(_) => {
                    lam_ends_buf.push(self.node_end[i as usize]);
                }
                _ => {}
            }
            i += 1;
        }
    }
}

pub fn decode_flat_ast(bytes: &[u8]) -> Result<FlatAst, FlatError> {
    let mut reader = BitReader::new(bytes);
    let major = reader.read_varuint_u64()? as u32;
    let minor = reader.read_varuint_u64()? as u32;
    let patch = reader.read_varuint_u64()? as u32;
    let est_nodes = (bytes.len() * 2).max(64);
    let mut ast = FlatAst {
        version: Version(major, minor, patch),
        nodes: Vec::with_capacity(est_nodes),
        node_end: Vec::with_capacity(est_nodes),
        children: Vec::with_capacity(64),
        constants: Vec::with_capacity(32),
    };
    decode_ast_node(&mut reader, &mut ast)?;
    reader.skip_filler()?;
    Ok(ast)
}

fn decode_ast_node(r: &mut BitReader<'_>, ast: &mut FlatAst) -> Result<NodeId, FlatError> {
    let idx = ast.nodes.len() as NodeId;
    let tag = r.read_bits(4)? as u8;
    ast.nodes.push(FlatNode::Unit);
    ast.node_end.push(0);
    let node = match tag {
        0 => {
            let db = r.read_varuint_u64()? as u32;
            if db == 0 {
                return Err(FlatError::new("De Bruijn index 0 is invalid"));
            }
            FlatNode::Var(db)
        }
        1 => {
            let c = decode_ast_node(r, ast)?;
            FlatNode::Delay(c)
        }
        2 => {
            let c = decode_ast_node(r, ast)?;
            FlatNode::Lam(c)
        }
        3 => {
            let f = decode_ast_node(r, ast)?;
            let a = decode_ast_node(r, ast)?;
            FlatNode::Apply(f, a)
        }
        4 => {
            let ty = decode_flat_type(r)?;
            match ty {
                crate::ast::Type::Integer => match r.read_int_or_fixnum()? {
                    Ok(small) => FlatNode::Fixnum(small),
                    Err(big) => {
                        let cid = ast.constants.len() as u32;
                        ast.constants.push(Constant::Integer(big));
                        FlatNode::Const(cid)
                    }
                },
                crate::ast::Type::Bool => FlatNode::Bool(r.read_bit()?),
                crate::ast::Type::Unit => FlatNode::Unit,
                other => {
                    let c = decode_constant_value(r, &other)?;
                    let cid = ast.constants.len() as u32;
                    ast.constants.push(c);
                    FlatNode::Const(cid)
                }
            }
        }
        5 => {
            let c = decode_ast_node(r, ast)?;
            FlatNode::Force(c)
        }
        6 => FlatNode::Error,
        7 => {
            let btag = r.read_bits(7)? as u8;
            let b = if btag == 127 {
                let ext = r.read_varuint_u64()?;
                let ext_id = u32::try_from(ext).map_err(|_| {
                    FlatError::new(format!("extended builtin ext_id {ext} out of range"))
                })?;
                Builtin::from_ext_id(ext_id).ok_or_else(|| {
                    FlatError::new(format!("unknown extended builtin ext_id {ext_id}"))
                })?
            } else {
                Builtin::from_flat_tag(btag)
                    .ok_or_else(|| FlatError::new(format!("unknown builtin flat tag {btag}")))?
            };
            FlatNode::Builtin(b)
        }
        8 => {
            let ctor_tag = r.read_varuint_u64()?;
            let mut ids = Vec::new();
            while r.read_bit()? {
                ids.push(decode_ast_node(r, ast)?);
            }
            let start = ast.children.len() as u32;
            let len = ids.len() as u32;
            ast.children.extend_from_slice(&ids);
            FlatNode::Constr {
                tag: ctor_tag,
                start,
                len,
            }
        }
        9 => {
            let scrutinee = decode_ast_node(r, ast)?;
            let mut ids = Vec::new();
            while r.read_bit()? {
                ids.push(decode_ast_node(r, ast)?);
            }
            let start = ast.children.len() as u32;
            let len = ids.len() as u32;
            ast.children.extend_from_slice(&ids);
            FlatNode::Case {
                scrutinee,
                start,
                len,
            }
        }
        other => return Err(FlatError::new(format!("unknown term flat tag {other}"))),
    };
    ast.nodes[idx as usize] = node;
    ast.node_end[idx as usize] = ast.nodes.len() as u32;
    Ok(idx)
}

//! Lowering the checked tree to YIR (part 16 §16.1, YEV-CMP-01).
//!
//! What this reaches today, and nothing more: a function whose parameters and return type are
//! written and name `Int64`, `Bool`, `Float64` or `Unit`; integer, float and boolean literals;
//! `+ - * /` on `Int64`; `==` and `<` on `Int64`; `>` written as the `<` it means; `print`; a call
//! to a function of the module; `return`; `let`; and `if`/`else`. The statements of the file become
//! `main`. Everything else is refused at the place it appears, with the code [`NOT_LOWERED`] and
//! the construct named, rather than lowered into something that does not mean what the source says:
//! a construct accepted by the checker and dropped by the lowering is the defect this stage exists
//! to avoid.
//!
//! The reference is the interpreter (part 16 §16.3, YEV-CMP-05): every program this reaches is run
//! both ways and the two outputs are compared, so a lowering that answers something else fails the
//! comparison rather than becoming the new expectation.

use std::collections::HashMap;

use crate::ast::{
    BinOp, BindKind, ElseBranch, Expr, FnDecl, Item, Program, Stmt, TypeSyntax, UnOp,
};
use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;
use crate::yir::{Block, BlockId, Constant, Function, Inst, Module, Op, Type, ValueId};

/// The code of a construct the lowering does not reach yet.
pub const NOT_LOWERED: &str = "YEV5016";

/// A construct the lowering does not reach, with the place it appears.
fn not_lowered(what: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Lower,
        NOT_LOWERED,
        format!(
            "`{what}` is not lowered to YIR yet: the lowering reaches a function whose parameters and return type name Int64, Bool, Float64 or Unit, integer, float and boolean literals, + - * / and == and < on Int64, print, a call to a function of the module, return, let, and if"
        ),
        span,
    )
}

/// What a name is bound to: its value, its type, and whether a later statement may change it.
#[derive(Clone, Copy, Debug)]
struct Binding {
    value: ValueId,
    ty: Type,
    mutable: bool,
}

/// A function's name, the types of its parameters and the type it returns.
#[derive(Clone, Debug)]
struct Signature {
    name: String,
    params: Vec<Type>,
    result: Type,
}

/// Lower a whole program to one YIR module.
pub fn lower(program: &Program) -> Result<Module, Diagnostic> {
    let mut signatures: Vec<Signature> = Vec::new();
    let mut main_declared: Option<Span> = None;
    for item in &program.items {
        if let Item::Fn(decl) = item {
            if decl.name == "main" {
                main_declared = Some(decl.name_span);
            }
            signatures.push(signature(decl)?);
        }
    }
    let statements: Vec<&Stmt> = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Stmt(statement) => Some(statement),
            _ => None,
        })
        .collect();
    let mut functions: Vec<Function> = Vec::new();
    for item in &program.items {
        match item {
            Item::Fn(decl) => functions.push(lower_function(decl, &signatures)?),
            Item::Stmt(_) => {}
            other => return Err(not_lowered(item_name(other), item_span(other))),
        }
    }
    if !statements.is_empty() {
        if let Some(span) = main_declared {
            return Err(not_lowered(
                "a function named main beside statements of the file, which would both be main",
                span,
            ));
        }
        functions.push(lower_main(&statements, &signatures)?);
    }
    Ok(Module { functions })
}

/// What an item is called in a refusal.
fn item_name(item: &Item) -> &'static str {
    match item {
        Item::Import(_) => "import",
        Item::Fn(_) => "fn",
        Item::Enum(_) => "enum",
        Item::Struct(_) => "struct",
        Item::Extension(_) => "extension",
        Item::Trait(_) => "trait",
        Item::Stmt(_) => "statement",
        Item::Macro(_) => "macro",
    }
}

/// Where an item is written.
fn item_span(item: &Item) -> Span {
    match item {
        Item::Import(decl) => decl.span,
        Item::Fn(decl) => decl.span,
        Item::Enum(decl) => decl.span,
        Item::Struct(decl) => decl.span,
        Item::Extension(decl) => decl.span,
        Item::Trait(decl) => decl.span,
        Item::Stmt(statement) => statement.span(),
        Item::Macro(decl) => decl.span,
    }
}

/// The type a written type names, when YIR has it.
fn yir_type(syntax: &TypeSyntax) -> Option<Type> {
    if syntax.borrow.is_some()
        || syntax.tuple.is_some()
        || syntax.length.is_some()
        || syntax.output.is_some()
        || syntax.optional
        || !syntax.args.is_empty()
    {
        return None;
    }
    match syntax.name.as_str() {
        "Int64" | "Int" => Some(Type::I64),
        "Float64" | "Float" => Some(Type::F64),
        "Bool" => Some(Type::Bool),
        "Unit" => Some(Type::Unit),
        _ => None,
    }
}

/// A function's signature, refusing what YIR cannot carry.
fn signature(decl: &FnDecl) -> Result<Signature, Diagnostic> {
    if decl.asynchronous {
        return Err(not_lowered("an async function", decl.name_span));
    }
    if !decl.type_params.is_empty() {
        return Err(not_lowered("a generic function", decl.name_span));
    }
    if !decl.where_clauses.is_empty() {
        return Err(not_lowered("a `where` clause", decl.name_span));
    }
    if !decl.requires.is_empty() {
        return Err(not_lowered("a `requires` clause", decl.name_span));
    }
    if !decl.ensures.is_empty() {
        return Err(not_lowered("an `ensures` clause", decl.name_span));
    }
    let mut params = Vec::new();
    for param in &decl.params {
        let Some(annotation) = &param.annotation else {
            return Err(not_lowered(
                &format!("a parameter `{}` with no written type", param.name),
                param.span,
            ));
        };
        let Some(ty) = yir_type(annotation) else {
            return Err(not_lowered(
                &format!("a parameter of type `{}`", annotation.name),
                annotation.span,
            ));
        };
        params.push(ty);
    }
    let result = match &decl.return_type {
        Some(annotation) => match yir_type(annotation) {
            Some(ty) => ty,
            None => {
                return Err(not_lowered(
                    &format!("a result of type `{}`", annotation.name),
                    annotation.span,
                ))
            }
        },
        None => Type::Unit,
    };
    Ok(Signature {
        name: decl.name.clone(),
        params,
        result,
    })
}

/// One function's body, being turned into blocks.
struct Body<'a> {
    signatures: &'a [Signature],
    blocks: Vec<Block>,
    next_block: u32,
    next_value: u32,
    /// The names bound so far, innermost scope last: a `let` in a branch is a binding of that
    /// branch, and the name it shadows keeps its value on the path that did not take the branch.
    locals: Vec<HashMap<String, Binding>>,
    current: usize,
    terminated: bool,
}

impl<'a> Body<'a> {
    fn new(signatures: &'a [Signature]) -> Self {
        Body {
            signatures,
            blocks: vec![Block {
                id: BlockId(0),
                insts: Vec::new(),
            }],
            next_block: 1,
            next_value: 0,
            locals: vec![HashMap::new()],
            current: 0,
            terminated: false,
        }
    }

    /// Open a scope.
    fn push_scope(&mut self) {
        self.locals.push(HashMap::new());
    }

    /// Close the innermost scope, with every name it bound.
    fn pop_scope(&mut self) {
        self.locals.pop();
    }

    /// Bind a name in the innermost scope.
    fn bind(&mut self, name: String, value: ValueId, ty: Type, mutable: bool) {
        self.locals
            .last_mut()
            .expect("the body has a scope")
            .insert(name, Binding { value, ty, mutable });
    }

    /// Bind a name where it is already bound, and in the innermost scope otherwise.
    fn set(&mut self, name: &str, value: ValueId, ty: Type, mutable: bool) {
        for scope in self.locals.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                *binding = Binding { value, ty, mutable };
                return;
            }
        }
        self.bind(name.to_string(), value, ty, mutable);
    }

    /// What a name is bound to, innermost binding first.
    fn lookup(&self, name: &str) -> Option<Binding> {
        self.locals
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    /// Change what a mutable name is bound to.
    fn assign(&mut self, name: &str, value: ValueId, span: Span) -> Result<(), Diagnostic> {
        for scope in self.locals.iter_mut().rev() {
            if let Some(binding) = scope.get_mut(name) {
                if !binding.mutable {
                    return Err(not_lowered(
                        &format!("an assignment to `{name}`, which is not a `var`"),
                        span,
                    ));
                }
                binding.value = value;
                return Ok(());
            }
        }
        Err(not_lowered(
            &format!("an assignment to `{name}`, which no `var` in scope binds"),
            span,
        ))
    }

    /// A number for a new value.
    fn value(&mut self) -> ValueId {
        let value = ValueId(self.next_value);
        self.next_value += 1;
        value
    }

    /// A number for a block that will be opened later.
    fn reserve_block(&mut self) -> BlockId {
        let id = BlockId(self.next_block);
        self.next_block += 1;
        id
    }

    /// Start writing into a block.
    fn open_block(&mut self, id: BlockId) {
        self.blocks.push(Block {
            id,
            insts: Vec::new(),
        });
        self.current = self.blocks.len() - 1;
        self.terminated = false;
    }

    /// Add an instruction to the block being written.
    fn emit(&mut self, inst: Inst) {
        self.blocks[self.current].insts.push(inst);
    }

    /// End the block being written.
    fn terminate(&mut self, inst: Inst) {
        self.emit(inst);
        self.terminated = true;
    }

    /// Lower a list of statements into the block being written.
    fn lower_block(&mut self, statements: &[Stmt]) -> Result<(), Diagnostic> {
        for statement in statements {
            self.lower_statement(statement)?;
        }
        Ok(())
    }

    fn lower_statement(&mut self, statement: &Stmt) -> Result<(), Diagnostic> {
        if self.terminated {
            return Err(not_lowered(
                "a statement after one that ends the block",
                statement.span(),
            ));
        }
        match statement {
            Stmt::Let {
                kind, name, value, ..
            } => {
                let lowered = self.lower_expression(value)?;
                let ty = self.type_of(value).unwrap_or(Type::Unit);
                self.bind(name.clone(), lowered, ty, *kind == BindKind::Var);
                Ok(())
            }
            Stmt::Assign {
                name, value, span, ..
            } => {
                let lowered = self.lower_expression(value)?;
                self.assign(name, lowered, *span)
            }
            Stmt::While { cond, body, .. } => self.lower_while(cond, body, statement.span()),
            Stmt::Expr(expression) => {
                self.lower_expression(expression)?;
                Ok(())
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => self.lower_if(cond, then_branch, else_branch.as_ref()),
            Stmt::Return { value, .. } => {
                let value = match value {
                    Some(expression) => Some(self.lower_expression(expression)?),
                    None => None,
                };
                self.terminate(Inst::Return { value });
                Ok(())
            }
            other => Err(not_lowered(statement_name(other), other.span())),
        }
    }

    fn lower_if(
        &mut self,
        cond: &Expr,
        then_branch: &[Stmt],
        else_branch: Option<&ElseBranch>,
    ) -> Result<(), Diagnostic> {
        let condition = self.lower_expression(cond)?;
        let then_block = self.reserve_block();
        let else_block = else_branch.map(|_| self.reserve_block());
        let join = self.reserve_block();
        let else_target = else_block.unwrap_or(join);
        self.terminate(Inst::Branch {
            cond: condition,
            then_block,
            else_block: else_target,
        });
        let mut reaches_join = false;
        self.open_block(then_block);
        self.push_scope();
        self.lower_block(then_branch)?;
        self.pop_scope();
        if !self.terminated {
            self.terminate(Inst::Jump { target: join });
            reaches_join = true;
        }
        if let Some(else_branch) = else_branch {
            self.open_block(else_block.expect("reserved above"));
            self.push_scope();
            match else_branch {
                ElseBranch::Block(statements) => self.lower_block(statements)?,
                ElseBranch::If(statement) => self.lower_statement(statement)?,
            }
            self.pop_scope();
            if !self.terminated {
                self.terminate(Inst::Jump { target: join });
                reaches_join = true;
            }
        } else {
            reaches_join = true;
        }
        if reaches_join {
            self.open_block(join);
        }
        Ok(())
    }

    /// `while (cond) { body }`: the names the body changes are carried by a `phi` in the header,
    /// one incoming value from before the loop and one from the end of the body.
    fn lower_while(&mut self, cond: &Expr, body: &[Stmt], span: Span) -> Result<(), Diagnostic> {
        let mut assigned: Vec<String> = Vec::new();
        for statement in body {
            self.assigned_in(statement, &mut assigned)?;
        }
        let preheader = self.blocks[self.current].id;
        let header = self.reserve_block();
        let body_block = self.reserve_block();
        let exit = self.reserve_block();
        // A copy in the preheader for each name the loop carries, so the phi's incoming value is
        // defined in the block it comes from wherever the value was made.
        let mut carried: Vec<(String, Type, ValueId)> = Vec::new();
        for name in &assigned {
            let Some(binding) = self.lookup(name) else {
                return Err(not_lowered(
                    &format!("an assignment to `{name}`, which no `var` in scope binds"),
                    span,
                ));
            };
            if !binding.mutable {
                return Err(not_lowered(
                    &format!("an assignment to `{name}`, which is not a `var`"),
                    span,
                ));
            }
            let copy = self.value();
            self.emit(Inst::Copy {
                dst: copy,
                value: binding.value,
            });
            carried.push((name.clone(), binding.ty, copy));
        }
        self.terminate(Inst::Jump { target: header });
        self.open_block(header);
        let header_index = self.current;
        let mut at_exit: Vec<(String, Type, ValueId)> = Vec::new();
        for (name, ty, incoming) in &carried {
            let dst = self.value();
            self.emit(Inst::Phi {
                dst,
                ty: *ty,
                incoming: vec![(preheader, *incoming), (body_block, *incoming)],
            });
            self.set(name, dst, *ty, true);
            at_exit.push((name.clone(), *ty, dst));
        }
        let condition = self.lower_expression(cond)?;
        self.terminate(Inst::Branch {
            cond: condition,
            then_block: body_block,
            else_block: exit,
        });
        self.open_block(body_block);
        self.push_scope();
        self.lower_block(body)?;
        self.pop_scope();
        if !self.terminated {
            self.terminate(Inst::Jump { target: header });
        }
        for (position, (name, _, _)) in carried.iter().enumerate() {
            let binding = self
                .lookup(name)
                .expect("a carried name stays bound for the whole loop");
            let insts = &mut self.blocks[header_index].insts;
            if let Inst::Phi { incoming, .. } = &mut insts[position] {
                incoming[1].1 = binding.value;
            }
        }
        self.open_block(exit);
        for (name, ty, dst) in at_exit {
            self.set(&name, dst, ty, true);
        }
        Ok(())
    }

    /// The names a statement changes, refusing what a loop cannot carry yet.
    fn assigned_in(&self, statement: &Stmt, out: &mut Vec<String>) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Assign { name, .. } => {
                if !out.contains(name) {
                    out.push(name.clone());
                }
                Ok(())
            }
            Stmt::While { .. } | Stmt::For { .. } | Stmt::Loop { .. } => {
                Err(not_lowered("a loop inside a loop", statement.span()))
            }
            Stmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                let mut under: Vec<String> = Vec::new();
                for inner in then_branch {
                    self.assigned_in(inner, &mut under)?;
                }
                if let Some(branch) = else_branch {
                    match branch {
                        ElseBranch::Block(statements) => {
                            for inner in statements {
                                self.assigned_in(inner, &mut under)?;
                            }
                        }
                        ElseBranch::If(inner) => self.assigned_in(inner, &mut under)?,
                    }
                }
                if under.is_empty() {
                    Ok(())
                } else {
                    Err(not_lowered(
                        "an assignment under a branch inside a loop, which needs a phi at the branch's join",
                        statement.span(),
                    ))
                }
            }
            Stmt::Block { .. } => Err(not_lowered("a block inside a loop", statement.span())),
            _ => Ok(()),
        }
    }

    fn lower_expression(&mut self, expression: &Expr) -> Result<ValueId, Diagnostic> {
        match expression {
            Expr::Int(value, span) => {
                let Ok(value) = i64::try_from(*value) else {
                    return Err(not_lowered("an integer literal outside Int64", *span));
                };
                Ok(self.constant(Constant::Int(value)))
            }
            Expr::Float(value, _) => Ok(self.constant(Constant::Float(*value))),
            Expr::Bool(value, _) => Ok(self.constant(Constant::Bool(*value))),
            Expr::Var { name, span } => match self.lookup(name) {
                Some(binding) => Ok(binding.value),
                None => Err(not_lowered(
                    &format!("the name `{name}`, which is not a `let` this block lowered"),
                    *span,
                )),
            },
            Expr::Unary { op, operand, span } => match op {
                UnOp::Neg => {
                    let value = self.lower_expression(operand)?;
                    if self.type_of(operand) != Some(Type::I64) {
                        return Err(not_lowered(
                            "a `-` on something that is not an Int64",
                            *span,
                        ));
                    }
                    let zero = self.constant(Constant::Int(0));
                    Ok(self.binary(Op::Sub, zero, value))
                }
                UnOp::Not => Err(not_lowered("a `!`", *span)),
            },
            Expr::Binary { op, lhs, rhs, span } => {
                let left = self.lower_expression(lhs)?;
                let right = self.lower_expression(rhs)?;
                if self.type_of(lhs) != Some(Type::I64) || self.type_of(rhs) != Some(Type::I64) {
                    return Err(not_lowered(
                        &format!("`{}` on something that is not an Int64", op.symbol()),
                        *span,
                    ));
                }
                let instruction = match op {
                    BinOp::Add => Op::Add,
                    BinOp::Sub => Op::Sub,
                    BinOp::Mul => Op::Mul,
                    BinOp::Div => Op::Div,
                    BinOp::Eq => Op::Eq,
                    BinOp::Lt => Op::Lt,
                    // `a > b` is `b < a`, and YIR carries one order.
                    BinOp::Gt => return Ok(self.binary(Op::Lt, right, left)),
                    other => return Err(not_lowered(&format!("`{}`", other.symbol()), *span)),
                };
                Ok(self.binary(instruction, left, right))
            }
            Expr::Call {
                callee, args, span, ..
            } => {
                let mut lowered = Vec::new();
                for arg in args {
                    if arg.name.is_some() {
                        return Err(not_lowered("a named argument", *span));
                    }
                    lowered.push(self.lower_expression(&arg.value)?);
                }
                if callee == "print" {
                    let dst = self.value();
                    self.emit(Inst::Print { values: lowered });
                    self.emit(Inst::Const {
                        dst,
                        value: Constant::Unit,
                    });
                    return Ok(dst);
                }
                let Some(signature) = self.signatures.iter().find(|other| &other.name == callee)
                else {
                    return Err(not_lowered(
                        &format!("a call to `{callee}`, which this module does not declare"),
                        *span,
                    ));
                };
                if signature.params.len() != lowered.len() {
                    return Err(not_lowered(
                        &format!(
                            "a call to `{callee}` with {} arguments, where it takes {}",
                            lowered.len(),
                            signature.params.len()
                        ),
                        *span,
                    ));
                }
                let dst = self.value();
                self.emit(Inst::Call {
                    dst,
                    function: callee.clone(),
                    args: lowered,
                });
                Ok(dst)
            }
            other => Err(not_lowered(expression_name(other), other.span())),
        }
    }

    fn constant(&mut self, value: Constant) -> ValueId {
        let dst = self.value();
        self.emit(Inst::Const { dst, value });
        dst
    }

    fn binary(&mut self, op: Op, lhs: ValueId, rhs: ValueId) -> ValueId {
        let dst = self.value();
        self.emit(Inst::Bin { dst, op, lhs, rhs });
        dst
    }

    /// The type an expression has, for the subset the lowering reaches.
    fn type_of(&self, expression: &Expr) -> Option<Type> {
        match expression {
            Expr::Int(..) => Some(Type::I64),
            Expr::Float(..) => Some(Type::F64),
            Expr::Bool(..) => Some(Type::Bool),
            Expr::Var { name, .. } => self.lookup(name).map(|binding| binding.ty),
            Expr::Unary { op, operand, .. } => match op {
                UnOp::Neg => self.type_of(operand),
                UnOp::Not => Some(Type::Bool),
            },
            Expr::Binary { op, lhs, .. } => match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => self.type_of(lhs),
                _ => Some(Type::Bool),
            },
            Expr::Call { callee, .. } => {
                if callee == "print" {
                    return Some(Type::Unit);
                }
                self.signatures
                    .iter()
                    .find(|other| &other.name == callee)
                    .map(|signature| signature.result)
            }
            _ => None,
        }
    }

    /// End the body: a function that falls off its end returns nothing.
    fn finish(mut self, result: Type, span: Span) -> Result<Function, Diagnostic> {
        if !self.terminated {
            if result != Type::Unit {
                return Err(not_lowered(
                    "a function that ends without returning a value",
                    span,
                ));
            }
            self.terminate(Inst::Return { value: None });
        }
        Ok(Function {
            name: String::new(),
            params: Vec::new(),
            result,
            blocks: self.blocks,
        })
    }
}

fn lower_function(decl: &FnDecl, signatures: &[Signature]) -> Result<Function, Diagnostic> {
    let signature = signature(decl)?;
    let mut body = Body::new(signatures);
    for (position, param) in decl.params.iter().enumerate() {
        let value = body.value();
        body.emit(Inst::Param {
            dst: value,
            index: position,
        });
        body.bind(param.name.clone(), value, signature.params[position], false);
    }
    body.lower_block(&decl.body)?;
    let mut function = body.finish(signature.result, decl.span)?;
    function.name = decl.name.clone();
    function.params = signature.params;
    Ok(function)
}

fn lower_main(statements: &[&Stmt], signatures: &[Signature]) -> Result<Function, Diagnostic> {
    let mut body = Body::new(signatures);
    for statement in statements {
        body.lower_statement(statement)?;
    }
    let mut function = body.finish(Type::Unit, Span::default())?;
    function.name = "main".to_string();
    Ok(function)
}

/// What a statement is called in a refusal.
fn statement_name(statement: &Stmt) -> &'static str {
    match statement {
        Stmt::Let { .. } => "let",
        Stmt::Assign { .. } => "an assignment",
        Stmt::Expr(_) => "an expression",
        Stmt::If { .. } => "if",
        Stmt::While { .. } => "while",
        Stmt::Return { .. } => "return",
        Stmt::For { .. } => "for",
        Stmt::Loop { .. } => "loop",
        Stmt::Guard { .. } => "guard",
        Stmt::Defer { .. } => "defer",
        Stmt::Break(_) => "break",
        Stmt::Continue(_) => "continue",
        Stmt::Match { .. } => "match",
        Stmt::Block { .. } => "a block",
    }
}

/// What an expression is called in a refusal.
fn expression_name(expression: &Expr) -> &'static str {
    match expression {
        Expr::Int(..) | Expr::IntTyped { .. } => "an integer literal",
        Expr::Float(..) | Expr::FloatTyped { .. } => "a float literal",
        Expr::Str(..) => "a string literal",
        Expr::Bool(..) => "a boolean literal",
        Expr::None(_) => "none",
        Expr::List(..) => "a list",
        Expr::Map(..) => "a map",
        Expr::Tuple(..) => "a tuple",
        Expr::Index { .. } => "an index",
        Expr::Element { .. } => "a tuple element",
        Expr::Field { .. } => "a field",
        Expr::Cast { .. } => "a cast",
        Expr::Fallback { .. } => "a `??`",
        Expr::Var { .. } => "a name",
        Expr::Call { .. } => "a call",
        Expr::CallValue { .. } => "a call through a value",
        Expr::Lambda(_) => "an anonymous function",
        Expr::Unary { .. } => "a prefix operator",
        Expr::Binary { .. } => "a binary operator",
        Expr::Borrow { .. } => "a borrow",
        Expr::Try { .. } => "a `?`",
        Expr::MacroCall { .. } => "a macro call",
        Expr::MacroParam { .. } => "a macro parameter",
    }
}

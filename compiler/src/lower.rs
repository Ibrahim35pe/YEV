//! Lowering the checked tree to YIR (part 16 §16.1, YEV-CMP-01).
//!
//! What this reaches today, and nothing more: a function whose parameters and return type are
//! written and name `Int64`, `Bool`, `Float64`, `String`, `Unit`, a struct or an enum the module
//! declares, an optional of one of them, or a tuple of them; integer, float, boolean and string
//! literals; `+ - * /` on `Int64` and `Float64`, `%`
//! on `Int64`, and `+` on two strings; `==` and `!=` on two values of one type, `<` and `<=` on two
//! numbers, and `>` and `>=` written as the `<` and `<=` they mean; `!` on a `Bool`, and `&&` and
//! `||`, which read the right side only when the left does not decide the answer; `some`, a `none`
//! whose type the place gives it, and `??` on an optional; a tuple built and its positions read;
//! `print`; a list built from its values, its length read, a position read, and a
//! list grown with `push`; a `for` over a list, and a `for` over a `range` written in the loop
//! head; a call to a function of the
//! module; `as` between `Int64` and `Float64`; `return`;
//! `let`, `var` and an assignment to one; `if`/`else`; `while` with `break` and `continue`; `loop`;
//! `guard`; a struct built and its fields read; a case of an enum built and a `match` over its
//! cases; `defer`, whose blocks run where the scope they were written in exits; and a bare block. The statements of the file become `main`. Everything else is refused at
//! the place it appears, with the code [`NOT_LOWERED`] and the construct named, rather than lowered
//! into something that does not mean what the source says: a construct accepted by the checker and
//! dropped by the lowering is the defect this stage exists to avoid.
//!
//! The reference is the interpreter (part 16 §16.3, YEV-CMP-05): every program this reaches is run
//! both ways and the two outputs are compared, so a lowering that answers something else fails the
//! comparison rather than becoming the new expectation.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::{
    Arg, BinOp, BindKind, ElseBranch, Expr, FnDecl, Item, MatchArm, Pattern, Program, Stmt,
    TypeSyntax, UnOp,
};
use crate::diagnostic::{Diagnostic, Phase};
use crate::source::Source;
use crate::span::Span;
use crate::yir::{
    Block, BlockId, Constant, EnumDef, Function, Inst, Module, Op, StructDef, Type, ValueId,
};

/// The code of a construct the lowering does not reach yet.
pub const NOT_LOWERED: &str = "YEV5016";

/// A construct the lowering does not reach, with the place it appears.
fn not_lowered(what: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Phase::Lower,
        NOT_LOWERED,
        format!(
            "`{what}` is not lowered to YIR yet: the lowering reaches a function whose parameters and return type name Int64, Bool, Float64, String, Unit, a struct or an enum the module declares, integer, float, boolean and string literals, + - * / on Int64 and Float64, % on Int64, + on two strings, == and != on two values of one type, < <= > >= on two numbers, ! on a Bool, && and ||, as between Int64 and Float64, some, a none whose type the place gives it, ?? on an optional, print, a text's length, one of its bytes and a slice of it, the bytes of a file, a list built from its values with its length and its positions read and a value pushed onto it, a `for` over a list and a `for` over a `range` written in the loop head, a call to a function of the module, `spawn` of a function of the module that takes nothing and returns `Unit` and `join` of a task, return, let, var and an assignment to one, if/else, while with break and continue, loop, guard, a struct built and its fields read, a case of an enum built and a match over its cases, defer whose blocks do not leave the scope themselves, and a bare block"
        ),
        span,
    )
}

/// What a name is bound to: its value, its type, and whether a later statement may change it.
#[derive(Clone, Debug)]
struct Binding {
    value: ValueId,
    ty: Type,
    mutable: bool,
}

/// What one block brings to a join: the values of the names the join carries, in order.
type Carried = Vec<(String, Type, ValueId)>;

/// The loop being lowered, so `break` and `continue` know where to go and what to carry there.
struct LoopContext {
    header: BlockId,
    exit: BlockId,
    /// The scope the body runs in, which is how far a `break` or a `continue` unwinds the blocks
    /// the scopes inside it deferred.
    frame: usize,
    carried: Vec<String>,
    /// The blocks a `break` jumps from, with the values they carry to the exit.
    breaks: Vec<(BlockId, Carried)>,
    /// The blocks a `continue` jumps from, with the values they carry to the header.
    continues: Vec<(BlockId, Carried)>,
}

/// The functions lambdas lifted into this module, and the next name to give one. A lambda is lowered
/// where it is written, so the function it becomes is built while the body that writes it is being
/// lowered, and it joins the module when the whole program has been.
#[derive(Clone)]
struct Lift {
    functions: Rc<RefCell<Vec<Function>>>,
    next: Rc<Cell<u32>>,
}

impl Lift {
    fn new() -> Self {
        Lift {
            functions: Rc::new(RefCell::new(Vec::new())),
            next: Rc::new(Cell::new(0)),
        }
    }
}

/// The name the lift gives the body of an anonymous function: `$lambda<n>`, which a program cannot
/// write, because `$` does not start an identifier. A report reads it: a call through a value names
/// the function the program wrote when the value wraps one, and an anonymous function when it wraps
/// a lifted body (part 08 §8.5, part 12 §12.8).
pub fn lifted(n: u32) -> String {
    format!("$lambda{n}")
}

/// Whether a function's name is one the lift gave a body, rather than one the program wrote.
pub fn is_lifted(name: &str) -> bool {
    name.starts_with("$lambda")
}

/// A function's name, the types of its parameters and the type it returns.
#[derive(Clone, Debug)]
struct Signature {
    name: String,
    params: Vec<Type>,
    result: Type,
}

/// The code a program is refused with when a layer below the lowering cannot carry it: the native
/// back end refuses a construct it cannot emit correctly rather than emitting something that runs
/// and is wrong (part 31 §31.2).
pub const NOT_COMPILED: &str = "YEV5028";

/// Lower a whole program to one YIR module.
pub fn lower(program: &Program, source: &Source) -> Result<Module, Diagnostic> {
    let mut structs: Vec<StructDef> = Vec::new();
    let mut enums: Vec<EnumDef> = Vec::new();
    // The declarations are read in the order they are written, so a type names a struct or an enum
    // declared before it, and a declaration that reaches forward is refused rather than resolved
    // backwards.
    for item in &program.items {
        match item {
            Item::Struct(decl) => {
                // The name is registered before its fields are lowered, so a struct can name itself:
                // a tree is a struct whose field is a list of itself, and a language that refuses
                // that cannot describe its own data. The order of declarations is still the rule for
                // every other name - a struct that reaches forward to a type declared later is
                // refused - and this only makes a struct its own neighbour.
                structs.push(StructDef {
                    name: decl.name.clone(),
                    fields: Vec::new(),
                });
                let index = structs.len() - 1;
                let mut fields: Vec<(String, Type)> = Vec::new();
                for field in &decl.fields {
                    let Some(ty) = yir_type(&field.annotation, &structs, &enums) else {
                        return Err(not_lowered(
                            &format!("a field of type `{}`", written_type(&field.annotation)),
                            field.annotation.span,
                        ));
                    };
                    fields.push((field.name.clone(), ty));
                }
                structs[index].fields = fields;
            }
            Item::Enum(decl) => {
                let mut cases: Vec<(String, Vec<Type>)> = Vec::new();
                for case in &decl.cases {
                    let mut fields: Vec<Type> = Vec::new();
                    for field in &case.fields {
                        let Some(ty) = yir_type(&field.annotation, &structs, &enums) else {
                            return Err(not_lowered(
                                &format!(
                                    "a field of case `{}` of type `{}`",
                                    case.name,
                                    written_type(&field.annotation)
                                ),
                                field.annotation.span,
                            ));
                        };
                        fields.push(ty);
                    }
                    cases.push((case.name.clone(), fields));
                }
                enums.push(EnumDef {
                    name: decl.name.clone(),
                    cases,
                });
            }
            _ => {}
        }
    }
    let mut signatures: Vec<Signature> = Vec::new();
    for item in &program.items {
        if let Item::Fn(decl) = item {
            signatures.push(signature(decl, &structs, &enums)?);
        }
    }
    // A name may hold more than one declaration when they take different numbers of arguments (part
    // 08 §8.4), and a module names a function once: two declarations of `area` reached the module as
    // one label, which the validator refuses when two functions share a name, and which a back end would have emitted as
    // two bodies at one address. The arity is the key the checker already uses to choose a
    // candidate, so it is the key in the name - `area$1` and `area$2` - and a name with one
    // declaration keeps its own, so no program that builds today changes a symbol.
    let mut declared: std::collections::HashMap<String, usize> = Default::default();
    for signature in &signatures {
        *declared.entry(signature.name.clone()).or_default() += 1;
    }
    for signature in &mut signatures {
        if declared.get(&signature.name).copied().unwrap_or(0) > 1 {
            signature.name = format!("{}${}", signature.name, signature.params.len());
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
    let lift = Lift::new();
    let mut functions: Vec<Function> = Vec::new();
    // The signature a declaration lowers under is the one in this list, in the order the items were
    // read: it is the only place the arity-qualified name of an overload set exists, so a function
    // that recomputed its own signature would enter the module under a name no call uses.
    let mut signature_of = 0usize;
    for item in &program.items {
        match item {
            Item::Fn(decl) => {
                let signature = signatures
                    .get(signature_of)
                    .cloned()
                    .expect("one signature per function item, in order");
                signature_of += 1;
                functions.push(lower_function(
                    decl,
                    &signature,
                    source,
                    &signatures,
                    &structs,
                    &enums,
                    lift.clone(),
                )?)
            }
            Item::Struct(_) | Item::Enum(_) | Item::Stmt(_) => {}
            other => return Err(not_lowered(item_name(other), item_span(other))),
        }
    }
    if !statements.is_empty() {
        functions.push(lower_main(
            &statements,
            source,
            &signatures,
            &structs,
            &enums,
            lift.clone(),
        )?);
    }
    // The functions the lambdas lifted come after the ones the program wrote: nothing reaches them
    // by name, only through the value a closure carries.
    functions.extend(lift.functions.borrow_mut().drain(..));
    Ok(Module {
        structs,
        enums,
        functions,
    })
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
fn yir_type(syntax: &TypeSyntax, structs: &[StructDef], enums: &[EnumDef]) -> Option<Type> {
    if syntax.optional {
        let mut inner = syntax.clone();
        inner.optional = false;
        return yir_type(&inner, structs, enums).map(|ty| Type::Optional(Box::new(ty)));
    }
    if syntax.output.is_some() {
        let mut inputs = Vec::new();
        for arg in &syntax.args {
            inputs.push(yir_type(arg, structs, enums)?);
        }
        let output = yir_type(syntax.output.as_deref()?, structs, enums)?;
        return Some(Type::Function(inputs, Box::new(output)));
    }
    if syntax.name == "Set" && syntax.args.len() == 1 {
        return yir_type(&syntax.args[0], structs, enums)
            .map(|element| Type::Set(Box::new(element)));
    }
    if syntax.name == "Map" && syntax.args.len() == 2 {
        let key = yir_type(&syntax.args[0], structs, enums)?;
        let value = yir_type(&syntax.args[1], structs, enums)?;
        return Some(Type::Map(Box::new(key), Box::new(value)));
    }
    if syntax.name == "List" && syntax.args.len() == 1 {
        return yir_type(&syntax.args[0], structs, enums)
            .map(|element| Type::List(Box::new(element)));
    }
    if syntax.name == "Task" && syntax.args.len() == 1 {
        return yir_type(&syntax.args[0], structs, enums)
            .map(|result| Type::Task(Box::new(result)));
    }
    if let Some(elements) = &syntax.tuple {
        let mut types = Vec::new();
        for element in elements {
            types.push(yir_type(element, structs, enums)?);
        }
        return Some(Type::Tuple(types));
    }
    // A borrow of a handle is the handle itself: the checker has already refused every use that
    // would let the lent name outlive the call, so this stage passes the descriptor and nothing
    // more (part 11 §11.5).
    if syntax.borrow.is_some() {
        if syntax.name == "File" && syntax.args.is_empty() && syntax.tuple.is_none() {
            return Some(Type::File);
        }
        return None;
    }
    if syntax.tuple.is_some()
        || syntax.length.is_some()
        || syntax.output.is_some()
        || syntax.optional
        || !syntax.args.is_empty()
    {
        return None;
    }
    if structs.iter().any(|other| other.name == syntax.name) {
        return Some(Type::Struct(syntax.name.clone()));
    }
    if enums.iter().any(|other| other.name == syntax.name) {
        return Some(Type::Enum(syntax.name.clone()));
    }
    match syntax.name.as_str() {
        "Int64" | "Int" => Some(Type::I64),
        "Float64" | "Float" => Some(Type::F64),
        "Bool" => Some(Type::Bool),
        "String" => Some(Type::String),
        "Unit" => Some(Type::Unit),
        "File" => Some(Type::File),
        "Range" => Some(Type::Range),
        _ => None,
    }
}

/// A function's signature, refusing what YIR cannot carry.
fn signature(
    decl: &FnDecl,
    structs: &[StructDef],
    enums: &[EnumDef],
) -> Result<Signature, Diagnostic> {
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
        let Some(ty) = yir_type(annotation, structs, enums) else {
            return Err(not_lowered(
                &format!("a parameter of type `{}`", written_type(annotation)),
                annotation.span,
            ));
        };
        params.push(ty);
    }
    let result = match &decl.return_type {
        Some(annotation) => match yir_type(annotation, structs, enums) {
            Some(ty) => ty,
            None => {
                return Err(not_lowered(
                    &format!("a result of type `{}`", written_type(annotation)),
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
    /// The text the program came from, so a call records the line it is written on: a module
    /// carries that number rather than the text (part 12 §12.8).
    source: &'a Source,
    signatures: &'a [Signature],
    structs: &'a [StructDef],
    enums: &'a [EnumDef],
    /// The type the function returns, which is what a `return` in it is a place for.
    result: Type,
    blocks: Vec<Block>,
    next_block: u32,
    next_value: u32,
    /// The scopes the body has, in creation order: the scope each is written inside, `None` for the
    /// function's own. The last is the one being written.
    scopes: Vec<Option<u32>>,
    /// The scopes being written, innermost last: the first is the function's own.
    stack: Vec<u32>,
    /// The names the body has bound, in the order it bound them.
    variables: Vec<crate::yir::Variable>,
    /// The names bound so far, innermost scope last: a `let` in a branch is a binding of that
    /// branch, and the name it shadows keeps its value on the path that did not take the branch.
    locals: Vec<HashMap<String, Binding>>,
    /// The blocks each scope deferred, innermost last, in the order they were written: they run
    /// when the scope exits, the last one first.
    deferred: Vec<Vec<(Span, Vec<Stmt>)>>,
    /// The handles each scope owns, innermost last, in the order the scope opened them: the scope
    /// releases them when it ends, and a handle that moved out of the scope is not in its list
    /// (part 11 §11.5).
    handles: Vec<Vec<ValueId>>,
    current: usize,
    terminated: bool,
    /// The loops being lowered, innermost last.
    loops: Vec<LoopContext>,
    /// How many `for` loops have been written as a `while`, so each one's own names are its own.
    for_count: u32,
    /// The functions the lambdas in this body lift into the module.
    lift: Lift,
    /// The scopes of the body a lambda is written in, innermost last: a name this body does not
    /// bind is a capture, recorded as it is read rather than all of them up front (part 08 §8.5).
    outer: Option<Vec<HashMap<String, Binding>>>,
    /// What this body read from the scopes around it, in the order it read them: the name, its
    /// type, the value that reads the copy inside this body, and the value to copy where the
    /// closure is built.
    captured: Vec<(String, Type, ValueId, ValueId)>,
    /// The source line the instruction being emitted was written on, which a debug build reads back
    /// as the line of an address (part 31 §31.2).
    line: u32,
    /// The source range the instruction being emitted was written from, which is what a form of the
    /// lowering prints (`docs/bootstrap/lower.md`).
    span: Span,
    /// How many instructions this body has emitted, and which one defines each value, so a rule
    /// can tell whether the instruction behind a value was the one an expression just emitted.
    emitted: usize,
    defined_at: std::collections::HashMap<ValueId, usize>,
    /// Names a lambda written in this body needs and this body does not bind itself: it has to
    /// capture them, so the lambda inside it can read them from this body's own scope.
    needs: Vec<(String, Type)>,
    /// The constants this body has emitted, by value, so a message that is a literal can be joined
    /// here rather than by an addition the back end cannot emit.
    constants: HashMap<u32, Constant>,
    /// Where the assignments are whose `push` may grow its list in place, by the start of the
    /// statement's range (`compiler/src/unique.rs`).
    in_place_pushes: Vec<usize>,
    /// Where the `+` is that may append to its text in place (`unique.rs`).
    in_place_text_appends: Vec<usize>,
}

impl<'a> Body<'a> {
    fn new(
        source: &'a Source,
        signatures: &'a [Signature],
        structs: &'a [StructDef],
        enums: &'a [EnumDef],
        result: Type,
        lift: Lift,
    ) -> Self {
        Body {
            source,
            signatures,
            structs,
            enums,
            result,
            in_place_pushes: Vec::new(),
            in_place_text_appends: Vec::new(),
            blocks: vec![Block {
                id: BlockId(0),
                insts: Vec::new(),
                lines: Vec::new(),
                spans: Vec::new(),
                scopes: Vec::new(),
            }],
            span: Span::default(),
            emitted: 0,
            defined_at: std::collections::HashMap::new(),
            next_block: 1,
            next_value: 0,
            locals: vec![HashMap::new()],
            scopes: vec![None],
            stack: vec![0],
            variables: Vec::new(),
            deferred: vec![Vec::new()],
            handles: vec![Vec::new()],
            current: 0,
            terminated: false,
            loops: Vec::new(),
            constants: HashMap::new(),
            for_count: 0,
            lift,
            outer: None,
            captured: Vec::new(),
            needs: Vec::new(),
            line: 0,
        }
    }

    /// Open a scope, inside the one being written. The tree keeps every scope the body has, because
    /// the module carries all of them; the stack is only which one is being written.
    fn push_scope(&mut self) {
        let inside = self.scope();
        let id = self.scopes.len() as u32;
        self.scopes.push(Some(inside));
        self.stack.push(id);
        self.locals.push(HashMap::new());
        self.deferred.push(Vec::new());
        self.handles.push(Vec::new());
    }

    /// Close the innermost scope, with every name it bound.
    fn pop_scope(&mut self) {
        self.locals.pop();
        self.stack.pop();
        self.deferred.pop();
        self.handles.pop();
    }

    /// The scope being written: the innermost one, which is the last scope the body opened.
    fn scope(&self) -> u32 {
        *self.stack.last().expect("the body has a scope")
    }

    /// Leave the innermost scope: the blocks it deferred run first, the last one written first, and
    /// then the names it bound are gone. A scope a `return`, a `break` or a `continue` left ran its
    /// deferred blocks on that path, so nothing is left to run here.
    fn leave_scope(&mut self) -> Result<(), Diagnostic> {
        if !self.terminated {
            self.run_defers(self.deferred.len().saturating_sub(1))?;
        }
        self.pop_scope();
        Ok(())
    }

    /// Run the blocks the scopes from the innermost down to `down_to` deferred, the last one written
    /// first, where the scope is left. The interpreter runs them however the scope was left, so the
    /// lowering writes them at every exit the program can take.
    fn run_defers(&mut self, down_to: usize) -> Result<(), Diagnostic> {
        for index in (down_to..self.deferred.len()).rev() {
            let bodies = self.deferred[index].clone();
            for (span, body) in bodies.into_iter().rev() {
                self.push_scope();
                self.lower_block(&body)?;
                // A deferred block that leaves on its own replaces the outcome of the scope it was
                // written in, and the blocks after it still run: that is a shape this lowering does
                // not reach, and it says so rather than running the rest of them in the wrong order.
                if self.terminated {
                    return Err(not_lowered(
                        "a `defer` whose block returns, breaks or continues",
                        span,
                    ));
                }
                self.leave_scope()?;
            }
            // The scope's handles are released once the blocks it deferred have run: a deferred
            // block can still write through a handle the scope opened, and the release is what
            // flushes the file (part 11 §11.5).
            let held = std::mem::take(&mut self.handles[index]);
            for file in held.into_iter().rev() {
                self.emit(Inst::Release { file, close: true });
            }
        }
        Ok(())
    }

    /// Bind a name in the innermost scope.
    fn bind(&mut self, name: String, value: ValueId, ty: Type, mutable: bool) {
        let scope = self.scope();
        self.variables.push(crate::yir::Variable {
            scope,
            name: name.clone(),
            ty: ty.clone(),
            value,
            bound: Some(self.line),
        });
        self.locals
            .last_mut()
            .expect("the body has a scope")
            .insert(name, Binding { value, ty, mutable });
    }

    /// Bind a name where it is already bound, and in the innermost scope otherwise.
    ///
    /// Every binding is recorded, not only the first: a name assigned in a loop holds a different value
    /// on every pass, and a reader that knows only the first binding cannot say which slot the name is
    /// in after the loop's first pass (`docs/ydi.md`). The record carries one entry per store, so a
    /// watchpoint can follow the name and a debugger can print the value it has at a stop.
    fn set(&mut self, name: &str, value: ValueId, ty: Type, mutable: bool) {
        match self
            .locals
            .iter()
            .rposition(|scope| scope.contains_key(name))
        {
            Some(index) => {
                let scope = self.stack[index];
                let binding = self.locals[index]
                    .get_mut(name)
                    .expect("the name was found in this scope");
                *binding = Binding {
                    value,
                    ty: ty.clone(),
                    mutable,
                };
                self.variables.push(crate::yir::Variable {
                    scope,
                    name: name.to_string(),
                    ty,
                    value,
                    bound: Some(self.line),
                });
            }
            None => self.bind(name.to_string(), value, ty, mutable),
        }
    }

    /// What a name is bound to, innermost binding first.
    fn lookup(&self, name: &str) -> Option<Binding> {
        self.locals
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    /// What a name is bound to in the scopes around this body, without recording a capture: the
    /// value a lambda copies from, and the value a body that must carry a name reads from.
    fn outer_value(&self, name: &str) -> Option<Binding> {
        let outer = self.outer.as_ref()?;
        outer
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    /// A name the enclosing body binds, read from inside a lambda: recorded as a capture, and
    /// defined as a parameter at the lifted function's entry once its body has been lowered.
    fn outer_read(&mut self, name: &str) -> Option<Binding> {
        if let Some((_, ty, value, _)) = self.captured.iter().find(|(other, _, _, _)| other == name)
        {
            return Some(Binding {
                value: *value,
                ty: ty.clone(),
                mutable: false,
            });
        }
        let found = {
            let outer = self.outer.as_ref()?;
            outer
                .iter()
                .rev()
                .find_map(|scope| scope.get(name).cloned())?
        };
        let value = self.value();
        self.captured
            .push((name.to_string(), found.ty.clone(), value, found.value));
        Some(Binding {
            value,
            ty: found.ty,
            mutable: false,
        })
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

    /// The value a name holds, when the expression is a name holding a handle.
    fn held_handle(&self, expression: &Expr) -> Option<ValueId> {
        let Expr::Var { name, .. } = expression else {
            return None;
        };
        let binding = self.lookup(name)?;
        (binding.ty == Type::File).then_some(binding.value)
    }

    /// Say that the scope being written owns a handle. A value one scope already owns is not owned
    /// twice, so the scope that opened it is the one that releases it.
    fn own_handle(&mut self, value: ValueId) {
        if self.handles.iter().any(|scope| scope.contains(&value)) {
            return;
        }
        if let Some(scope) = self.handles.last_mut() {
            scope.push(value);
        }
    }

    /// Say that a value no longer belongs to the scope it was opened in: the handle moved.
    fn forget_handle(&mut self, value: ValueId) {
        for scope in self.handles.iter_mut().rev() {
            if let Some(at) = scope.iter().position(|held| *held == value) {
                scope.remove(at);
                return;
            }
        }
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
            lines: Vec::new(),
            spans: Vec::new(),
            scopes: Vec::new(),
            id,
            insts: Vec::new(),
        });
        self.current = self.blocks.len() - 1;
        self.terminated = false;
    }

    /// Add an instruction to the block being written.
    fn emit(&mut self, inst: Inst) {
        self.emitted += 1;
        if let Some(dst) = inst.defined() {
            self.defined_at.insert(dst, self.emitted);
        }
        let line = self.line;
        let scope = self.scope();
        let span = self.span;
        let block = &mut self.blocks[self.current];
        block.insts.push(inst);
        block.lines.push(line);
        block.spans.push(span);
        block.scopes.push(scope);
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
        self.span = statement.span();
        self.line = self
            .source
            .line_col(statement.span().start)
            .0
            .try_into()
            .unwrap_or(u32::MAX);
        if self.terminated {
            // A statement after one that ends the block cannot run: a `return`, a `panic` or a
            // match whose every arm ends has already left the block, so the interpreter never
            // reaches what follows. Nothing is lowered for it, which answers what the interpreter
            // answers — the run stops at the earlier statement — instead of refusing a program the
            // language accepts, and the block keeps the terminator that ends it (part 12 §12.8).
            return Ok(());
        }
        match statement {
            Stmt::Let {
                kind,
                name,
                annotation,
                value,
                ..
            } => {
                // A written type is the type the name holds. YIR carries `Int64`, `Float64`,
                // `Bool`, `String`, `Unit`, a struct, an enum and an optional of one of them, and
                // nothing narrower, so a binding whose type is `Int8` is refused here rather than
                // lowered as an `Int64`: widening it would make the arithmetic answer a number the
                // interpreter refuses, which is a wrong answer and not a smaller one.
                let written = match annotation {
                    Some(annotation) => match yir_type(annotation, self.structs, self.enums) {
                        Some(ty) => Some(ty),
                        None => {
                            return Err(not_lowered(
                                &format!("a binding of type `{}`", written_type(annotation)),
                                annotation.span,
                            ));
                        }
                    },
                    None => None,
                };
                let lowered = self.lower_wanted(value, written.as_ref())?;
                let ty = match written {
                    Some(ty) => ty,
                    None => self.type_of(value).unwrap_or(Type::Unit),
                };
                // A handle is a resource: the scope that holds it releases it when it ends, and a
                // name that takes a handle another name holds takes the handle with it, which the
                // record says by writing the name it came from as no longer holding it (part 11
                // §11.5).
                if ty == Type::File {
                    let value = match self.held_handle(value) {
                        Some(source) => {
                            let moved = self.value();
                            self.emit(Inst::Copy {
                                dst: moved,
                                value: source,
                            });
                            self.emit(Inst::Release {
                                file: source,
                                close: false,
                            });
                            self.forget_handle(source);
                            moved
                        }
                        None => lowered,
                    };
                    self.bind(name.clone(), value, ty, *kind == BindKind::Var);
                    self.own_handle(value);
                    return Ok(());
                }
                self.bind(name.clone(), lowered, ty, *kind == BindKind::Var);
                Ok(())
            }
            Stmt::Assign {
                name, value, span, ..
            } => {
                let wanted = self.lookup(name).map(|binding| binding.ty);
                let lowered = self.lower_wanted(value, wanted.as_ref())?;
                self.assign(name, lowered, *span)
            }
            Stmt::While { cond, body, .. } => self.lower_while(cond, body, statement.span()),
            Stmt::For {
                item,
                item_span,
                iterable,
                body,
                span,
            } => self.lower_for(item, *item_span, iterable, body, *span),
            Stmt::Loop { body, .. } => self.lower_loop(body, statement.span()),
            Stmt::Break(_) => self.lower_jump_out(true, statement.span()),
            Stmt::Guard {
                condition,
                otherwise,
                ..
            } => self.lower_guard(condition, otherwise, statement.span()),
            Stmt::Continue(_) => self.lower_jump_out(false, statement.span()),
            Stmt::Block { stmts, .. } => {
                self.push_scope();
                self.lower_block(stmts)?;
                self.leave_scope()?;
                Ok(())
            }
            Stmt::Defer { body, span } => {
                // A deferred block that leaves on its own replaces the outcome of the scope it was
                // written in, and the blocks written before it still run afterwards: that is a
                // shape this lowering does not reach, and refusing it here keeps it from being
                // lowered into a run that leaves in a different order.
                if leaves_its_scope(body, false) {
                    return Err(not_lowered(
                        "a `defer` whose block returns, breaks or continues",
                        *span,
                    ));
                }
                self.deferred
                    .last_mut()
                    .expect("the body has a scope")
                    .push((*span, body.clone()));
                Ok(())
            }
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
            Stmt::Match { value, arms, .. } => self.lower_match(value, arms),
            Stmt::Return { value, .. } => {
                let wanted = self.result.clone();
                let value = match value {
                    Some(expression) => Some(self.lower_wanted(expression, Some(&wanted))?),
                    None => None,
                };
                // The value is read before the deferred blocks run, and every scope between here
                // and the function leaves, innermost first.
                self.run_defers(0)?;
                // The `return` is emitted from the statement, so it carries the statement's range
                // rather than the range of the expression it returns.
                self.span = statement.span();
                self.terminate(Inst::Return { value });
                Ok(())
            }
        }
    }

    /// `if (cond) { .. } else { .. }`: a name the branches change is carried to the join by a
    /// `phi`, one incoming value for each branch that reaches it, copied in the branch's own block
    /// so the value is defined where the phi says it comes from.
    fn lower_if(
        &mut self,
        cond: &Expr,
        then_branch: &[Stmt],
        else_branch: Option<&ElseBranch>,
    ) -> Result<(), Diagnostic> {
        let mut assigned: Vec<String> = Vec::new();
        for statement in then_branch {
            self.names_assigned(statement, &mut assigned)?;
        }
        if let Some(branch) = else_branch {
            match branch {
                ElseBranch::Block(statements) => {
                    for statement in statements {
                        self.names_assigned(statement, &mut assigned)?;
                    }
                }
                ElseBranch::If(statement) => self.names_assigned(statement, &mut assigned)?,
            }
        }
        // A `var` a branch declares itself is that branch's, and nothing outside it reads the
        // name, so the join does not carry it.
        assigned.retain(|name| self.lookup(name).is_some());
        // What each name holds before either branch runs: a branch that changes it changes it on
        // its own path only, and the other branch starts from the value the name had here.
        let before: Vec<(String, Binding)> = assigned
            .iter()
            .filter_map(|name| self.lookup(name).map(|binding| (name.clone(), binding)))
            .collect();
        let condition = self.lower_expression(cond)?;
        let then_block = self.reserve_block();
        let else_block = else_branch.map(|_| self.reserve_block());
        let join = self.reserve_block();
        let else_target = else_block.unwrap_or(join);
        let branching_block = self.blocks[self.current].id;
        // The path that falls straight to the join, with no branch of its own, names its values
        // here: the phi's incoming value has to be defined in the block it comes from.
        let straight = if else_branch.is_none() {
            self.carry(&assigned)?
        } else {
            Vec::new()
        };
        self.terminate(Inst::Branch {
            cond: condition,
            then_block,
            else_block: else_target,
        });
        let mut incoming: Vec<(BlockId, Carried)> = Vec::new();
        self.open_block(then_block);
        self.push_scope();
        self.lower_block(then_branch)?;
        self.leave_scope()?;
        // The values are read after the branch's scope is closed: a name the branch declared
        // itself is that branch's, and the join carries the enclosing binding or nothing.
        let carried = if self.terminated {
            None
        } else {
            let from = self.blocks[self.current].id;
            Some((from, self.carry(&assigned)?))
        };
        if let Some((from, carried)) = carried {
            incoming.push((from, carried));
            self.terminate(Inst::Jump { target: join });
        }
        for (name, binding) in &before {
            self.set(name, binding.value, binding.ty.clone(), binding.mutable);
        }
        if let Some(else_branch) = else_branch {
            self.open_block(else_block.expect("reserved above"));
            self.push_scope();
            match else_branch {
                ElseBranch::Block(statements) => self.lower_block(statements)?,
                ElseBranch::If(statement) => self.lower_statement(statement)?,
            }
            self.leave_scope()?;
            let carried = if self.terminated {
                None
            } else {
                let from = self.blocks[self.current].id;
                Some((from, self.carry(&assigned)?))
            };
            if let Some((from, carried)) = carried {
                incoming.push((from, carried));
                self.terminate(Inst::Jump { target: join });
            }
        } else {
            incoming.push((branching_block, straight));
        }
        if incoming.is_empty() {
            return Ok(());
        }
        self.open_block(join);
        for (position, name) in assigned.iter().enumerate() {
            let ty = incoming[0].1[position].1.clone();
            let values: Vec<(BlockId, ValueId)> = incoming
                .iter()
                .map(|(block, carried)| (*block, carried[position].2))
                .collect();
            let dst = self.value();
            self.emit(Inst::Phi {
                dst,
                ty: ty.clone(),
                incoming: values,
            });
            self.set(name, dst, ty, true);
        }
        Ok(())
    }

    /// `a and b` and `a or b`: the left side is read first, and the right side only when the left
    /// does not decide the answer, which is what the interpreter does. The answer the left side
    /// already gives is a constant in the block that branches, and the join names it beside the
    /// value the right side computed.
    fn lower_short_circuit(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
    ) -> Result<ValueId, Diagnostic> {
        let left = self.lower_expression(lhs)?;
        // `and` answers `false` when the left side is false, and `or` answers `true` when it is
        // true: that answer is what the block the branch is written in holds.
        let decided = self.constant(Constant::Bool(op == BinOp::Or));
        let from = self.blocks[self.current].id;
        let right_block = self.reserve_block();
        let join = self.reserve_block();
        self.terminate(Inst::Branch {
            cond: left,
            then_block: if op == BinOp::Or { join } else { right_block },
            else_block: if op == BinOp::Or { right_block } else { join },
        });
        self.open_block(right_block);
        let right = self.lower_expression(rhs)?;
        // The value a `phi` takes from a block has to be defined in that block, and the right side
        // may name a value that was made before this one was entered, so it is named again here.
        let right = {
            let copy = self.value();
            self.emit(Inst::Copy {
                dst: copy,
                value: right,
            });
            copy
        };
        let right_from = self.blocks[self.current].id;
        self.terminate(Inst::Jump { target: join });
        self.open_block(join);
        let dst = self.value();
        self.emit(Inst::Phi {
            dst,
            ty: Type::Bool,
            incoming: vec![(from, decided), (right_from, right)],
        });
        Ok(dst)
    }

    /// Lower an expression in a place that wants a type. A `none` has no type of its own, so the
    /// place it is written gives it one; anything else is lowered as it is.
    fn lower_wanted(
        &mut self,
        expression: &Expr,
        wanted: Option<&Type>,
    ) -> Result<ValueId, Diagnostic> {
        if let (Some(ty @ Type::Optional(_)), Expr::None(_)) = (wanted, expression) {
            let dst = self.value();
            self.emit(Inst::None {
                dst,
                ty: ty.clone(),
            });
            return Ok(dst);
        }
        // A bracket literal of no values written where a map is wanted is a map of no entries, the
        // way it is a list of no values where a list is wanted: the place says which.
        if let (Some(ty @ Type::Map(_, _)), Expr::List(items, _)) = (wanted, expression) {
            if items.is_empty() {
                let dst = self.value();
                self.emit(Inst::Map {
                    dst,
                    ty: ty.clone(),
                    keys: Vec::new(),
                    values: Vec::new(),
                });
                return Ok(dst);
            }
        }
        // A bracket literal written where a set is wanted is a set, the way it is a list where a list
        // is wanted: the place says which, and the values are kept once each in the order written.
        if let (Some(ty @ Type::Set(_)), Expr::List(items, _span)) = (wanted, expression) {
            let mut values = Vec::new();
            for item in items {
                values.push(self.lower_expression(item)?);
            }
            let dst = self.value();
            self.emit(Inst::Set {
                dst,
                ty: ty.clone(),
                values,
            });
            return Ok(dst);
        }
        // A list of no values has no value to take its element type from, so the place it is
        // written in says what it holds: `let xs: List<Int64> = [];`.
        if let (Some(ty @ Type::List(_)), Expr::List(items, _)) = (wanted, expression) {
            if items.is_empty() {
                let dst = self.value();
                self.emit(Inst::List {
                    dst,
                    ty: ty.clone(),
                    values: Vec::new(),
                });
                return Ok(dst);
            }
        }
        self.lower_expression(expression)
    }

    /// Name the current value of each name in this block, so a `phi` can take it from here.
    fn carry(&mut self, names: &[String]) -> Result<Carried, Diagnostic> {
        let mut carried = Vec::new();
        for name in names {
            let Some(binding) = self.lookup(name) else {
                continue;
            };
            let copy = self.value();
            self.emit(Inst::Copy {
                dst: copy,
                value: binding.value,
            });
            carried.push((name.clone(), binding.ty.clone(), copy));
        }
        Ok(carried)
    }

    /// Every enum case with this name, one entry for each enum that declares it, with the types of
    /// the fields the case carries.
    fn cases_named(&self, name: &str) -> Vec<(String, Vec<Type>)> {
        self.enums
            .iter()
            .filter_map(|definition| {
                definition
                    .cases
                    .iter()
                    .find(|(case, _)| case == name)
                    .map(|(_, fields)| (definition.name.clone(), fields.clone()))
            })
            .collect()
    }

    /// The types of the fields one case of one enum carries, when that enum declares it.
    fn case_fields(&self, enumeration: &str, case: &str) -> Option<Vec<Type>> {
        self.enums
            .iter()
            .find(|definition| definition.name == enumeration)
            .and_then(|definition| {
                definition
                    .cases
                    .iter()
                    .find(|(name, _)| name == case)
                    .map(|(_, fields)| fields.clone())
            })
    }

    /// `match (value) { when Case(f) { .. } }`: one block tests each arm's pattern in order, one
    /// block runs the arm that matched, and what the arms change is carried to the join by a
    /// `phi`, exactly as a branch's is. The value is tested with `is_case`, and a case's field is
    /// read with `case_field`, which names the case it reads.
    ///
    /// The arms the checker proved cover every value make the block after the last test
    /// unreachable, and that block is a `trap`: a value no arm matches is what the interpreter
    /// stops on, so a run that arrives there stops too rather than continuing with a value the
    /// program never chose.
    fn lower_match(&mut self, value: &Expr, arms: &[MatchArm]) -> Result<(), Diagnostic> {
        let mut assigned: Vec<String> = Vec::new();
        for arm in arms {
            for statement in &arm.body {
                self.names_assigned(statement, &mut assigned)?;
            }
        }
        assigned.retain(|name| self.lookup(name).is_some());
        let before: Vec<(String, Binding)> = assigned
            .iter()
            .filter_map(|name| self.lookup(name).map(|binding| (name.clone(), binding)))
            .collect();
        let matched = self.lower_expression(value)?;
        let matched_ty = self.type_of(value);
        if arms.is_empty() {
            // No arm matches anything, so the value is evaluated and the run stops where the
            // interpreter stops.
            self.terminate(Inst::Trap {
                reason: "no arm of this `match` matched the value".to_string(),
            });
            return Ok(());
        }
        let tests: Vec<BlockId> = arms.iter().map(|_| self.reserve_block()).collect();
        let bodies: Vec<BlockId> = arms.iter().map(|_| self.reserve_block()).collect();
        let fall_through = self.reserve_block();
        let join = self.reserve_block();
        let first = tests[0];
        self.terminate(Inst::Jump { target: first });
        let mut incoming: Vec<(BlockId, Carried)> = Vec::new();
        for (position, arm) in arms.iter().enumerate() {
            let next = tests.get(position + 1).copied().unwrap_or(fall_through);
            self.open_block(tests[position]);
            match self.pattern_test(&arm.pattern, matched_ty.as_ref(), matched)? {
                Some(condition) => self.terminate(Inst::Branch {
                    cond: condition,
                    then_block: bodies[position],
                    else_block: next,
                }),
                None => self.terminate(Inst::Jump {
                    target: bodies[position],
                }),
            }
            self.open_block(bodies[position]);
            self.push_scope();
            self.bind_pattern(&arm.pattern, matched_ty.as_ref(), matched)?;
            if let Some(guard) = &arm.guard {
                let condition = self.lower_expression(guard)?;
                let run = self.reserve_block();
                self.terminate(Inst::Branch {
                    cond: condition,
                    then_block: run,
                    else_block: next,
                });
                self.open_block(run);
            }
            self.lower_block(&arm.body)?;
            // The values are read after the arm's scope is closed: the names the pattern binds are
            // the arm's, and the join carries the enclosing bindings or nothing.
            self.leave_scope()?;
            if !self.terminated {
                let from = self.blocks[self.current].id;
                let carried = self.carry(&assigned)?;
                incoming.push((from, carried));
                self.terminate(Inst::Jump { target: join });
            }
            // Each arm starts from the values the names had where the `match` was written, so an
            // arm that changes one does not change what the next arm tests or runs with.
            for (name, binding) in &before {
                self.set(name, binding.value, binding.ty.clone(), binding.mutable);
            }
        }
        self.open_block(fall_through);
        self.terminate(Inst::Trap {
            reason: "no arm of this `match` matched the value".to_string(),
        });
        if incoming.is_empty() {
            return Ok(());
        }
        self.open_block(join);
        for (position, name) in assigned.iter().enumerate() {
            let ty = incoming[0].1[position].1.clone();
            let values: Vec<(BlockId, ValueId)> = incoming
                .iter()
                .map(|(block, carried)| (*block, carried[position].2))
                .collect();
            let dst = self.value();
            self.emit(Inst::Phi {
                dst,
                ty: ty.clone(),
                incoming: values,
            });
            self.set(name, dst, ty, true);
        }
        Ok(())
    }

    /// The condition an arm's pattern tests, or `None` when the pattern matches any value.
    fn pattern_test(
        &mut self,
        pattern: &Pattern,
        matched_ty: Option<&Type>,
        matched: ValueId,
    ) -> Result<Option<ValueId>, Diagnostic> {
        let Some(case) = self.pattern_case(pattern, matched_ty)? else {
            return Ok(None);
        };
        let dst = self.value();
        self.emit(Inst::IsCase {
            dst,
            value: matched,
            case,
        });
        Ok(Some(dst))
    }

    /// The case an arm's pattern names, when it names one: a pattern that writes the case, or a
    /// bare name the value's enum declares as a case that carries no fields. Any other bare name
    /// binds the whole value.
    fn pattern_case(
        &self,
        pattern: &Pattern,
        matched_ty: Option<&Type>,
    ) -> Result<Option<String>, Diagnostic> {
        match pattern {
            Pattern::Wildcard(_) => Ok(None),
            Pattern::Binding { name, .. } => {
                let Some(Type::Enum(enumeration)) = matched_ty else {
                    return Ok(None);
                };
                match self.case_fields(enumeration, name) {
                    Some(fields) if fields.is_empty() => Ok(Some(name.clone())),
                    _ => Ok(None),
                }
            }
            Pattern::Case { name, .. } => {
                let Some(Type::Enum(enumeration)) = matched_ty else {
                    return Err(not_lowered(
                        &format!(
                            "a `match` on a value whose type the lowering does not know, with an arm for the case `{name}`"
                        ),
                        pattern.span(),
                    ));
                };
                if self.case_fields(enumeration, name).is_none() {
                    return Err(not_lowered(
                        &format!("`{name}` is not a case of `{enumeration}`"),
                        pattern.span(),
                    ));
                }
                Ok(Some(name.clone()))
            }
        }
    }

    /// Bind the names a pattern gives the fields it reads, from the case it names.
    fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        matched_ty: Option<&Type>,
        matched: ValueId,
    ) -> Result<(), Diagnostic> {
        match pattern {
            Pattern::Wildcard(_) => Ok(()),
            Pattern::Binding { name, .. } => {
                if self.pattern_case(pattern, matched_ty)?.is_some() {
                    return Ok(());
                }
                let Some(ty) = matched_ty.cloned() else {
                    return Err(not_lowered(
                        "a `match` arm that binds a value whose type the lowering does not know",
                        pattern.span(),
                    ));
                };
                self.bind(name.clone(), matched, ty, false);
                Ok(())
            }
            Pattern::Case { name, bindings, .. } => {
                let Some(Type::Enum(enumeration)) = matched_ty else {
                    return Err(not_lowered(
                        &format!(
                            "a `match` on a value whose type the lowering does not know, with an arm for the case `{name}`"
                        ),
                        pattern.span(),
                    ));
                };
                let Some(fields) = self.case_fields(enumeration, name) else {
                    return Err(not_lowered(
                        &format!("`{name}` is not a case of `{enumeration}`"),
                        pattern.span(),
                    ));
                };
                for (index, binding) in bindings.iter().enumerate() {
                    let Some(binding) = binding else { continue };
                    let Some(ty) = fields.get(index) else {
                        return Err(not_lowered(
                            &format!("`{name}` carries no field at position {index}"),
                            pattern.span(),
                        ));
                    };
                    let dst = self.value();
                    self.emit(Inst::CaseField {
                        dst,
                        value: matched,
                        case: name.clone(),
                        index,
                    });
                    self.bind(binding.clone(), dst, ty.clone(), false);
                }
                Ok(())
            }
        }
    }

    /// `while (cond) { body }`: the names the body changes are carried by a `phi` in the header,
    /// one incoming value from before the loop and one from the end of the body.
    fn lower_while(&mut self, cond: &Expr, body: &[Stmt], span: Span) -> Result<(), Diagnostic> {
        let mut assigned: Vec<String> = Vec::new();
        for statement in body {
            self.names_assigned(statement, &mut assigned)?;
        }
        // A `var` the body declares itself is the body's: it is not bound where the loop starts, so
        // the loop does not carry it.
        assigned.retain(|name| self.lookup(name).is_some());
        let preheader = self.blocks[self.current].id;
        let header = self.reserve_block();
        let body_block = self.reserve_block();
        let exit = self.reserve_block();
        // A copy in the preheader for each name the loop carries, so the phi's incoming value is
        // defined in the block it comes from wherever the value was made.
        let mut carried: Carried = Vec::new();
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
            carried.push((name.clone(), binding.ty.clone(), copy));
        }
        self.terminate(Inst::Jump { target: header });
        self.open_block(header);
        let header_index = self.current;
        let mut phis: Carried = Vec::new();
        for (name, ty, incoming) in &carried {
            let dst = self.value();
            self.emit(Inst::Phi {
                dst,
                ty: ty.clone(),
                incoming: vec![(preheader, *incoming)],
            });
            self.set(name, dst, ty.clone(), true);
            phis.push((name.clone(), ty.clone(), dst));
        }
        let condition = self.lower_expression(cond)?;
        // The block that branches is the one the condition ends in, and a condition that is a
        // chain of `&&` and `||` ends in a block of its own: the loop's exit is entered from the
        // block that actually branches, not from the header, so the values the loop carries are
        // named again here for the exit's phi to take from this block.
        let test_block = self.blocks[self.current].id;
        let mut on_test: Vec<ValueId> = Vec::new();
        for (_, _, dst) in &phis {
            let copy = self.value();
            self.emit(Inst::Copy {
                dst: copy,
                value: *dst,
            });
            on_test.push(copy);
        }
        self.terminate(Inst::Branch {
            cond: condition,
            then_block: body_block,
            else_block: exit,
        });
        self.loops.push(LoopContext {
            header,
            exit,
            frame: self.deferred.len(),
            carried: phis.iter().map(|(name, _, _)| name.clone()).collect(),
            breaks: Vec::new(),
            continues: Vec::new(),
        });
        self.open_block(body_block);
        self.push_scope();
        self.lower_block(body)?;
        self.leave_scope()?;
        let context = self.loops.pop().expect("the loop was pushed above");
        // The block that goes back to the header is the body's last block, which is a branch's
        // join when the body ends in one, and it is what the header's phi has to name.
        let back = if self.terminated {
            None
        } else {
            let back = self.blocks[self.current].id;
            let values = self.carry(&context.carried)?;
            self.terminate(Inst::Jump { target: header });
            Some((back, values))
        };
        for (position, (_, _, _)) in phis.iter().enumerate() {
            let mut incoming = vec![(preheader, carried[position].2)];
            for (block, values) in &context.continues {
                incoming.push((*block, values[position].2));
            }
            if let Some((block, values)) = &back {
                incoming.push((*block, values[position].2));
            }
            let insts = &mut self.blocks[header_index].insts;
            if let Inst::Phi { incoming: slot, .. } = &mut insts[position] {
                *slot = incoming;
            }
        }
        // What the loop leaves behind is a phi in the block after it, one incoming value from the
        // header's test and one from each `break`, so a loop that encloses this one, or a branch
        // that does, takes the value from the block it is defined in.
        self.open_block(exit);
        for (position, (name, ty, _dst)) in phis.iter().enumerate() {
            let mut incoming = vec![(test_block, on_test[position])];
            for (block, values) in &context.breaks {
                incoming.push((*block, values[position].2));
            }
            let value = self.value();
            self.emit(Inst::Phi {
                dst: value,
                ty: ty.clone(),
                incoming,
            });
            self.set(name, value, ty.clone(), true);
        }
        Ok(())
    }

    /// `for (item in iterable) { .. }` over a list or a range.
    ///
    /// A list's length is known only when the program runs, so the loop is written as the `while`
    /// it is: the iterable is bound to a name of the lowering's own before the first turn, its
    /// length is read once, and a counter walks the positions. A range is the numbers themselves, so
    /// its two bounds are read out of the value once and the counter walks them. In both cases the
    /// counter is advanced at the top of the body rather than at its end, so a `continue` advances
    /// it too, which is what the interpreter does, and the iterable is read once, so a body that
    /// rebinds the variable the loop was given keeps walking what the loop was given.
    fn lower_for(
        &mut self,
        item: &str,
        item_span: Span,
        iterable: &Expr,
        body: &[Stmt],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some(ty) = self.type_of(iterable) else {
            return Err(not_lowered(
                "a `for` over a value whose type this lowering does not read",
                span,
            ));
        };
        if !matches!(
            ty,
            Type::List(_) | Type::Range | Type::Map(_, _) | Type::Set(_)
        ) {
            return Err(not_lowered(
                &format!(
                    "a `for` over {}, where a list, a map, a set or a range is what this lowering walks",
                    ty.written()
                ),
                span,
            ));
        }
        let nth = self.for_count;
        self.for_count += 1;
        let index = format!("#for{nth}.index");
        let var = |name: &str| Expr::Var {
            name: name.to_string(),
            span,
        };
        let bind = |kind: BindKind, name: &str, value: Expr| Stmt::Let {
            kind,
            name: name.to_string(),
            name_span: span,
            annotation: None,
            value,
            span,
        };
        let one = || Expr::Int(1, span);
        let mut setup = Vec::new();
        // What the counter is compared against, and what the item is on each turn.
        let (limit, item_value) = match ty {
            Type::Set(element) => {
                // A `for` over a set walks its values, in the order they were first written, so the
                // loop reads them as a list and walks that.
                let value = self.lower_expression(iterable)?;
                let items_value = self.value();
                self.emit(Inst::SetValues {
                    dst: items_value,
                    set: value,
                });
                let items = format!("#for{nth}.items");
                let count = format!("#for{nth}.count");
                self.bind(items.clone(), items_value, Type::List(element), false);
                setup.push(bind(
                    BindKind::Let,
                    &count,
                    Expr::Call {
                        callee: crate::checker::LEN.to_string(),
                        callee_span: span,
                        args: vec![Arg {
                            name: None,
                            name_span: None,
                            value: var(&items),
                        }],
                        span,
                    },
                ));
                setup.push(bind(BindKind::Var, &index, Expr::Int(-1, span)));
                (
                    var(&count),
                    Expr::Index {
                        value: Box::new(var(&items)),
                        index: Box::new(var(&index)),
                        span: item_span,
                    },
                )
            }
            Type::Map(key, _) => {
                // A `for` over a map walks its keys, in the order they were first written, so the
                // loop reads the keys as a list and walks that.
                let value = self.lower_expression(iterable)?;
                let keys = self.value();
                self.emit(Inst::MapKeys {
                    dst: keys,
                    map: value,
                });
                let items = format!("#for{nth}.items");
                let count = format!("#for{nth}.count");
                self.bind(items.clone(), keys, Type::List(key), false);
                setup.push(bind(
                    BindKind::Let,
                    &count,
                    Expr::Call {
                        callee: crate::checker::LEN.to_string(),
                        callee_span: span,
                        args: vec![Arg {
                            name: None,
                            name_span: None,
                            value: var(&items),
                        }],
                        span,
                    },
                ));
                setup.push(bind(BindKind::Var, &index, Expr::Int(-1, span)));
                (
                    var(&count),
                    Expr::Index {
                        value: Box::new(var(&items)),
                        index: Box::new(var(&index)),
                        span: item_span,
                    },
                )
            }
            Type::List(_) => {
                let items = format!("#for{nth}.items");
                let count = format!("#for{nth}.count");
                // `let #items = <iterable>;` — the loop walks the value it was given, once.
                setup.push(bind(BindKind::Let, &items, iterable.clone()));
                // `let #count = len(#items);` — the length is read before the first turn.
                setup.push(bind(
                    BindKind::Let,
                    &count,
                    Expr::Call {
                        callee: crate::checker::LEN.to_string(),
                        callee_span: span,
                        args: vec![Arg {
                            name: None,
                            name_span: None,
                            value: var(&items),
                        }],
                        span,
                    },
                ));
                // `var #index = -1;` — the counter counts the turn the body is on, one behind it.
                setup.push(bind(BindKind::Var, &index, Expr::Int(-1, span)));
                (
                    var(&count),
                    Expr::Index {
                        value: Box::new(var(&items)),
                        index: Box::new(var(&index)),
                        span: item_span,
                    },
                )
            }
            Type::Range => {
                // The range is read once, and its two bounds are read out of the value: a range is a
                // value of its own, so a program that holds one in a `let` or takes one as a
                // parameter walks it the same way a loop head does.
                let value = self.lower_expression(iterable)?;
                let from = format!("#for{nth}.from");
                let to = format!("#for{nth}.to");
                let start = self.value();
                self.emit(Inst::RangeFrom { dst: start, value });
                let end = self.value();
                self.emit(Inst::RangeTo { dst: end, value });
                self.bind(from.clone(), start, Type::I64, false);
                self.bind(to.clone(), end, Type::I64, false);
                setup.push(bind(
                    BindKind::Var,
                    &index,
                    Expr::Binary {
                        op: BinOp::Sub,
                        lhs: Box::new(var(&from)),
                        rhs: Box::new(one()),
                        span,
                    },
                ));
                (var(&to), var(&index))
            }
            _ => unreachable!("the type is checked above"),
        };
        let mut inner = vec![
            // `#index = #index + 1;` first, so a `continue` in the body still moves the counter.
            Stmt::Assign {
                name: index.clone(),
                name_span: span,
                value: Expr::Binary {
                    op: BinOp::Add,
                    lhs: Box::new(var(&index)),
                    rhs: Box::new(one()),
                    span,
                },
                span,
            },
            // `let item = <the value of this turn>;`
            Stmt::Let {
                kind: BindKind::Let,
                name: item.to_string(),
                name_span: item_span,
                annotation: None,
                value: item_value,
                span: item_span,
            },
        ];
        inner.extend(body.iter().cloned());
        // `while (#index + 1 < <limit>) { .. }`
        setup.push(Stmt::While {
            cond: Expr::Binary {
                op: BinOp::Lt,
                lhs: Box::new(Expr::Binary {
                    op: BinOp::Add,
                    lhs: Box::new(var(&index)),
                    rhs: Box::new(one()),
                    span,
                }),
                rhs: Box::new(limit),
                span,
            },
            body: inner,
            span,
        });
        for statement in &setup {
            self.lower_statement(statement)?;
        }
        Ok(())
    }

    /// `loop { .. }`: the shape `while` has, without a test. The header is where the values the
    /// body changes are named again and where a `continue` goes back to, and the body is entered
    /// from the header, so a loop whose body leaves by `break` or `return` lowers the same way a
    /// `while` does.
    fn lower_loop(&mut self, body: &[Stmt], span: Span) -> Result<(), Diagnostic> {
        let mut assigned: Vec<String> = Vec::new();
        for statement in body {
            self.names_assigned(statement, &mut assigned)?;
        }
        assigned.retain(|name| self.lookup(name).is_some());
        let preheader = self.blocks[self.current].id;
        let header = self.reserve_block();
        let body_block = self.reserve_block();
        let exit = self.reserve_block();
        let mut carried: Carried = Vec::new();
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
            carried.push((name.clone(), binding.ty.clone(), copy));
        }
        self.terminate(Inst::Jump { target: header });
        self.open_block(header);
        let header_index = self.current;
        let mut phis: Carried = Vec::new();
        for (name, ty, incoming) in &carried {
            let dst = self.value();
            self.emit(Inst::Phi {
                dst,
                ty: ty.clone(),
                incoming: vec![(preheader, *incoming)],
            });
            self.set(name, dst, ty.clone(), true);
            phis.push((name.clone(), ty.clone(), dst));
        }
        self.terminate(Inst::Jump { target: body_block });
        self.loops.push(LoopContext {
            header,
            exit,
            frame: self.deferred.len(),
            carried: phis.iter().map(|(name, _, _)| name.clone()).collect(),
            breaks: Vec::new(),
            continues: Vec::new(),
        });
        self.open_block(body_block);
        self.push_scope();
        self.lower_block(body)?;
        self.leave_scope()?;
        let context = self.loops.pop().expect("the loop was pushed above");
        let back = if self.terminated {
            None
        } else {
            let back = self.blocks[self.current].id;
            let values = self.carry(&context.carried)?;
            self.terminate(Inst::Jump { target: header });
            Some((back, values))
        };
        for (position, (_, _, _)) in phis.iter().enumerate() {
            let mut incoming = vec![(preheader, carried[position].2)];
            for (block, values) in &context.continues {
                incoming.push((*block, values[position].2));
            }
            if let Some((block, values)) = &back {
                incoming.push((*block, values[position].2));
            }
            let insts = &mut self.blocks[header_index].insts;
            if let Inst::Phi { incoming: slot, .. } = &mut insts[position] {
                *slot = incoming;
            }
        }
        // The header always goes on into the body, so the block after a `loop` is entered by its
        // `break`s and by nothing else. A loop with no `break` never reaches it: the loop leaves the
        // block it was written in ended, which is what makes a function whose body is a loop that
        // only returns a function that returns.
        if context.breaks.is_empty() {
            return Ok(());
        }
        self.open_block(exit);
        for (position, (name, ty, _dst)) in phis.iter().enumerate() {
            let mut incoming = Vec::new();
            for (block, values) in &context.breaks {
                incoming.push((*block, values[position].2));
            }
            let value = self.value();
            self.emit(Inst::Phi {
                dst: value,
                ty: ty.clone(),
                incoming,
            });
            self.set(name, value, ty.clone(), true);
        }
        Ok(())
    }

    /// `guard (cond) else { .. }`: the else runs when the condition does not hold, and it leaves
    /// the scope it guards, so the rest of the block runs only on the path where it held.
    fn lower_guard(
        &mut self,
        condition: &Expr,
        otherwise: &[Stmt],
        span: Span,
    ) -> Result<(), Diagnostic> {
        if self.type_of(condition) != Some(Type::Bool) {
            return Err(not_lowered("a `guard` whose condition is not a Bool", span));
        }
        let condition = self.lower_expression(condition)?;
        let rest = self.reserve_block();
        let otherwise_block = self.reserve_block();
        self.terminate(Inst::Branch {
            cond: condition,
            then_block: rest,
            else_block: otherwise_block,
        });
        self.open_block(otherwise_block);
        self.push_scope();
        self.lower_block(otherwise)?;
        self.pop_scope();
        if !self.terminated {
            return Err(not_lowered(
                "a `guard` whose else falls through instead of leaving",
                span,
            ));
        }
        self.open_block(rest);
        Ok(())
    }

    /// `break` leaves the loop; `continue` goes back to its test. Both carry the values the loop
    /// keeps, so the block they jump from is a predecessor of the block they land in.
    fn lower_jump_out(&mut self, is_break: bool, span: Span) -> Result<(), Diagnostic> {
        let Some(context) = self.loops.last() else {
            return Err(not_lowered(
                if is_break {
                    "a `break` outside a loop"
                } else {
                    "a `continue` outside a loop"
                },
                span,
            ));
        };
        let names = context.carried.clone();
        let target = if is_break {
            context.exit
        } else {
            context.header
        };
        let frame = context.frame;
        // A `break` or a `continue` leaves the scopes inside the loop body, so the blocks they
        // deferred run here, innermost first, before the jump carries the values out.
        self.run_defers(frame)?;
        let values = self.carry(&names)?;
        let from = self.blocks[self.current].id;
        self.terminate(Inst::Jump { target });
        let context = self.loops.last_mut().expect("the loop is still open");
        if is_break {
            context.breaks.push((from, values));
        } else {
            context.continues.push((from, values));
        }
        Ok(())
    }

    /// The names a statement changes, through the branches and blocks it contains.
    ///
    /// A loop of its own inside one of these is refused: its values leave through its own exit,
    /// and carrying them into an enclosing branch's join is the increment that follows.
    fn names_assigned(&self, statement: &Stmt, out: &mut Vec<String>) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Assign { name, .. } => {
                if !out.contains(name) {
                    out.push(name.clone());
                }
                Ok(())
            }
            Stmt::While { body, .. } => {
                for inner in body {
                    self.names_assigned(inner, out)?;
                }
                Ok(())
            }
            Stmt::Loop { body, .. } => {
                for inner in body {
                    self.names_assigned(inner, out)?;
                }
                Ok(())
            }
            Stmt::For { body, .. } => {
                // The loop's own counter and item are names of the loop's own, bound inside it, so
                // what it changes outside itself is what its body changes.
                for inner in body {
                    self.names_assigned(inner, out)?;
                }
                Ok(())
            }
            Stmt::If {
                then_branch,
                else_branch,
                ..
            } => {
                for inner in then_branch {
                    self.names_assigned(inner, out)?;
                }
                if let Some(branch) = else_branch {
                    match branch {
                        ElseBranch::Block(statements) => {
                            for inner in statements {
                                self.names_assigned(inner, out)?;
                            }
                        }
                        ElseBranch::If(inner) => self.names_assigned(inner, out)?,
                    }
                }
                Ok(())
            }
            Stmt::Block { stmts, .. } => {
                for inner in stmts {
                    self.names_assigned(inner, out)?;
                }
                Ok(())
            }
            Stmt::Defer { body, .. } => {
                // A deferred block runs when its scope exits, so a name it changes is a name the
                // scope changes, and a loop or a branch that holds the scope carries it.
                for inner in body {
                    self.names_assigned(inner, out)?;
                }
                Ok(())
            }
            Stmt::Match { arms, .. } => {
                for arm in arms {
                    for inner in &arm.body {
                        self.names_assigned(inner, out)?;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The instruction an expression produced carries the expression's own range, not the range of
    /// the last thing lowering it looked at: a `+` is written where the `+` is, and its operands are
    /// written inside it.
    fn lower_expression(&mut self, expression: &Expr) -> Result<ValueId, Diagnostic> {
        let before = self.emitted;
        let value = self.lower_expression_inner(expression)?;
        // Only the instruction this expression itself emitted is written where the expression is.
        // A name read answers a value it did not make, and a block answers the value its last
        // expression made; stamping either would move an earlier instruction's range here.
        if self.emitted > before && self.defined_at.get(&value) == Some(&self.emitted) {
            self.stamp(value, expression.span());
        }
        Ok(value)
    }

    /// Give the instruction that defines `value` the range it was written from.
    fn stamp(&mut self, value: ValueId, span: Span) {
        for block in &mut self.blocks {
            for (position, inst) in block.insts.iter().enumerate() {
                if inst.defined() == Some(value) {
                    if let Some(slot) = block.spans.get_mut(position) {
                        *slot = span;
                    }
                    return;
                }
            }
        }
    }

    fn lower_expression_inner(&mut self, expression: &Expr) -> Result<ValueId, Diagnostic> {
        self.span = expression.span();
        self.line = self
            .source
            .line_col(expression.span().start)
            .0
            .try_into()
            .unwrap_or(u32::MAX);
        match expression {
            // A borrow lends a handle for one call and takes it back: the value lent is the handle
            // itself, and which name owns it afterwards is the checker's business (part 11 §11.5).
            Expr::Borrow { value, .. } => self.lower_expression(value),
            Expr::Int(value, span) => {
                let Ok(value) = i64::try_from(*value) else {
                    return Err(not_lowered("an integer literal outside Int64", *span));
                };
                Ok(self.constant(Constant::Int(value)))
            }
            Expr::Float(value, _) => Ok(self.constant(Constant::Float(*value))),
            Expr::Bool(value, _) => Ok(self.constant(Constant::Bool(*value))),
            Expr::Str(text, _) => Ok(self.constant(Constant::Str(text.clone()))),
            Expr::Var { name, span } => match self.lookup(name) {
                Some(binding) => Ok(binding.value),
                None => {
                    // A name the enclosing body binds is a capture: the lambda reads a copy of the
                    // value it has where the lambda is written (part 08 §8.5).
                    if let Some(binding) = self.outer_read(name) {
                        return Ok(binding.value);
                    }
                    // A function the module declares, named as a value: the function itself, not a
                    // call of it.
                    if let Some(signature) =
                        self.signatures.iter().find(|other| &other.name == name)
                    {
                        let dst = self.value();
                        self.emit(Inst::Func {
                            dst,
                            ty: Type::Function(
                                signature.params.clone(),
                                Box::new(signature.result.clone()),
                            ),
                            name: name.clone(),
                        });
                        return Ok(dst);
                    }
                    // A case that carries no fields is written without parentheses and is a
                    // value rather than a name: `None` builds `None` of the only enum that
                    // declares a case by that name.
                    let owners = self.cases_named(name);
                    if let [(enumeration, fields)] = owners.as_slice() {
                        if fields.is_empty() {
                            let dst = self.value();
                            self.emit(Inst::Case {
                                dst,
                                enumeration: enumeration.clone(),
                                case: name.clone(),
                                fields: Vec::new(),
                            });
                            return Ok(dst);
                        }
                    }
                    if owners.len() > 1 {
                        let names: Vec<String> = owners
                            .iter()
                            .map(|(enumeration, _)| format!("`{enumeration}`"))
                            .collect();
                        return Err(not_lowered(
                            &format!(
                                "`{name}`, which is a case of more than one enum: {}; the lowering reads no expected type, so which case this names is not known here",
                                names.join(", ")
                            ),
                            *span,
                        ));
                    }
                    Err(not_lowered(
                        &format!("the name `{name}`, which is not a `let` this block lowered"),
                        *span,
                    ))
                }
            },
            Expr::Unary { op, operand, span } => match op {
                UnOp::Neg => {
                    let value = self.lower_expression(operand)?;
                    // YIR has no instruction that negates a value, so a prefix `-` is the
                    // subtraction it means: zero minus the operand, in the operand's own type. On
                    // `Float64` that answers what `-` answers, `-0.0` included, which the language
                    // prints as `0` (part 07 §7.3).
                    let zero = match self.type_of(operand) {
                        Some(Type::I64) => Constant::Int(0),
                        Some(Type::F64) => Constant::Float(0.0),
                        _ => {
                            return Err(not_lowered(
                                "a `-` on something that is not a number",
                                *span,
                            ));
                        }
                    };
                    let zero = self.constant(zero);
                    Ok(self.binary(Op::Sub, zero, value))
                }
                UnOp::Not => {
                    if self.type_of(operand) != Some(Type::Bool) {
                        return Err(not_lowered("a `!` on something that is not a Bool", *span));
                    }
                    let value = self.lower_expression(operand)?;
                    let dst = self.value();
                    self.emit(Inst::Not { dst, value });
                    Ok(dst)
                }
            },
            Expr::Binary { op, lhs, rhs, span } => {
                let (Some(left_type), Some(right_type)) = (self.type_of(lhs), self.type_of(rhs))
                else {
                    return Err(not_lowered(
                        &format!(
                            "`{}` on a value whose type the lowering does not know",
                            op.symbol()
                        ),
                        *span,
                    ));
                };
                // One operation takes two values of one type: `1 + 1.0` has no instruction here,
                // and the checker's own conversion is what a program writes to mix them.
                if left_type != right_type {
                    return Err(not_lowered(
                        &format!(
                            "`{}` on a {} and a {}",
                            op.symbol(),
                            left_type.written(),
                            right_type.written()
                        ),
                        *span,
                    ));
                }
                // `and` and `or` read the left side first and the right side only when the left
                // does not decide the answer, so they are branches rather than one operation.
                if matches!(op, BinOp::And | BinOp::Or) {
                    if left_type != Type::Bool {
                        return Err(not_lowered(
                            &format!("`{}` on a {}", op.symbol(), left_type.written()),
                            *span,
                        ));
                    }
                    return self.lower_short_circuit(*op, lhs, rhs);
                }
                let left = self.lower_expression(lhs)?;
                let right = self.lower_expression(rhs)?;
                let instruction = match op {
                    BinOp::Add => Op::Add,
                    BinOp::Sub => Op::Sub,
                    BinOp::Mul => Op::Mul,
                    BinOp::Div => Op::Div,
                    BinOp::Rem => Op::Rem,
                    BinOp::Eq => Op::Eq,
                    BinOp::NotEq => Op::NotEq,
                    BinOp::Lt => Op::Lt,
                    BinOp::Le => Op::Le,
                    // `a > b` is `b < a` and `a >= b` is `b <= a`: YIR carries one order.
                    BinOp::Gt => return Ok(self.binary(Op::Lt, right, left)),
                    BinOp::Ge => return Ok(self.binary(Op::Le, right, left)),
                    other => return Err(not_lowered(&format!("`{}`", other.symbol()), *span)),
                };
                if !instruction.takes(&left_type) {
                    return Err(not_lowered(
                        &format!("`{}` on a {}", op.symbol(), left_type.written()),
                        *span,
                    ));
                }
                // A `+` on two texts may append to the left one where it is, when the analysis
                // proves the appends from this one on are the text's own and the back end finds
                // its run ending at the arena's next allocation (`compiler/src/unique.rs`).
                let appends = instruction == Op::Add
                    && left_type == Type::String
                    && self.in_place_text_appends.contains(&span.start);
                Ok(self.binary_with(instruction, left, right, appends))
            }
            Expr::Call {
                callee, args, span, ..
            } => {
                // A task is started here and runs to completion inside the instruction the spawn
                // becomes, so there is nothing left to switch to and nothing to wait for at a
                // `join` (`docs/ydi.md`). What the back end reaches is `spawn` of a function of
                // this module that takes nothing and returns `Unit`: a task's result would need a
                // place to be kept and a way to be read, and this increment keeps none, so a
                // `spawn` of a function that answers something is refused here rather than
                // dropped.
                if callee == crate::checker::SPAWN {
                    if args.len() != 1 {
                        return Err(not_lowered(
                            &format!("`spawn` with {} arguments, where it takes one", args.len()),
                            *span,
                        ));
                    }
                    let Expr::Var { name, .. } = &args[0].value else {
                        return Err(not_lowered(
                            "a `spawn` of something other than a function of this module",
                            *span,
                        ));
                    };
                    let Some(signature) = self.signatures.iter().find(|other| &other.name == name)
                    else {
                        return Err(not_lowered(
                            &format!("a `spawn` of `{name}`, which this module does not declare"),
                            *span,
                        ));
                    };
                    if !signature.params.is_empty() {
                        return Err(not_lowered(
                            &format!(
                                "a `spawn` of `{name}`, which takes {}: the back end starts a \
                                 task from a function that takes nothing, so the arguments it would \
                                 need have nowhere to be carried",
                                signature.params.len()
                            ),
                            *span,
                        ));
                    }
                    if signature.result != Type::Unit {
                        return Err(not_lowered(
                            &format!(
                                "a `spawn` of `{name}`, which returns {}: the back end runs a task \
                                 to completion inside the `spawn` and keeps no result, so it reaches \
                                 `spawn` of a function that returns `Unit`",
                                signature.result.written()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::Spawn {
                        dst,
                        function: name.clone(),
                        offset: span.start as u32,
                        line: self.source.line_col(span.start).0,
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::JOIN {
                    if args.len() != 1 {
                        return Err(not_lowered(
                            &format!("`join` with {} arguments, where it takes one", args.len()),
                            *span,
                        ));
                    }
                    // The handle is read, and the join runs the queue until the task it names has
                    // finished: a task does not run where it is spawned, it runs when a join drains
                    // the queue or when the run ends (part 13 §13.4). The join itself answers
                    // `Unit`, which is the value the source's `join` expression has.
                    let handle = self.lower_expression(&args[0].value)?;
                    self.emit(Inst::Join { value: handle });
                    let dst = self.value();
                    self.emit(Inst::Const {
                        dst,
                        value: Constant::Unit,
                    });
                    return Ok(dst);
                }
                // The types the callee takes, read before the arguments are: a `none` written as an
                // argument has no type of its own, so the parameter's type is what it is built with.
                let expected: Vec<Type> = if let Some(definition) =
                    self.structs.iter().find(|other| &other.name == callee)
                {
                    definition.fields.iter().map(|(_, ty)| ty.clone()).collect()
                } else if let Some(signature) =
                    self.signatures.iter().find(|other| &other.name == callee)
                {
                    signature.params.clone()
                } else if let [(_, fields)] = self.cases_named(callee).as_slice() {
                    fields.clone()
                } else {
                    Vec::new()
                };
                let mut lowered = Vec::new();
                for (position, arg) in args.iter().enumerate() {
                    if arg.name.is_some() {
                        return Err(not_lowered("a named argument", *span));
                    }
                    let wanted = expected.get(position).cloned();
                    lowered.push(self.lower_wanted(&arg.value, wanted.as_ref())?);
                }
                // A call of a name the block bound to a function value is a call through the value.
                if let Some(binding) = self.lookup(callee) {
                    if let Type::Function(inputs, output) = binding.ty.clone() {
                        if inputs.len() != lowered.len() {
                            return Err(not_lowered(
                                &format!(
                                    "a call through `{callee}` with {} {}, where it takes {}",
                                    lowered.len(),
                                    if lowered.len() == 1 {
                                        "argument"
                                    } else {
                                        "arguments"
                                    },
                                    inputs.len()
                                ),
                                *span,
                            ));
                        }
                        let dst = self.value();
                        self.emit(Inst::CallValue {
                            dst,
                            ty: (*output).clone(),
                            callee: binding.value,
                            args: lowered,
                            offset: span.start as u32,
                            line: self.source.line_col(span.start).0 as u32,
                        });
                        return Ok(dst);
                    }
                }
                if let Some(definition) = self.structs.iter().find(|other| &other.name == callee) {
                    if definition.fields.len() != lowered.len() {
                        return Err(not_lowered(
                            &format!(
                                "`{callee}` is built with {} {}, and it declares {} {}",
                                lowered.len(),
                                if lowered.len() == 1 {
                                    "field"
                                } else {
                                    "fields"
                                },
                                definition.fields.len(),
                                if definition.fields.len() == 1 {
                                    "field"
                                } else {
                                    "fields"
                                }
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::Build {
                        dst,
                        name: callee.clone(),
                        fields: lowered,
                    });
                    return Ok(dst);
                }
                if callee == "print" {
                    let dst = self.value();
                    // The instruction is emitted from the call, so it carries the call's range, not
                    // the range of the last argument lowered for it.
                    self.span = *span;
                    self.emit(Inst::Print { values: lowered });
                    self.emit(Inst::Const {
                        dst,
                        value: Constant::Unit,
                    });
                    return Ok(dst);
                }
                if callee == "some" {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`some` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::Some {
                        dst,
                        value: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::GET || callee == crate::checker::HAS {
                    if lowered.len() != 2 {
                        return Err(not_lowered(
                            &format!(
                                "`{callee}` with {} arguments, where it takes two",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if let Some(Type::Set(_)) = self.type_of(&args[0].value) {
                        let dst = self.value();
                        if callee == crate::checker::GET {
                            return Err(not_lowered(
                                "a `get` of a set, where a set holds its values rather than reading them by key",
                                *span,
                            ));
                        }
                        self.emit(Inst::SetHas {
                            dst,
                            set: lowered[0],
                            value: lowered[1],
                        });
                        return Ok(dst);
                    }
                    let Some(Type::Map(_, value)) = self.type_of(&args[0].value) else {
                        return Err(not_lowered(
                            &format!(
                                "a `{callee}` of {}, where a map is what a key is read from",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    };
                    let dst = self.value();
                    if callee == crate::checker::GET {
                        self.emit(Inst::MapGet {
                            dst,
                            ty: Type::Optional(value),
                            map: lowered[0],
                            key: lowered[1],
                        });
                    } else {
                        self.emit(Inst::MapHas {
                            dst,
                            map: lowered[0],
                            key: lowered[1],
                        });
                    }
                    return Ok(dst);
                }
                if callee == crate::checker::KEYS || callee == crate::checker::VALUES {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`{callee}` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if !matches!(self.type_of(&args[0].value), Some(Type::Map(_, _))) {
                        return Err(not_lowered(
                            &format!(
                                "a `{callee}` of {}, where a map is what has them",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    if callee == crate::checker::KEYS {
                        self.emit(Inst::MapKeys {
                            dst,
                            map: lowered[0],
                        });
                    } else {
                        self.emit(Inst::MapValues {
                            dst,
                            map: lowered[0],
                        });
                    }
                    return Ok(dst);
                }
                if callee == crate::checker::RANGE {
                    if lowered.len() != 2 {
                        return Err(not_lowered(
                            &format!(
                                "`range` with {} arguments, where it takes two",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::Range {
                        dst,
                        from: lowered[0],
                        to: lowered[1],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::READ_BYTES {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`read_bytes` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[0].value) != Some(Type::String) {
                        return Err(not_lowered(
                            &format!(
                                "a `read_bytes` of {}, where a text is what names a file",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::ReadBytes {
                        dst,
                        path: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::OPEN || callee == crate::checker::CREATE {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`{callee}` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[0].value) != Some(Type::String) {
                        return Err(not_lowered(
                            &format!(
                                "a `{callee}` of {}, where a text is what names a file",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(|| {
                                        "a value of no type this lowering reads".to_string()
                                    })
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::Open {
                        dst,
                        path: lowered[0],
                        create: callee == crate::checker::CREATE,
                    });
                    // The scope that opened it releases it, wherever the handle ends up bound.
                    self.own_handle(dst);
                    return Ok(dst);
                }
                if callee == crate::checker::READ_TEXT {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`read_text` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::ReadText {
                        dst,
                        file: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::WRITE_TEXT {
                    if lowered.len() != 2 {
                        return Err(not_lowered(
                            &format!(
                                "`write_text` with {} arguments, where it takes two",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    self.emit(Inst::WriteText {
                        file: lowered[0],
                        text: lowered[1],
                    });
                    let dst = self.value();
                    self.emit(Inst::Const {
                        dst,
                        value: Constant::Unit,
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::FLOAT_PARSE {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`float_parse` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::FloatParse {
                        dst,
                        text: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::TEXT_SLICE {
                    if lowered.len() != 3 {
                        return Err(not_lowered(
                            &format!(
                                "`text_slice` with {} arguments, where it takes three",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[0].value) != Some(Type::String) {
                        return Err(not_lowered(
                            &format!(
                                "a `text_slice` of {}, where a text is what is cut",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    for bound in &args[1..] {
                        if self.type_of(&bound.value) != Some(Type::I64) {
                            return Err(not_lowered(
                                "a `text_slice` at a bound that is not an `Int64`",
                                *span,
                            ));
                        }
                    }
                    let dst = self.value();
                    self.emit(Inst::TextSlice {
                        dst,
                        text: lowered[0],
                        from: lowered[1],
                        to: lowered[2],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::TEXT_BYTE {
                    if lowered.len() != 2 {
                        return Err(not_lowered(
                            &format!(
                                "`text_byte` with {} arguments, where it takes two",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[0].value) != Some(Type::String) {
                        return Err(not_lowered(
                            &format!(
                                "a `text_byte` of {}, where a text is what a byte is read from",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[1].value) != Some(Type::I64) {
                        return Err(not_lowered(
                            "a `text_byte` at a position that is not an `Int64`",
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::TextByte {
                        dst,
                        text: lowered[0],
                        position: lowered[1],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::TEXT_LENGTH {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`text_length` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[0].value) != Some(Type::String) {
                        return Err(not_lowered(
                            &format!(
                                "a `text_length` of {}, where a text is what has bytes to count",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::TextLength {
                        dst,
                        value: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::INT_TEXT {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`int_text` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::IntText {
                        dst,
                        value: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::FLOAT_TEXT {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`float_text` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::FloatText {
                        dst,
                        value: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::LEN {
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!("`len` with {} arguments, where it takes one", lowered.len()),
                            *span,
                        ));
                    }
                    // A list's length is a value the module reads; a map's and a set's are not in
                    // this subset, and a text's length is a count of bytes, not of positions.
                    if !matches!(
                        self.type_of(&args[0].value),
                        Some(Type::List(_)) | Some(Type::Map(_, _)) | Some(Type::Set(_))
                    ) {
                        return Err(not_lowered(
                            &format!(
                                "a `len` of {}, where `length` is what a list or a map has",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    self.emit(Inst::Length {
                        dst,
                        value: lowered[0],
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::PUSH {
                    if lowered.len() != 2 {
                        return Err(not_lowered(
                            &format!(
                                "`push` with {} arguments, where it takes two",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if !matches!(self.type_of(&args[0].value), Some(Type::List(_))) {
                        return Err(not_lowered(
                            &format!(
                                "a `push` onto {}, where a list is what a position is added to",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    }
                    let dst = self.value();
                    // The push grows its list where it is only when the analysis proves the list is
                    // this push's alone (`compiler/src/unique.rs`).
                    let in_place = self.in_place_pushes.contains(&span.start);
                    self.emit(Inst::Append {
                        dst,
                        value: lowered[0],
                        element: lowered[1],
                        in_place,
                    });
                    return Ok(dst);
                }
                if callee == crate::checker::PANIC {
                    // A stop with a report: the message the program built, and where it is written,
                    // so the run names the position and the calls in progress (part 12 §12.8).
                    if lowered.len() != 1 {
                        return Err(not_lowered(
                            &format!(
                                "`panic` with {} arguments, where it takes one",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    if self.type_of(&args[0].value) != Some(Type::String) {
                        return Err(not_lowered(
                            "a `panic` whose message is not a `String`",
                            *span,
                        ));
                    }
                    // The value the expression answers is defined before the stop, because a
                    // block that has ended defines nothing more, and a `panic` in a match arm
                    // still has to answer the arm's type.
                    let unit = self.constant(Constant::Unit);
                    let message = self.panic_message("panic: ", lowered[0]);
                    self.run_defers(0)?;
                    self.terminate(Inst::Panic {
                        message,
                        offset: span.start as u32,
                        assertion: false,
                    });
                    return Ok(unit);
                }
                if callee == crate::checker::ASSERT {
                    // `assert(condition, message)` is a panic with a condition in front of it: the
                    // condition decides whether the run reaches the stop, and the block that does
                    // not is the one that carries on (part 12 §12.8).
                    if lowered.len() != 2 {
                        return Err(not_lowered(
                            &format!(
                                "`assert` with {} arguments, where it takes two",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let stop = self.reserve_block();
                    let carry_on = self.reserve_block();
                    self.terminate(Inst::Branch {
                        cond: lowered[0],
                        then_block: carry_on,
                        else_block: stop,
                    });
                    self.open_block(stop);
                    // The report says what failed and what the program said about it, in the
                    // interpreter's words (part 12 §12.8).
                    let message = self.panic_message("an assertion failed: ", lowered[1]);
                    self.terminate(Inst::Panic {
                        message,
                        offset: span.start as u32,
                        assertion: true,
                    });
                    self.open_block(carry_on);
                    return Ok(self.constant(Constant::Unit));
                }

                if callee == crate::checker::SUBSEQUENCE {
                    // A copy of a range of a list: the bounds are checked when the program runs,
                    // because they may be computed, and the copy is a list of its own (part 07 §7.2).
                    if lowered.len() != 3 {
                        return Err(not_lowered(
                            &format!(
                                "`subsequence` with {} arguments, where it takes three",
                                lowered.len()
                            ),
                            *span,
                        ));
                    }
                    let Some(Type::List(element)) = self.type_of(&args[0].value) else {
                        return Err(not_lowered(
                            &format!(
                                "a `subsequence` of {}, where a list is what a range is copied from",
                                self.type_of(&args[0].value)
                                    .map(|ty| ty.written())
                                    .unwrap_or_else(
                                        || "a value of no type this lowering reads".to_string()
                                    )
                            ),
                            *span,
                        ));
                    };
                    let dst = self.value();
                    self.emit(Inst::Subsequence {
                        dst,
                        ty: Type::List(element),
                        list: lowered[0],
                        from: lowered[1],
                        to: lowered[2],
                    });
                    return Ok(dst);
                }
                let arity = lowered.len();
                // The declarations a call could mean: the name itself, and the arity-qualified
                // names an overload set is written under.
                let named: Vec<&Signature> = self
                    .signatures
                    .iter()
                    .filter(|other| {
                        other.name == *callee
                            || other
                                .name
                                .strip_prefix(callee.as_str())
                                .and_then(|rest| rest.strip_prefix('$'))
                                .is_some_and(|rest| {
                                    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
                                })
                    })
                    .collect();
                let chosen = named
                    .iter()
                    .find(|other| other.params.len() == arity)
                    .copied();
                let Some(signature) = chosen else {
                    if !named.is_empty() {
                        // The name is declared, and no declaration of it takes this many arguments:
                        // the sentence names the arities there are, because the one this replaces
                        // named the first declaration's and told a program that declares two
                        // `area`s that it takes one argument.
                        let mut arities: Vec<usize> =
                            named.iter().map(|other| other.params.len()).collect();
                        arities.sort_unstable();
                        arities.dedup();
                        let takes: Vec<String> =
                            arities.iter().map(|count| count.to_string()).collect();
                        return Err(not_lowered(
                            &format!(
                                "a call to `{callee}` with {arity} {}, where it takes {}",
                                if arity == 1 { "argument" } else { "arguments" },
                                takes.join(" or ")
                            ),
                            *span,
                        ));
                    }
                    // A case of an enum the module declares builds that case from its fields, in
                    // order: `Some(5)` is `Some` of the only enum that declares a case by that
                    // name.
                    let mut owners = self.cases_named(callee);
                    if owners.len() == 1 {
                        let (enumeration, fields) = owners.remove(0);
                        if fields.len() != lowered.len() {
                            return Err(not_lowered(
                                &format!(
                                    "`{callee}` is built from {} {}, and it carries {} {}",
                                    lowered.len(),
                                    if lowered.len() == 1 {
                                        "field"
                                    } else {
                                        "fields"
                                    },
                                    fields.len(),
                                    if fields.len() == 1 { "field" } else { "fields" }
                                ),
                                *span,
                            ));
                        }
                        let dst = self.value();
                        self.emit(Inst::Case {
                            dst,
                            enumeration,
                            case: callee.clone(),
                            fields: lowered,
                        });
                        return Ok(dst);
                    }
                    if owners.len() > 1 {
                        let names: Vec<String> = owners
                            .iter()
                            .map(|(enumeration, _)| format!("`{enumeration}`"))
                            .collect();
                        return Err(not_lowered(
                            &format!(
                                "`{callee}`, which is a case of more than one enum: {}; the lowering reads no expected type, so which case this builds is not known here",
                                names.join(", ")
                            ),
                            *span,
                        ));
                    }
                    if crate::checker::builtin_arity(callee).is_some() {
                        return Err(not_lowered(
                            &format!(
                                "a call to `{callee}`, which this lowering does not reach yet"
                            ),
                            *span,
                        ));
                    }
                    return Err(not_lowered(
                        &format!("a call to `{callee}`, which this module does not declare"),
                        *span,
                    ));
                };
                let dst = self.value();
                self.emit(Inst::Call {
                    dst,
                    function: signature.name.clone(),
                    args: lowered,
                    offset: span.start as u32,
                    line: self.source.line_col(span.start).0,
                });
                Ok(dst)
            }
            Expr::Field {
                value, name, span, ..
            } => {
                let Some(Type::Struct(struct_name)) = self.type_of(value) else {
                    return Err(not_lowered(
                        "a field read from something that is not a struct",
                        *span,
                    ));
                };
                let Some(definition) = self.structs.iter().find(|other| other.name == struct_name)
                else {
                    return Err(not_lowered(
                        &format!("a field read from `{struct_name}`, which is not declared"),
                        *span,
                    ));
                };
                let Some(index) = definition
                    .fields
                    .iter()
                    .position(|(field, _)| field == name)
                else {
                    return Err(not_lowered(
                        &format!("`{struct_name}` has no field `{name}`"),
                        *span,
                    ));
                };
                let value = self.lower_expression(value)?;
                let dst = self.value();
                self.emit(Inst::Field { dst, value, index });
                Ok(dst)
            }
            Expr::Map(pairs, span) => {
                let Some((first_key, first_value)) = pairs.first() else {
                    return Err(not_lowered(
                        "a map of no entries, whose key and value types nothing names",
                        *span,
                    ));
                };
                let Some(key_ty) = self.type_of(first_key) else {
                    return Err(not_lowered(
                        "a map whose key type this lowering does not read",
                        *span,
                    ));
                };
                let Some(value_ty) = self.type_of(first_value) else {
                    return Err(not_lowered(
                        "a map whose value type this lowering does not read",
                        *span,
                    ));
                };
                let mut keys = Vec::new();
                let mut values = Vec::new();
                for (key, value) in pairs {
                    keys.push(self.lower_expression(key)?);
                    values.push(self.lower_expression(value)?);
                }
                let dst = self.value();
                self.emit(Inst::Map {
                    dst,
                    ty: Type::Map(Box::new(key_ty), Box::new(value_ty)),
                    keys,
                    values,
                });
                Ok(dst)
            }
            Expr::Lambda(lambda) => {
                let mut params: Vec<Type> = Vec::new();
                for param in &lambda.params {
                    let Some(syntax) = param.annotation.as_ref() else {
                        return Err(not_lowered(
                            "an anonymous function whose parameter states no type",
                            param.span,
                        ));
                    };
                    let Some(ty) = yir_type(syntax, self.structs, self.enums) else {
                        return Err(not_lowered(
                            &format!("a parameter of type `{}`", written_type(syntax)),
                            syntax.span,
                        ));
                    };
                    params.push(ty);
                }
                let result = match &lambda.return_type {
                    Some(syntax) => match yir_type(syntax, self.structs, self.enums) {
                        Some(ty) => ty,
                        None => {
                            return Err(not_lowered(
                                &format!("a return type of `{}`", written_type(syntax)),
                                syntax.span,
                            ));
                        }
                    },
                    None => Type::Unit,
                };
                // Every name the body can see is captured as a copy of the value it has where the
                // anonymous function is written (part 08 §8.5), which is why the checker refuses a
                // lambda written beside a `File` or a `TaskGroup`: the copy would leave the scope
                // that owns it. A later assignment to a captured name changes that name and not the
                // copy, because the copy is a value of its own here.
                // The scopes the lambda is written in. A name its body reads and this body binds is
                // a capture, copied from the value it has here (part 08 §8.5); a name this body
                // captured is in scope too, so a lambda inside a lambda reaches it.
                // The scopes a name is looked up in, outermost first: the bodies around this one,
                // then this one, then what this one itself captured. A body only being lowered to
                // find its captures has no parameters yet, so a name two bodies out is found here
                // and the body between them is asked to carry it.
                let mut outer_snapshot: Vec<HashMap<String, Binding>> =
                    self.outer.clone().unwrap_or_default();
                outer_snapshot.extend(self.locals.clone());
                if !self.captured.is_empty() {
                    let mut scope = HashMap::new();
                    for (captured_name, ty, _, value) in &self.captured {
                        scope.insert(
                            captured_name.clone(),
                            Binding {
                                value: *value,
                                ty: ty.clone(),
                                mutable: false,
                            },
                        );
                    }
                    outer_snapshot.push(scope);
                }
                let name = lifted(self.lift.next.get());
                self.lift.next.set(self.lift.next.get() + 1);
                // What the body reads is what is captured, so the reads are found before the
                // function is built: a first pass lowers the body and keeps only the names it took
                // from the scopes around it, and a second pass lowers it again with those names
                // bound as parameters. The first pass lifts its own nested lambdas into a lift of
                // its own, which is dropped: a lambda inside a lambda is lifted once, by the pass
                // that counts.
                let mut probe = Body::new(
                    self.source,
                    self.signatures,
                    self.structs,
                    self.enums,
                    result.clone(),
                    self.lift.clone(),
                );
                probe.outer = Some(outer_snapshot.clone());
                for (position, param) in lambda.params.iter().enumerate() {
                    let value = probe.value();
                    probe.bind(param.name.clone(), value, params[position].clone(), false);
                }
                probe.lower_block(&lambda.body)?;
                // What this lambda must carry is what its body read and what a lambda written
                // inside it needs from beyond: a name two bodies out is copied into the body
                // between them first, or the inner block would name a value its own function does
                // not have (part 08 §8.5).
                let mut wanted: Vec<(String, Type)> = std::mem::take(&mut probe.captured)
                    .into_iter()
                    .map(|(name, ty, _, _)| (name, ty))
                    .collect();
                for (name, ty) in std::mem::take(&mut probe.needs) {
                    if !wanted.iter().any(|(other, _)| *other == name) {
                        wanted.push((name, ty));
                    }
                }
                // In one order whatever order the body read them in, so the module a program lowers
                // to is the same module every time.
                wanted.sort_by(|left, right| left.0.cmp(&right.0));
                // Whatever this body cannot see itself is captured by the body around it, which is
                // the one that will bind it.
                for (name, ty) in &wanted {
                    if self.lookup(name).is_none()
                        && !self.needs.iter().any(|(other, _)| other == name)
                    {
                        self.needs.push((name.clone(), ty.clone()));
                    }
                }
                let mut body = Body::new(
                    self.source,
                    self.signatures,
                    self.structs,
                    self.enums,
                    result.clone(),
                    self.lift.clone(),
                );
                // The lifted function takes the copies first, in the order they were captured, and
                // the lambda's own parameters after them: a call through the value passes its own
                // arguments to the parameters that are left.
                let mut lifted_params: Vec<Type> = Vec::new();
                let mut copied_from: Vec<ValueId> = Vec::new();
                for (position, (captured_name, ty)) in wanted.iter().enumerate() {
                    let value = body.value();
                    body.emit(Inst::Param {
                        dst: value,
                        index: position,
                    });
                    body.bind(captured_name.clone(), value, ty.clone(), false);
                    lifted_params.push(ty.clone());
                    // The copy is taken from this body's own binding, or from the one around it
                    // when this body is itself only being lowered to find its captures.
                    copied_from.push(
                        self.lookup(captured_name)
                            .map(|binding| binding.value)
                            .or_else(|| {
                                self.outer_value(captured_name).map(|binding| binding.value)
                            })
                            .unwrap_or_else(|| self.value()),
                    );
                }
                for (position, param) in lambda.params.iter().enumerate() {
                    let value = body.value();
                    body.emit(Inst::Param {
                        dst: value,
                        index: wanted.len() + position,
                    });
                    body.bind(param.name.clone(), value, params[position].clone(), false);
                    lifted_params.push(params[position].clone());
                }
                body.lower_block(&lambda.body)?;
                if !body.terminated {
                    body.run_defers(0)?;
                }
                let mut function = body.finish(result.clone(), lambda.span)?;
                function.name = name.clone();
                // The parameters are the captures first and then the closure's own arguments, and
                // this number is what says where the boundary between the two is: the emitter puts
                // the first own argument in the register after the block's because of it.
                function.captures = wanted.len();
                function.params = lifted_params;
                self.lift.functions.borrow_mut().push(function);
                let dst = self.value();
                self.emit(Inst::Closure {
                    dst,
                    ty: Type::Function(params, Box::new(result)),
                    name,
                    captures: copied_from,
                });
                Ok(dst)
            }
            Expr::CallValue { callee, args, span } => {
                let Some(Type::Function(inputs, output)) = self.type_of(callee) else {
                    return Err(not_lowered(
                        "a call through a value that is not a function",
                        *span,
                    ));
                };
                if inputs.len() != args.len() {
                    return Err(not_lowered(
                        &format!(
                            "a call through a value that takes {} {}, where the call passes {}",
                            inputs.len(),
                            if inputs.len() == 1 {
                                "argument"
                            } else {
                                "arguments"
                            },
                            args.len()
                        ),
                        *span,
                    ));
                }
                let value = self.lower_expression(callee)?;
                let mut lowered = Vec::new();
                for (position, arg) in args.iter().enumerate() {
                    if arg.name.is_some() {
                        return Err(not_lowered("a named argument", *span));
                    }
                    lowered.push(self.lower_wanted(&arg.value, Some(&inputs[position]))?);
                }
                let dst = self.value();
                self.emit(Inst::CallValue {
                    dst,
                    ty: (*output).clone(),
                    callee: value,
                    args: lowered,
                    offset: span.start as u32,
                    line: self.source.line_col(span.start).0 as u32,
                });
                Ok(dst)
            }
            Expr::List(items, span) => {
                let Some(element) = items.first().and_then(|item| self.type_of(item)) else {
                    return Err(not_lowered(
                        "a list of no values, whose element type nothing names",
                        *span,
                    ));
                };
                let mut values = Vec::new();
                for item in items {
                    values.push(self.lower_expression(item)?);
                }
                let dst = self.value();
                self.emit(Inst::List {
                    dst,
                    ty: Type::List(Box::new(element)),
                    values,
                });
                Ok(dst)
            }
            Expr::Index {
                value, index, span, ..
            } => {
                let Some(Type::List(element)) = self.type_of(value) else {
                    return Err(not_lowered(
                        "a position read from something that is not a list",
                        *span,
                    ));
                };
                if self.type_of(index) != Some(Type::I64) {
                    return Err(not_lowered("a position that is not an Int64", *span));
                }
                let collection = self.lower_expression(value)?;
                let position = self.lower_expression(index)?;
                let dst = self.value();
                self.emit(Inst::At {
                    dst,
                    value: collection,
                    index: position,
                });
                let _ = element;
                Ok(dst)
            }
            Expr::Tuple(items, _) => {
                let mut values = Vec::new();
                for item in items {
                    values.push(self.lower_expression(item)?);
                }
                let dst = self.value();
                self.emit(Inst::Tuple { dst, values });
                Ok(dst)
            }
            Expr::Element {
                value,
                index,
                index_span,
                ..
            } => {
                let Some(Type::Tuple(elements)) = self.type_of(value) else {
                    return Err(not_lowered(
                        "a position read from something that is not a tuple",
                        *index_span,
                    ));
                };
                if elements.len() <= *index {
                    return Err(not_lowered(
                        &format!("position {index} of a tuple with {} values", elements.len()),
                        *index_span,
                    ));
                }
                let lowered = self.lower_expression(value)?;
                let dst = self.value();
                self.emit(Inst::Element {
                    dst,
                    value: lowered,
                    index: *index,
                });
                Ok(dst)
            }
            Expr::Fallback {
                value,
                fallback,
                span,
            } => {
                // A `??` needs the type of the left side to know what the fallback answers, and
                // the lowering reads the types the source writes. A binding written without one
                // holds an optional the checker inferred, and this is where that stops: the type
                // is not in the source, so it is not something this lowering can read, and the
                // refusal says that rather than calling the value not an optional - which it is.
                let inner = match self.type_of(value) {
                    Some(Type::Optional(inner)) => inner,
                    // The arm that stood here named a `??` on a binding the lowering recorded as
                    // `Unit` because the source wrote no type - which was `read_bytes` and nothing
                    // else. The lowering types `read_bytes` now, so no program reaches it, and a
                    // branch no program reaches is a claim waiting to become a lie: it is gone
                    // rather than kept.
                    Some(_) => {
                        return Err(not_lowered(
                            "a `??` on something that is not an optional",
                            *span,
                        ));
                    }
                    None => {
                        return Err(not_lowered(
                            "a `??` on a value whose type the source does not write",
                            *span,
                        ));
                    }
                };
                let lowered = self.lower_expression(value)?;
                let is_some = self.value();
                self.emit(Inst::IsSome {
                    dst: is_some,
                    value: lowered,
                });
                let some_block = self.reserve_block();
                let none_block = self.reserve_block();
                let join = self.reserve_block();
                self.terminate(Inst::Branch {
                    cond: is_some,
                    then_block: some_block,
                    else_block: none_block,
                });
                self.open_block(some_block);
                let unwrapped = self.value();
                self.emit(Inst::Unwrap {
                    dst: unwrapped,
                    value: lowered,
                });
                let from_some = self.blocks[self.current].id;
                self.terminate(Inst::Jump { target: join });
                self.open_block(none_block);
                let other = self.lower_expression(fallback)?;
                // A `phi` takes its value from the block it comes from, and the fallback may open
                // blocks of its own, so the value is named again in the block that jumps.
                let other = {
                    let copy = self.value();
                    self.emit(Inst::Copy {
                        dst: copy,
                        value: other,
                    });
                    copy
                };
                let from_none = self.blocks[self.current].id;
                self.terminate(Inst::Jump { target: join });
                self.open_block(join);
                let dst = self.value();
                self.emit(Inst::Phi {
                    dst,
                    ty: (*inner).clone(),
                    incoming: vec![(from_some, unwrapped), (from_none, other)],
                });
                Ok(dst)
            }
            Expr::None(span) => Err(not_lowered(
                "a `none` whose type the lowering does not read from the place it is written",
                *span,
            )),
            Expr::Cast {
                value,
                fallible,
                target,
                span,
            } => {
                if *fallible {
                    return Err(not_lowered("an `as?`", *span));
                }
                let Some(to) = yir_type(target, self.structs, self.enums) else {
                    return Err(not_lowered(
                        &format!("a conversion to `{}`", target.name),
                        *span,
                    ));
                };
                if !matches!(to, Type::I64 | Type::F64) {
                    return Err(not_lowered(
                        &format!("a conversion to `{}`", target.name),
                        *span,
                    ));
                }
                let Some(found) = self.type_of(value) else {
                    return Err(not_lowered(
                        "a conversion of a value whose type the lowering does not know",
                        *span,
                    ));
                };
                if !matches!(found, Type::I64 | Type::F64) {
                    return Err(not_lowered(
                        &format!("a conversion from a {}", found.written()),
                        *span,
                    ));
                }
                let lowered = self.lower_expression(value)?;
                // A conversion to the type the value already has is the value: there is nothing to
                // convert, and the interpreter answers it the same way.
                if found == to {
                    return Ok(lowered);
                }
                let dst = self.value();
                self.emit(Inst::Convert {
                    dst,
                    value: lowered,
                    to: to.clone(),
                });
                Ok(dst)
            }
            other => Err(not_lowered(expression_name(other), other.span())),
        }
    }

    fn constant(&mut self, value: Constant) -> ValueId {
        let dst = self.value();
        self.constants.insert(dst.0, value.clone());
        self.emit(Inst::Const { dst, value });
        dst
    }

    /// The message a stop prints: the prefix and the text the program wrote. When that text is a
    /// literal the two are joined here, into one constant, so a build that does not run the
    /// optimiser still carries a message the back end can print: concatenation at run time needs a
    /// runtime routine this stage does not have, and the emitter refuses it by name (part 12 §12.8).
    fn panic_message(&mut self, prefix: &str, message: ValueId) -> ValueId {
        if let Some(Constant::Str(text)) = self.constants.get(&message.0) {
            let joined = format!("{prefix}{text}");
            return self.constant(Constant::Str(joined));
        }
        let prefix = self.constant(Constant::Str(prefix.to_string()));
        self.binary(Op::Add, prefix, message)
    }

    fn binary(&mut self, op: Op, lhs: ValueId, rhs: ValueId) -> ValueId {
        self.binary_with(op, lhs, rhs, false)
    }

    fn binary_with(&mut self, op: Op, lhs: ValueId, rhs: ValueId, in_place: bool) -> ValueId {
        let dst = self.value();
        self.emit(Inst::Bin {
            dst,
            op,
            lhs,
            rhs,
            in_place,
        });
        dst
    }

    /// The type an expression has, for the subset the lowering reaches.
    fn type_of(&self, expression: &Expr) -> Option<Type> {
        match expression {
            // An anonymous function has the type of its signature: its parameters state their
            // types and its return type is written, so nothing here is inferred (part 08 §8.5).
            Expr::Lambda(lambda) => {
                let mut inputs = Vec::new();
                for param in &lambda.params {
                    inputs.push(yir_type(
                        param.annotation.as_ref()?,
                        self.structs,
                        self.enums,
                    )?);
                }
                let output = match &lambda.return_type {
                    Some(syntax) => yir_type(syntax, self.structs, self.enums)?,
                    None => Type::Unit,
                };
                Some(Type::Function(inputs, Box::new(output)))
            }
            Expr::Borrow { value, .. } => self.type_of(value),
            Expr::Int(..) => Some(Type::I64),
            Expr::Float(..) => Some(Type::F64),
            Expr::Bool(..) => Some(Type::Bool),
            Expr::Str(..) => Some(Type::String),
            Expr::Var { name, .. } => match self.lookup(name) {
                Some(binding) => Some(binding.ty),
                None => {
                    // A name this body read from the scopes around it, or one it is about to read,
                    // has the type the enclosing body binds it with.
                    if let Some((_, ty, _, _)) =
                        self.captured.iter().find(|(other, _, _, _)| other == name)
                    {
                        return Some(ty.clone());
                    }
                    if let Some(outer) = self.outer.as_ref() {
                        if let Some(binding) = outer.iter().rev().find_map(|scope| scope.get(name))
                        {
                            return Some(binding.ty.clone());
                        }
                    }
                    // A name that is not a `let` may be a function the module declares, which is a
                    // value of its own function type (part 08 §8.5).
                    if let Some(signature) =
                        self.signatures.iter().find(|other| &other.name == name)
                    {
                        return Some(Type::Function(
                            signature.params.clone(),
                            Box::new(signature.result.clone()),
                        ));
                    }
                    let owners = self.cases_named(name);
                    match owners.as_slice() {
                        [(enumeration, _)] => Some(Type::Enum(enumeration.clone())),
                        _ => None,
                    }
                }
            },
            Expr::Unary { op, operand, .. } => match op {
                UnOp::Neg => self.type_of(operand),
                UnOp::Not => Some(Type::Bool),
            },
            Expr::Binary { op, lhs, .. } => match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => self.type_of(lhs),
                _ => Some(Type::Bool),
            },
            Expr::Call { callee, args, .. } => {
                if callee == "print" {
                    return Some(Type::Unit);
                }
                // What the handle builtins answer, so a binding of one carries its type: the record's
                // variable line names it, and the stop prints the state a handle has (part 11 §11.5).
                if callee == crate::checker::OPEN || callee == crate::checker::CREATE {
                    return Some(Type::File);
                }
                if callee == crate::checker::READ_TEXT {
                    return Some(Type::String);
                }
                if callee == crate::checker::WRITE_TEXT {
                    return Some(Type::Unit);
                }
                // The builtins that answer a text: `int_text` and `float_text` write a number's
                // digits, and `text_slice` cuts a text. Without them a `+` of two texts, which the
                // subset allows, is a `+` on a value the lowering cannot type, and the compiler
                // source could not be written in the subset it is held to.
                if callee == crate::checker::TEXT_LENGTH || callee == crate::checker::TEXT_BYTE {
                    return Some(Type::I64);
                }
                if callee == crate::checker::READ_BYTES {
                    return Some(Type::Optional(Box::new(Type::List(Box::new(Type::I64)))));
                }
                // `float_parse` answers an optional float: a text that is not a number has no
                // value, which is the optional. Without this a `??` on one is refused for a type
                // the source does not write, and the refusal is a property of the expression's
                // position rather than of the program - `let v: Float64 = float_parse(t) ?? 0.0;`
                // ran under `yev run` and did not build.
                if callee == crate::checker::FLOAT_PARSE {
                    return Some(Type::Optional(Box::new(Type::F64)));
                }
                if callee == crate::checker::INT_TEXT
                    || callee == crate::checker::FLOAT_TEXT
                    || callee == crate::checker::TEXT_SLICE
                {
                    return Some(Type::String);
                }
                // A name the block bound to a function value is called through the value it holds,
                // and the call answers what that function answers.
                if let Some(binding) = self.lookup(callee) {
                    if let Type::Function(_, output) = &binding.ty {
                        return Some((**output).clone());
                    }
                }
                if callee == "some" {
                    return args
                        .first()
                        .and_then(|arg| self.type_of(&arg.value))
                        .map(|inner| Type::Optional(Box::new(inner)));
                }
                if callee == crate::checker::RANGE {
                    return Some(Type::Range);
                }
                if callee == crate::checker::GET {
                    return match args.first().and_then(|arg| self.type_of(&arg.value)) {
                        Some(Type::Map(_, value)) => Some(Type::Optional(value)),
                        _ => None,
                    };
                }
                if callee == crate::checker::HAS {
                    return Some(Type::Bool);
                }
                if callee == crate::checker::KEYS || callee == crate::checker::VALUES {
                    return match args.first().and_then(|arg| self.type_of(&arg.value)) {
                        Some(Type::Map(key, value)) => {
                            Some(Type::List(if callee == crate::checker::KEYS {
                                key
                            } else {
                                value
                            }))
                        }
                        _ => None,
                    };
                }
                if callee == crate::checker::LEN {
                    return Some(Type::I64);
                }
                if callee == crate::checker::PUSH {
                    return args.first().and_then(|arg| self.type_of(&arg.value));
                }
                // A copy of a range of a list is a list of the same values (part 07 §7.2).
                if callee == crate::checker::SUBSEQUENCE {
                    return match args.first().and_then(|arg| self.type_of(&arg.value)) {
                        Some(Type::List(element)) => Some(Type::List(element)),
                        _ => None,
                    };
                }
                if self.structs.iter().any(|other| &other.name == callee) {
                    return Some(Type::Struct(callee.clone()));
                }
                self.signatures
                    .iter()
                    .find(|other| &other.name == callee)
                    .map(|signature| signature.result.clone())
                    .or_else(|| {
                        let owners = self.cases_named(callee);
                        match owners.as_slice() {
                            [(enumeration, _)] => Some(Type::Enum(enumeration.clone())),
                            _ => None,
                        }
                    })
            }
            Expr::Tuple(items, _) => {
                let mut elements = Vec::new();
                for item in items {
                    elements.push(self.type_of(item)?);
                }
                Some(Type::Tuple(elements))
            }
            Expr::Map(pairs, _) => {
                let (key, value) = pairs.first()?;
                Some(Type::Map(
                    Box::new(self.type_of(key)?),
                    Box::new(self.type_of(value)?),
                ))
            }
            Expr::List(items, _) => {
                let first = items.first()?;
                Some(Type::List(Box::new(self.type_of(first)?)))
            }
            Expr::Index { value, .. } => match self.type_of(value) {
                Some(Type::List(element)) => Some(*element),
                _ => None,
            },
            Expr::Element { value, index, .. } => match self.type_of(value) {
                Some(Type::Tuple(elements)) => elements.get(*index).cloned(),
                _ => None,
            },
            Expr::Fallback { value, .. } => match self.type_of(value) {
                Some(Type::Optional(inner)) => Some(*inner),
                _ => None,
            },
            // A conversion to a type YIR carries has that type, so an expression written on one
            // has a type the rest of the lowering can read.
            Expr::Cast {
                target, fallible, ..
            } => {
                if *fallible {
                    return None;
                }
                match yir_type(target, self.structs, self.enums) {
                    Some(Type::I64) => Some(Type::I64),
                    Some(Type::F64) => Some(Type::F64),
                    _ => None,
                }
            }
            Expr::Field { value, name, .. } => {
                let Some(Type::Struct(struct_name)) = self.type_of(value) else {
                    return None;
                };
                self.structs
                    .iter()
                    .find(|other| other.name == struct_name)
                    .and_then(|definition| {
                        definition
                            .fields
                            .iter()
                            .find(|(field, _)| field == name)
                            .map(|(_, ty)| ty.clone())
                    })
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
            captures: 0,
            name: String::new(),
            params: Vec::new(),
            result,
            blocks: self.blocks,
            scopes: self.scopes,
            variables: self.variables,
        })
    }
}

fn lower_function(
    decl: &FnDecl,
    signature: &Signature,
    source: &Source,
    signatures: &[Signature],
    structs: &[StructDef],
    enums: &[EnumDef],
    lift: Lift,
) -> Result<Function, Diagnostic> {
    let mut body = Body::new(
        source,
        signatures,
        structs,
        enums,
        signature.result.clone(),
        lift,
    );
    // Which of this function's pushes may grow their list where it is: decided once, over the
    // function's own statements, before any of it is lowered.
    body.in_place_pushes = crate::unique::in_place_pushes(decl)
        .into_iter()
        .map(|span| span.start)
        .collect();
    body.in_place_text_appends = crate::unique::in_place_text_appends(decl)
        .into_iter()
        .map(|span| span.start)
        .collect();
    for (position, param) in decl.params.iter().enumerate() {
        let value = body.value();
        body.emit(Inst::Param {
            dst: value,
            index: position,
        });
        body.bind(
            param.name.clone(),
            value,
            signature.params[position].clone(),
            false,
        );
    }
    body.lower_block(&decl.body)?;
    if !body.terminated {
        body.run_defers(0)?;
    }
    let mut function = body.finish(signature.result.clone(), decl.span)?;
    function.name = signature.name.clone();
    function.params = signature.params.clone();
    Ok(function)
}

fn lower_main(
    statements: &[&Stmt],
    source: &Source,
    signatures: &[Signature],
    structs: &[StructDef],
    enums: &[EnumDef],
    lift: Lift,
) -> Result<Function, Diagnostic> {
    let mut body = Body::new(source, signatures, structs, enums, Type::Unit, lift);
    // The file's own statements are a body like a function's, so the analysis that clears a name to
    // grow where it is runs over them here too. Without this a program that builds a text or a list
    // in a loop at the top level of the file copies on every turn, which is where most programs and
    // most of the corpus keep that loop.
    body.in_place_pushes = crate::unique::in_place_pushes_of(statements)
        .into_iter()
        .map(|span| span.start)
        .collect();
    body.in_place_text_appends = crate::unique::in_place_text_appends_of(statements)
        .into_iter()
        .map(|span| span.start)
        .collect();
    for statement in statements {
        body.lower_statement(statement)?;
    }
    // The statements of the file are the program's own scope, so the blocks they deferred run as it
    // ends, the last one written first.
    if !body.terminated {
        body.run_defers(0)?;
    }
    let mut function = body.finish(Type::Unit, Span::default())?;
    function.name = "main".to_string();
    Ok(function)
}

/// Whether a block leaves the scope it is written in on its own: a `return` anywhere in it, or a
/// `break` or a `continue` that is not the business of a loop inside it.
fn leaves_its_scope(statements: &[Stmt], inside_loop: bool) -> bool {
    statements.iter().any(|statement| match statement {
        Stmt::Return { .. } => true,
        Stmt::Break(_) | Stmt::Continue(_) => !inside_loop,
        Stmt::While { body, .. } | Stmt::Loop { body, .. } | Stmt::For { body, .. } => {
            leaves_its_scope(body, true)
        }
        Stmt::Block { stmts, .. } => leaves_its_scope(stmts, inside_loop),
        Stmt::Defer { body, .. } => leaves_its_scope(body, inside_loop),
        Stmt::Match { arms, .. } => arms
            .iter()
            .any(|arm| leaves_its_scope(&arm.body, inside_loop)),
        Stmt::If {
            then_branch,
            else_branch,
            ..
        } => {
            leaves_its_scope(then_branch, inside_loop)
                || match else_branch {
                    Some(ElseBranch::Block(statements)) => {
                        leaves_its_scope(statements, inside_loop)
                    }
                    Some(ElseBranch::If(statement)) => {
                        leaves_its_scope(std::slice::from_ref(&**statement), inside_loop)
                    }
                    None => false,
                }
        }
        _ => false,
    })
}

/// A written type as the program writes it, `?` and all.
fn written_type(syntax: &TypeSyntax) -> String {
    // The whole type, arguments and all: a refusal that names `List` where the program wrote
    // `List<Node>` sends a reader to look at the wrong thing, which is what this function did
    // before a self-referential struct was refused with a message naming `List`.
    let mut out = String::new();
    if syntax.borrow.is_some() {
        out.push('&');
    }
    out.push_str(&syntax.name);
    if let Some(elements) = &syntax.tuple {
        let written: Vec<String> = elements.iter().map(written_type).collect();
        out.push('(');
        out.push_str(&written.join(", "));
        out.push(')');
    }
    if !syntax.args.is_empty() {
        let written: Vec<String> = syntax.args.iter().map(written_type).collect();
        out.push('<');
        out.push_str(&written.join(", "));
        out.push('>');
    }
    if let Some(output) = &syntax.output {
        out.push_str(" -> ");
        out.push_str(&written_type(output));
    }
    // The language writes an optional as `?T`, so the refusal does too.
    if syntax.optional {
        return format!("?{out}");
    }
    out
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

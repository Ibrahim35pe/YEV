//! The resolver: static checks that run before anything is executed.
//!
//! This is what `yev check` reports, and what `yev run` performs before it
//! starts. It verifies that:
//!
//! * every variable is declared before it is read or assigned,
//! * every call names a function that exists, with the right number of
//!   arguments,
//! * functions are declared once, and parameters are not repeated,
//! * `return` only appears inside a function.
//!
//! Functions may be used before their declaration, and may read any global
//! declared anywhere at the top level.

use std::collections::{HashMap, HashSet};

use crate::ast::{BindKind, ElseBranch, Expr, Item, Pattern, Program, Stmt, UnOp};
use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// The arity of a builtin: `None` means "any number of arguments". The builtins
/// are declared in one place, the checker, and the resolver asks it what they take.
fn builtin_arity(name: &str) -> Option<Option<usize>> {
    crate::checker::builtin_arity(name)
}

/// Check a parsed program.
pub fn resolve(program: &Program) -> Result<(), Diagnostic> {
    Resolver::new(false).check_program(program)
}

/// Check a parsed program and answer what the pass found about names.
///
/// The record is the pass's answer rather than a side effect of it, and the pass takes a flag so a
/// build that asks no questions pays nothing for the answers.
pub fn resolve_with_record(program: &Program) -> Result<Record, Diagnostic> {
    let mut resolver = Resolver::new(true);
    resolver.check_program(program)?;
    Ok(resolver.record.take().unwrap_or_default())
}

/// What a resolve pass found about names: the scopes it opened, what each one binds, and where each
/// name is used.
///
/// A tool that answers questions about a program - where a name is declared, what a rename would touch,
/// what is in scope at a position - reads this rather than walking the tree again, so the answers are
/// the compiler's own resolution and not a second opinion about it.
#[derive(Clone, Debug, Default)]
pub struct Record {
    /// Every scope the pass opened, in the order it opened them. The file's own scope is the first: a
    /// scope index means the same thing in the resolver's scopes and in the record.
    pub scopes: Vec<ScopeRecord>,
    /// Every place a name is read, in source order.
    pub uses: Vec<UseRecord>,
    /// The items the file declares: its functions and its types, with the span of each name.
    pub items: Vec<ItemRecord>,
}

/// One item a file declares, with where its name is written.
///
/// A function or a type is visible through the whole file and above its declaration, so it is not one of
/// a scope's bindings: those are in force from the line that binds them.
#[derive(Clone, Debug)]
pub struct ItemRecord {
    /// The name the item is known by inside the program: a function of another module is qualified, as
    /// the linker names it.
    pub name: String,
    /// The name as the file that declares it writes it, without the module the linker put in front.
    pub written: String,
    /// Where the name is written.
    pub declaration: Span,
    /// Whether the declaration says `pub`, which is what another module may reach.
    pub public: bool,
}

/// One scope: the source it covers and the names it binds.
#[derive(Clone, Debug)]
pub struct ScopeRecord {
    /// The source range the scope covers: a function, a block, an arm, a lambda.
    pub range: Span,
    /// The names the scope binds, in the order they were bound.
    pub bindings: Vec<BindingRecord>,
}

/// One name a scope binds.
#[derive(Clone, Debug)]
pub struct BindingRecord {
    /// The name.
    pub name: String,
    /// Where it is declared.
    pub declaration: Span,
}

/// One place a name is read, and the binding the pass resolved it to.
#[derive(Clone, Debug)]
pub struct UseRecord {
    /// The name as written.
    pub name: String,
    /// Where it is written.
    pub span: Span,
    /// The index in `Record::scopes` of the scope the name was found in.
    pub scope: usize,
    /// The index in that scope's bindings of the binding it resolved to, or `None` when the name is a
    /// function, a builtin or a case: those are resolved, but no scope binds them.
    pub binding: Option<usize>,
}

/// How a name was bound, which decides whether it can be assigned to later.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    /// `let`: bound once.
    Let,
    /// `var`: may be assigned to again.
    Var,
    /// A function parameter: bound once by the call.
    Param,
    /// `const`: bound once, to a literal.
    Const,
}

/// One method a trait declares, as the resolver compares it: the name, the parameter
/// types as they are written with `Self` still in them, and the result.
#[derive(Clone)]
struct TraitInfo {
    /// The type parameters the trait declares, in order (part 10 §10.3).
    parameters: Vec<String>,
    /// The methods it declares.
    methods: Vec<TraitMethod>,
}

#[derive(Clone)]
struct TraitMethod {
    name: String,
    params: Vec<Option<crate::ast::TypeSyntax>>,
    result: Option<crate::ast::TypeSyntax>,
}

/// Whether two written types are the same, with `Self` on the trait's side standing for
/// the type that implements it. Comparing the written forms is exact: `extension String:
/// Show` returns a `String`, and a rewrite of the type's own name would turn that
/// `String` into a `Self`.
fn same_written(
    declared: &crate::ast::TypeSyntax,
    written: &crate::ast::TypeSyntax,
    bindings: &std::collections::HashMap<String, crate::ast::TypeSyntax>,
) -> bool {
    if declared.optional != written.optional {
        return false;
    }
    if declared.output.is_some() != written.output.is_some() {
        return false;
    }
    if declared.args.len() != written.args.len()
        || declared.tuple.is_some() != written.tuple.is_some()
        || declared.length != written.length
    {
        return false;
    }
    // A name the trait binds, `Self` or one of its own type parameters, stands for
    // what the implementation wrote in its place (part 10 §10.3). `Self` on the
    // implementation's side stands for the implementing type too: writing `Self` where
    // the trait wrote `Self` is the same signature (part 09 YEV-OBJ-09).
    if let Some(bound) = bindings.get(&declared.name) {
        let written = if written.name == "Self" {
            bindings.get("Self").unwrap_or(written)
        } else {
            written
        };
        return same_written(bound, written, &std::collections::HashMap::new());
    }
    if declared.name != written.name {
        return false;
    }
    if let (Some(a), Some(b)) = (&declared.output, &written.output) {
        if !same_written(a, b, bindings) {
            return false;
        }
    }
    if let (Some(a), Some(b)) = (&declared.tuple, &written.tuple) {
        if a.len() != b.len() || !a.iter().zip(b).all(|(a, b)| same_written(a, b, bindings)) {
            return false;
        }
    }
    declared
        .args
        .iter()
        .zip(written.args.iter())
        .all(|(a, b)| same_written(a, b, bindings))
}

struct Resolver {
    /// The arities each function name is declared with: one name may hold an overload
    /// set, told apart by how many arguments it takes (part 08 §8.4).
    functions: HashMap<String, Vec<usize>>,
    /// The type names the program declares.
    types: HashSet<String>,
    /// The struct names and enum case names, which a program builds rather than calls.
    constructors: HashSet<String>,
    /// The traits the file declares, with the methods each one states.
    traits: HashMap<String, TraitInfo>,
    /// The methods each type declares itself, by type name.
    inherent: HashMap<String, HashSet<String>>,
    /// The traits each type implements, by type name.
    implemented: HashMap<String, HashSet<String>>,
    /// The trait methods each type answers to, by type name: the method and the trait
    /// that declares it.
    trait_methods: HashMap<String, Vec<(String, String)>>,
    /// Every trait method an implementation gives a type, with where the
    /// implementation names its trait: the ambiguity rule is checked once the whole
    /// file is read, so a method the type declares later still settles it.
    trait_method_spans: Vec<(String, String, Span)>,
    /// The cases that carry no fields, which a program writes without parentheses.
    bare_cases: HashSet<String>,
    /// The record's index for each scope the pass has open, innermost last.
    ///
    /// The record keeps every scope it opened and never closes one, so its last entry is the most
    /// recently OPENED scope and not the one a name is being bound in: a `let` written after a block
    /// or a lambda would be recorded against that block. A name belongs to the scope the resolver
    /// binds it in, so the record is told which one that is.
    open_records: Vec<usize>,
    /// How deeply nested in loops the checker is, so `break` outside one is refused.
    loops: usize,
    /// Where each anonymous function's own scopes begin, innermost last: a name found
    /// below the last of these is a capture, and a capture cannot be assigned to
    /// (part 08 §8.5).
    captured_from: Vec<usize>,
    /// Each scope maps a name to how it was bound, which is what decides whether
    /// a later assignment to it is allowed.
    scopes: Vec<HashMap<String, Binding>>,
    /// What the pass found about names, when something asked: the scopes it opened, what they bind,
    /// and where each name is read.
    record: Option<Record>,
    in_function: bool,
}

impl Resolver {
    fn new(recording: bool) -> Self {
        Self {
            record: if recording {
                Some(Record::default())
            } else {
                None
            },
            functions: HashMap::new(),
            types: HashSet::new(),
            constructors: HashSet::new(),
            traits: HashMap::new(),
            inherent: HashMap::new(),
            implemented: HashMap::new(),
            trait_methods: HashMap::new(),
            trait_method_spans: Vec::new(),
            bare_cases: HashSet::new(),
            open_records: Vec::new(),
            loops: 0,
            captured_from: Vec::new(),
            scopes: vec![HashMap::new()],
            in_function: false,
        }
    }

    /// Open a scope covering `range`, with the names it starts out binding.
    ///
    /// Every scope the pass opens goes through here, so the record and the resolver's own scopes are
    /// pushed and popped together and cannot drift apart.
    fn open_scope(
        &mut self,
        range: Span,
        bindings: impl IntoIterator<Item = (String, Binding, Span)>,
    ) {
        let mut scope = HashMap::new();
        let mut recorded = Vec::new();
        for (name, binding, declaration) in bindings {
            scope.insert(name.clone(), binding);
            recorded.push(BindingRecord { name, declaration });
        }
        self.scopes.push(scope);
        if let Some(record) = self.record.as_mut() {
            self.open_records.push(record.scopes.len());
            record.scopes.push(ScopeRecord {
                range,
                bindings: recorded,
            });
        }
    }

    /// Close the scope the pass opened last.
    fn close_scope(&mut self) {
        self.scopes.pop();
        if self.record.is_some() {
            self.open_records.pop();
        }
    }

    /// Record a place a name is read, with the scope it was found in and the binding it resolved to.
    ///
    /// The binding is the one the lookup found, not a second lookup by name: the scope is the innermost
    /// one that holds the name, and the binding is the last of that name in that scope, which is the one
    /// the resolver's own `binding` answers for an assignment.
    fn use_name(&mut self, name: &str, span: Span) {
        if self.record.is_none() {
            return;
        }
        let mut found = None;
        for index in (0..self.scopes.len()).rev() {
            if self.scopes[index].contains_key(name) {
                found = Some(index);
                break;
            }
        }
        let record = self.record.as_mut().expect("the record is there");
        // The binding is the last one of that name declared BEFORE the use, in the innermost scope that
        // covers the use: a name bound again later in the same scope does not reach back and capture the
        // reads that came before it.
        //
        // The scope is looked up in the record rather than taken from the resolver's own stack, because
        // the record holds a scope the stack does not, and a local that shadows a function's name makes
        // the two counts differ: an index into one is not an index into the other.
        let mut chosen: Option<(usize, usize)> = None;
        for (index, scope) in record.scopes.iter().enumerate() {
            if span.start < scope.range.start || scope.range.end < span.start {
                continue;
            }
            let Some(position) = scope
                .bindings
                .iter()
                .rposition(|bound| bound.name == name && bound.declaration.start < span.start)
            else {
                continue;
            };
            let closer = match chosen {
                Some((best, _)) => record.scopes[best].range.start < scope.range.start,
                None => true,
            };
            if closer {
                chosen = Some((index, position));
            }
        }
        let scope = chosen.map(|(index, _)| index).or(found).unwrap_or(0);
        let binding = chosen.map(|(_, position)| position);
        record.uses.push(UseRecord {
            name: name.to_string(),
            span,
            scope,
            binding,
        });
    }

    /// Bind a name in the scope that is open, and record where it is declared.
    /// Record a use for every name a written type mentions.
    ///
    /// A type name written in an annotation is a place a name is read, and it belongs in the record for
    /// the same reason a variable's read does: a question asked on it has to find the declaration, and a
    /// question asked on the declaration has to find it. The walk is over the written form, because that
    /// is where the span of each name is.
    fn note_type(&mut self, written: &crate::ast::TypeSyntax) {
        if !written.name.is_empty() {
            self.use_name(&written.name, written.name_span);
        }
        for argument in &written.args {
            self.note_type(argument);
        }
        if let Some(tuple) = &written.tuple {
            for element in tuple {
                self.note_type(element);
            }
        }
        if let Some(output) = &written.output {
            self.note_type(output);
        }
    }

    fn bind(&mut self, name: &str, binding: Binding, declaration: Span) {
        self.scopes
            .last_mut()
            .expect("there is always a scope")
            .insert(name.to_string(), binding);
        let Some(index) = self.open_records.last().copied() else {
            return;
        };
        if let Some(record) = self.record.as_mut() {
            record.scopes[index].bindings.push(BindingRecord {
                name: name.to_string(),
                declaration,
            });
        }
    }

    /// A builtin's name is taken: a function, a type or a case with that name would
    /// be the same name in the same call, and the compiler refuses the collision
    /// instead of choosing one reading silently (part 09 §9.1).
    fn reject_builtin(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        if crate::checker::builtin_arity(name).is_some() || is_builtin_type_name(name) {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3043",
                format!(
                    "`{name}` is a builtin, so it cannot also name a function, a type or a case"
                ),
                span,
            ));
        }
        Ok(())
    }

    fn check_program(&mut self, program: &Program) -> Result<(), Diagnostic> {
        // The file's own scope covers the file's items. It is recorded so that a scope index means the
        // same thing in the resolver's scopes and in the record: index n is index n in both.
        if let Some(record) = self.record.as_mut() {
            let span_of = |item: &crate::ast::Item| match item {
                crate::ast::Item::Fn(declaration) => declaration.span,
                crate::ast::Item::Struct(declaration) => declaration.span,
                crate::ast::Item::Enum(declaration) => declaration.span,
                crate::ast::Item::Trait(declaration) => declaration.span,
                crate::ast::Item::Extension(declaration) => declaration.span,
                crate::ast::Item::Stmt(statement) => statement.span(),
                _ => Span::new(0, 0),
            };
            let range = match (program.items.first(), program.items.last()) {
                (Some(first), Some(last)) => Span::new(span_of(first).start, span_of(last).end),
                _ => Span::new(0, 0),
            };
            self.open_records.push(record.scopes.len());
            record.scopes.push(ScopeRecord {
                range,
                bindings: Vec::new(),
            });
            for item in &program.items {
                let named = match item {
                    crate::ast::Item::Fn(declaration) => {
                        Some((&declaration.name, declaration.name_span, declaration.public))
                    }
                    crate::ast::Item::Struct(declaration) => {
                        Some((&declaration.name, declaration.name_span, declaration.public))
                    }
                    crate::ast::Item::Enum(declaration) => {
                        Some((&declaration.name, declaration.name_span, declaration.public))
                    }
                    crate::ast::Item::Trait(declaration) => {
                        Some((&declaration.name, declaration.name_span, declaration.public))
                    }
                    _ => None,
                };
                if let Some((name, declaration, public)) = named {
                    record.items.push(ItemRecord {
                        name: name.clone(),
                        written: crate::link::written_name(name).to_string(),
                        declaration,
                        public,
                    });
                }
            }
        }
        for function in program.functions() {
            self.reject_builtin(&function.name, function.name_span)?;
            // A name may hold more than one declaration when they take different numbers
            // of arguments; two that take the same number cannot be told apart, so the
            // set is ambiguous and the second is refused where it is written
            // (part 08 §8.4).
            let arities = self.functions.entry(function.name.clone()).or_default();
            if arities.contains(&function.params.len()) {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3090",
                    format!(
                        "`{}` is declared more than once taking {} argument{}, and the set has no one answer",
                        crate::link::written_name(&function.name),
                        function.params.len(),
                        if function.params.len() == 1 { "" } else { "s" }
                    ),
                    function.name_span,
                ));
            }
            arities.push(function.params.len());
            for param in &function.params {
                if let Some(annotation) = &param.annotation {
                    self.note_type(annotation);
                }
            }
            if let Some(result) = &function.return_type {
                self.note_type(result);
            }
            let mut seen = HashSet::new();
            for param in &function.params {
                if !seen.insert(param.name.as_str()) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3002",
                        format!(
                            "parameter `{}` appears twice in `{}`",
                            param.name, function.name
                        ),
                        param.span,
                    ));
                }
            }
        }

        for declaration in program.traits() {
            self.reject_builtin(&declaration.name, declaration.name_span)?;
            let mut methods = Vec::new();
            for method in &declaration.methods {
                methods.push(TraitMethod {
                    name: method.name.clone(),
                    params: method
                        .params
                        .iter()
                        .map(|param| param.annotation.clone())
                        .collect(),
                    result: method.return_type.clone(),
                });
            }
            if self
                .traits
                .insert(
                    declaration.name.clone(),
                    TraitInfo {
                        parameters: declaration
                            .type_params
                            .iter()
                            .map(|(name, _)| name.clone())
                            .collect(),
                        methods,
                    },
                )
                .is_some()
            {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3071",
                    format!(
                        "trait `{}` is declared more than once",
                        crate::link::written_name(&declaration.name)
                    ),
                    declaration.name_span,
                ));
            }
        }

        for item in &program.items {
            match item {
                Item::Trait(_) => {}
                Item::Enum(declaration) => {
                    self.reject_builtin(&declaration.name, declaration.name_span)?;
                    if !self.types.insert(declaration.name.clone()) {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3030",
                            format!(
                                "type `{}` is declared more than once",
                                crate::link::written_name(&declaration.name)
                            ),
                            declaration.name_span,
                        ));
                    }
                    let mut cases = HashSet::new();
                    for case in &declaration.cases {
                        self.reject_builtin(&case.name, case.name_span)?;
                        self.constructors.insert(case.name.clone());
                        if case.fields.is_empty() {
                            self.bare_cases.insert(case.name.clone());
                        }
                        if !cases.insert(case.name.as_str()) {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3031",
                                format!(
                                    "case `{}` appears twice in `{}`",
                                    case.name, declaration.name
                                ),
                                case.name_span,
                            ));
                        }
                        let mut fields = HashSet::new();
                        for field in &case.fields {
                            self.note_type(&field.annotation);
                            if !fields.insert(field.name.as_str()) {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3032",
                                    format!(
                                        "field `{}` appears twice in `{}`",
                                        field.name, case.name
                                    ),
                                    field.name_span,
                                ));
                            }
                        }
                    }
                }
                Item::Struct(declaration) => {
                    self.reject_builtin(&declaration.name, declaration.name_span)?;
                    self.constructors.insert(declaration.name.clone());
                    if !self.types.insert(declaration.name.clone()) {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3030",
                            format!(
                                "type `{}` is declared more than once",
                                crate::link::written_name(&declaration.name)
                            ),
                            declaration.name_span,
                        ));
                    }
                    let mut fields = HashSet::new();
                    for field in &declaration.fields {
                        self.note_type(&field.annotation);
                        if !fields.insert(field.name.as_str()) {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3032",
                                format!(
                                    "field `{}` appears twice in `{}`",
                                    field.name, declaration.name
                                ),
                                field.name_span,
                            ));
                        }
                    }
                }
                Item::Extension(declaration) => {
                    // The type it adds to has to be a type the language has.
                    let composite = matches!(
                        declaration.type_name.as_str(),
                        "Option" | "Result" | "List" | "Array" | "Map" | "Set"
                    );
                    if composite {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3076",
                            format!(
                                "`extension` adds methods to a type a value can have, and `{}` is a type that takes arguments: write the arguments, or extend the type a value of it has",
                                declaration.type_name
                            ),
                            declaration.type_span,
                        ));
                    }
                    if !self.types.contains(&declaration.type_name)
                        && !is_builtin_type_name(&declaration.type_name)
                    {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3060",
                            format!(
                                "`extension` adds methods to a type, and `{}` is not one",
                                declaration.type_name
                            ),
                            declaration.type_span,
                        ));
                    }
                    if let Some((trait_name, trait_span)) = &declaration.trait_name {
                        let Some(declared_trait) = self.traits.get(trait_name).cloned() else {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3070",
                                format!(
                                    "`{}` is not a trait the file declares, and `extension {}: {}` implements one",
                                    crate::link::written_name(trait_name),
                                    crate::link::written_name(&declaration.type_name),
                                    crate::link::written_name(trait_name)
                                ),
                                *trait_span,
                            ));
                        };
                        if !self
                            .implemented
                            .entry(declaration.type_name.clone())
                            .or_default()
                            .insert(trait_name.clone())
                        {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3067",
                                format!(
                                    "`{}` already implements `{trait_name}`, and one type implements a trait once",
                                    declaration.type_name
                                ),
                                *trait_span,
                            ));
                        }
                        // What the trait's own names stand for here: `Self` is the type
                        // that implements it, and a parameter of the trait is the
                        // argument the extension wrote (part 10 §10.3).
                        let mut bindings: std::collections::HashMap<
                            String,
                            crate::ast::TypeSyntax,
                        > = std::collections::HashMap::new();
                        let self_syntax = crate::ast::TypeSyntax {
                            borrow: None,
                            name: declaration.type_name.clone(),
                            name_span: declaration.type_span,
                            args: Vec::new(),
                            tuple: None,
                            length: None,
                            output: None,
                            optional: false,
                            span: declaration.type_span,
                        };
                        bindings.insert("Self".to_string(), self_syntax);
                        for (position, argument) in declaration.trait_args.iter().enumerate() {
                            if let Some(parameter) = declared_trait.parameters.get(position) {
                                bindings.insert(parameter.clone(), argument.clone());
                            }
                        }
                        let declared = declared_trait.methods.clone();
                        for declared_method in &declared {
                            let Some(method) = declaration
                                .methods
                                .iter()
                                .find(|method| method.name == declared_method.name)
                            else {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3065",
                                    format!(
                                        "`{trait_name}` declares `{}`, and `{}` does not implement it",
                                        declared_method.name, declaration.type_name
                                    ),
                                    *trait_span,
                                ));
                            };
                            let params_match = method.params.len() == declared_method.params.len()
                                && method.params.iter().zip(&declared_method.params).all(
                                    |(param, declared)| match (&param.annotation, declared) {
                                        (Some(written), Some(declared)) => {
                                            same_written(declared, written, &bindings)
                                        }
                                        (None, None) => true,
                                        _ => false,
                                    },
                                );
                            let result_match = match (&method.return_type, &declared_method.result)
                            {
                                (Some(written), Some(declared)) => {
                                    same_written(declared, written, &bindings)
                                }
                                (None, None) => true,
                                _ => false,
                            };
                            if !params_match || !result_match {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3066",
                                    format!(
                                        "`{trait_name}` declares `{}` with one signature, and this implementation writes another",
                                        declared_method.name
                                    ),
                                    method.name_span,
                                ));
                            }
                        }
                        for method in &declaration.methods {
                            if !declared.iter().any(|declared| declared.name == method.name) {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3068",
                                    format!(
                                        "`{trait_name}` does not declare `{}`, so `{}` cannot implement it",
                                        method.name, declaration.type_name
                                    ),
                                    method.name_span,
                                ));
                            }
                        }
                        for declared_method in &declared {
                            self.trait_method_spans.push((
                                declaration.type_name.clone(),
                                declared_method.name.clone(),
                                *trait_span,
                            ));
                        }
                    }
                    for method in &declaration.methods {
                        self.reject_builtin(&method.name, method.name_span)?;
                        if !method.type_params.is_empty() {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3077",
                                "a method cannot be generic yet: a generic function is a declaration of its own, and a method that takes type parameters arrives with the rest of the function surface"
                                    .to_string(),
                                method.name_span,
                            ));
                        }
                        let Some(receiver) = method.params.first() else {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3061",
                                format!(
                                    "`{}` needs a receiver: its first parameter is the value the method is called on, of type `{}`",
                                    method.name, declaration.type_name
                                ),
                                method.name_span,
                            ));
                        };
                        let written = receiver
                            .annotation
                            .as_ref()
                            .filter(|syntax| {
                                syntax.args.is_empty()
                                    && syntax.tuple.is_none()
                                    && syntax.output.is_none()
                                    && !syntax.optional
                            })
                            .map(|syntax| syntax.name.clone())
                            .unwrap_or_else(|| "a composite type".to_string());
                        // The receiver is the type the extension adds to, and `Self`
                        // names that type in an implementation as it does in a trait
                        // (part 09 YEV-OBJ-09).
                        if written != declaration.type_name && written != "Self" {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3062",
                                format!(
                                    "the first parameter of `{}` on `{}` is the value the method is called on, so it is `{}`, and this one is `{written}`",
                                    method.name, declaration.type_name, declaration.type_name
                                ),
                                receiver.span,
                            ));
                        }
                        let mut seen = HashSet::new();
                        for param in &method.params {
                            if !seen.insert(param.name.as_str()) {
                                return Err(Diagnostic::new(
                                    Phase::Resolve,
                                    "YEV3002",
                                    format!(
                                        "parameter `{}` appears twice in `{}`",
                                        param.name, method.name
                                    ),
                                    param.span,
                                ));
                            }
                        }
                        match &declaration.trait_name {
                            Some((trait_name, _)) => {
                                self.trait_methods
                                    .entry(declaration.type_name.clone())
                                    .or_default()
                                    .push((method.name.clone(), trait_name.clone()));
                            }
                            None => {
                                self.inherent
                                    .entry(declaration.type_name.clone())
                                    .or_default()
                                    .insert(method.name.clone());
                            }
                        }
                        let mangled = match &declaration.trait_name {
                            Some((trait_name, _)) => {
                                format!("{}.{}.{}", declaration.type_name, trait_name, method.name)
                            }
                            None => format!("{}.{}", declaration.type_name, method.name),
                        };
                        let arities = self.functions.entry(mangled).or_default();
                        if arities.contains(&method.params.len()) {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3063",
                                format!(
                                    "method `{}` on `{}` is declared more than once",
                                    method.name, declaration.type_name
                                ),
                                method.name_span,
                            ));
                        }
                        arities.push(method.params.len());
                    }
                }
                _ => {}
            }
        }

        // A method two traits give one type, with no method of the type's own to settle
        // it, has no one answer: refused once the whole file is read, so the order the
        // declarations are written in cannot decide it.
        for (type_name, method_name, span) in std::mem::take(&mut self.trait_method_spans) {
            let inherent = self
                .inherent
                .get(&type_name)
                .is_some_and(|names| names.contains(&method_name));
            if inherent {
                continue;
            }
            let mut traits: Vec<String> = self
                .trait_methods
                .get(&type_name)
                .map(|list| {
                    list.iter()
                        .filter(|(name, _)| *name == method_name)
                        .map(|(_, trait_name)| trait_name.clone())
                        .collect()
                })
                .unwrap_or_default();
            traits.sort();
            traits.dedup();
            if traits.len() > 1 {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3069",
                    format!(
                        "`{method_name}` on `{type_name}` comes from {}, and the call has no one answer",
                        traits.join(" and ")
                    ),
                    span,
                ));
            }
        }

        for statement in program.statements() {
            self.check_stmt(statement)?;
        }

        self.in_function = true;
        for function in program.functions() {
            // A parameter is bound once by the call.
            self.open_scope(
                function.span,
                function
                    .params
                    .iter()
                    .map(|param| (param.name.clone(), Binding::Param, param.span)),
            );
            for statement in &function.body {
                self.check_stmt(statement)?;
            }
            self.close_scope();
        }
        for (_, _, method) in program.methods() {
            self.open_scope(
                method.span,
                method
                    .params
                    .iter()
                    .map(|param| (param.name.clone(), Binding::Param, param.span)),
            );
            for statement in &method.body {
                self.check_stmt(statement)?;
            }
            self.close_scope();
        }
        self.in_function = false;
        Ok(())
    }

    // ------------------------------------------------------------ statements

    fn check_stmt(&mut self, statement: &Stmt) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Let {
                kind,
                name,
                name_span,
                annotation,
                value,
                ..
            } => {
                if let Some(annotation) = annotation {
                    self.note_type(annotation);
                }
                self.check_expr(value)?;
                if *kind == BindKind::Const && !is_literal(value) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3013",
                        format!(
                            "`{name}` is a `const`, so its value has to be a literal: a value computed when the program is compiled arrives with the type system"
                        ),
                        *name_span,
                    ));
                }
                let binding = match kind {
                    BindKind::Let => Binding::Let,
                    BindKind::Var => Binding::Var,
                    BindKind::Const => Binding::Const,
                };
                self.bind(name, binding, *name_span);
            }
            Stmt::Assign {
                name,
                name_span,
                value,
                ..
            } => {
                self.check_expr(value)?;
                if !self.is_defined(name) {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3003",
                        format!(
                            "cannot assign to `{name}`: no variable with that name is declared"
                        ),
                        *name_span,
                    ));
                }
                if let Some(boundary) = self.captured_from.last() {
                    let inside = self.scopes[*boundary..]
                        .iter()
                        .any(|scope| scope.contains_key(name));
                    if !inside {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3093",
                            format!(
                                "cannot assign to `{name}` inside an anonymous function: it is captured as a copy, so the assignment would be lost"
                            ),
                            *name_span,
                        ));
                    }
                }
                match self.binding(name) {
                    Binding::Var => {}
                    Binding::Let => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3010",
                            format!(
                                "cannot assign to `{name}`: it was declared with `let`, which binds a name once; declare it with `var` to let it change"
                            ),
                            *name_span,
                        ));
                    }
                    Binding::Const => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3012",
                            format!(
                                "cannot assign to `{name}`: it was declared with `const`, which binds a name to one value"
                            ),
                            *name_span,
                        ));
                    }
                    Binding::Param => {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3011",
                            format!(
                                "cannot assign to `{name}`: a parameter is bound once by the call; declare a `var` of your own to change it"
                            ),
                            *name_span,
                        ));
                    }
                }
            }
            Stmt::Expr(expr) => self.check_expr(expr)?,
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                span,
            } => {
                self.check_expr(cond)?;
                self.check_scoped(then_branch, *span)?;
                match else_branch {
                    Some(ElseBranch::Block(stmts)) => self.check_scoped(stmts, *span)?,
                    Some(ElseBranch::If(nested)) => self.check_stmt(nested)?,
                    None => {}
                }
            }
            Stmt::While { cond, body, span } => {
                self.check_expr(cond)?;
                // A `while` is a loop, so `break` and `continue` are at home in it
                // (part 10 §10.1).
                self.loops += 1;
                self.check_scoped(body, *span)?;
                self.loops -= 1;
            }
            Stmt::Return { value, span } => {
                if !self.in_function {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3004",
                        "`return` can only be used inside a function",
                        *span,
                    ));
                }
                if let Some(value) = value {
                    self.check_expr(value)?;
                }
            }
            Stmt::For {
                item,
                item_span,
                iterable,
                body,
                span,
            } => {
                self.check_expr(iterable)?;
                self.loops += 1;
                self.open_scope(*span, [(item.clone(), Binding::Let, *item_span)]);
                for statement in body {
                    self.check_stmt(statement)?;
                }
                self.close_scope();
                self.loops -= 1;
            }
            Stmt::Guard {
                condition,
                otherwise,
                span,
            } => {
                self.check_expr(condition)?;
                self.open_scope(*span, std::iter::empty());
                for statement in otherwise {
                    self.check_stmt(statement)?;
                }
                self.close_scope();
            }
            Stmt::Defer { body, span } => {
                self.open_scope(*span, std::iter::empty());
                for statement in body {
                    self.check_stmt(statement)?;
                }
                self.close_scope();
            }
            Stmt::Loop { body, span } => {
                self.loops += 1;
                self.check_scoped(body, *span)?;
                self.loops -= 1;
            }
            Stmt::Break(span) | Stmt::Continue(span) => {
                if self.loops == 0 {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3033",
                        "`break` and `continue` leave a loop, and this is not inside one"
                            .to_string(),
                        *span,
                    ));
                }
            }
            Stmt::Match { value, arms, .. } => {
                self.check_expr(value)?;
                for arm in arms {
                    self.open_scope(arm.span, std::iter::empty());
                    let mut names = HashSet::new();
                    match &arm.pattern {
                        Pattern::Case { bindings, span, .. } => {
                            for binding in bindings.iter().flatten() {
                                if !names.insert(binding.as_str()) {
                                    return Err(Diagnostic::new(
                                        Phase::Resolve,
                                        "YEV3034",
                                        format!("`{binding}` is bound twice in one pattern"),
                                        arm.pattern.span(),
                                    ));
                                }
                                // A name a pattern binds is a binding like any other, so it is
                                // recorded like one: the arm's scope binds it, and a use of it
                                // resolves to that binding rather than to `none`, which is what
                                // the form says for a function, a builtin or a case - a name
                                // that no scope binds. The pattern carries one span for all of
                                // its names, so that is the span the record gives each of them.
                                self.bind(binding, Binding::Let, *span);
                            }
                        }
                        Pattern::Binding { name, span } => {
                            // A bare name that is a case matches that case and binds nothing: the
                            // interpreter and the checker decide the same way, by the type the arm
                            // matched, and the resolver's own reading of a bare name is the set of
                            // cases the file declares. Binding it here would put a name in the
                            // arm's scope that the language does not bind, and the record would say
                            // the arm binds `On` in `when On`.
                            if !self.bare_cases.contains(name) {
                                self.bind(name, Binding::Let, *span);
                            }
                        }
                        Pattern::Wildcard(_) => {}
                    }
                    if let Some(guard) = &arm.guard {
                        self.check_expr(guard)?;
                    }
                    for statement in &arm.body {
                        self.check_stmt(statement)?;
                    }
                    self.close_scope();
                }
            }
            Stmt::Block { stmts, span } => self.check_scoped(stmts, *span)?,
        }
        Ok(())
    }

    fn check_scoped(&mut self, statements: &[Stmt], fallback: Span) -> Result<(), Diagnostic> {
        // The scope covers the statements in it: from the first one's start to the last one's end, or
        // the whole statement when there are none, so an empty block still has a range.
        let range = match (statements.first(), statements.last()) {
            (Some(first), Some(last)) => Span::new(first.span().start, last.span().end),
            _ => fallback,
        };
        self.open_scope(range, std::iter::empty());
        for statement in statements {
            self.check_stmt(statement)?;
        }
        self.close_scope();
        Ok(())
    }

    // ----------------------------------------------------------- expressions

    fn check_expr(&mut self, expr: &Expr) -> Result<(), Diagnostic> {
        match expr {
            // Both are replaced before the resolver runs (part 14 §14.2).
            Expr::MacroParam { .. } | Expr::MacroCall { .. } => {}
            Expr::Int(_, _) => {}
            Expr::IntTyped {
                value,
                type_name,
                span,
            } => check_integer_type(*value, type_name, false, *span)?,
            Expr::FloatTyped {
                value,
                type_name,
                span,
            } => check_float_type(*value, type_name, *span)?,
            Expr::Float(_, _) | Expr::Str(_, _) | Expr::Bool(_, _) | Expr::None(_) => {}
            Expr::List(items, _) | Expr::Tuple(items, _) => {
                for item in items {
                    self.check_expr(item)?;
                }
            }
            Expr::Map(entries, _) => {
                for (key, value) in entries {
                    self.check_expr(key)?;
                    self.check_expr(value)?;
                }
            }
            // An anonymous function's body is checked where it is written, with its own
            // parameters in scope (part 08 §8.5).
            Expr::Lambda(lambda) => {
                let mut scope = HashMap::new();
                for param in &lambda.params {
                    if scope.insert(param.name.clone(), Binding::Param).is_some() {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3089",
                            format!(
                                "`{}` is declared twice as a parameter of one function",
                                param.name
                            ),
                            param.span,
                        ));
                    }
                }
                // A name from outside is captured as a copy, so assigning to it inside
                // the body would be a write that goes nowhere (part 08 §8.5): the depth
                // this lambda's own scopes begin at is what tells the two apart, and it
                // is the depth before the lambda's own parameters are in scope.
                self.captured_from.push(self.scopes.len());
                self.open_scope(
                    lambda.span,
                    lambda
                        .params
                        .iter()
                        .map(|param| (param.name.clone(), Binding::Param, param.span)),
                );
                let saved = self.in_function;
                self.in_function = true;
                for statement in &lambda.body {
                    self.check_stmt(statement)?;
                }
                self.in_function = saved;
                self.captured_from.pop();
                self.close_scope();
            }
            Expr::Try { value, .. } => self.check_expr(value)?,
            Expr::Borrow { value, .. } => self.check_expr(value)?,
            Expr::Field { value, .. } | Expr::Element { value, .. } => self.check_expr(value)?,
            Expr::Index { value, index, .. } => {
                self.check_expr(value)?;
                self.check_expr(index)?;
            }
            Expr::Cast { value, .. } => self.check_expr(value)?,
            Expr::Fallback {
                value, fallback, ..
            } => {
                self.check_expr(value)?;
                self.check_expr(fallback)?;
            }
            Expr::Var { name, span } => {
                self.use_name(name, *span);
                if !self.is_defined(name)
                    && !self.bare_cases.contains(name)
                    && !self.functions.contains_key(name)
                {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3005",
                        format!("undefined variable `{name}`"),
                        *span,
                    ));
                }
            }
            Expr::Unary { op, operand, .. } => {
                // A minus in front of a literal is part of the value: `-128#Int8` is
                // the lowest `Int8` and has to fit, while `128#Int8` does not.
                match (op, &**operand) {
                    (UnOp::Neg, Expr::Int(_, _)) => {}
                    (
                        UnOp::Neg,
                        Expr::FloatTyped {
                            value,
                            type_name,
                            span,
                        },
                    ) => check_float_type(-value, type_name, *span)?,
                    (
                        UnOp::Neg,
                        Expr::IntTyped {
                            value,
                            type_name,
                            span,
                        },
                    ) => check_integer_type(*value, type_name, true, *span)?,
                    _ => self.check_expr(operand)?,
                }
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.check_expr(lhs)?;
                self.check_expr(rhs)?;
            }
            Expr::Call {
                callee,
                callee_span,
                args,
                ..
            } => {
                // A name written on an argument is a field name in a construction and
                // nothing at all in a call, and a name that looks deliberate and
                // computes something else is worse than a refusal (part 08 §8.5).
                if !self.is_a_constructor(callee) {
                    if let Some(named) = args.iter().find(|arg| arg.name.is_some()) {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3098",
                            "a call takes its arguments in order: named arguments are not implemented, so a name written here would be ignored".to_string(),
                            named.name_span.unwrap_or(*callee_span),
                        ));
                    }
                }
                // The name written at the call is a use of it, so a question about it finds the
                // declaration: a function is not a binding any scope holds, and this is the record of
                // the places its name is read.
                self.use_name(callee, *callee_span);
                for arg in args {
                    self.check_expr(&arg.value)?;
                }
                self.check_call(callee, *callee_span, args.len())?;
            }
            Expr::CallValue { callee, args, .. } => {
                self.check_expr(callee)?;
                for arg in args {
                    self.check_expr(&arg.value)?;
                }
            }
        }
        Ok(())
    }

    /// Whether a name is a struct or an enum case, which is built rather than called.
    fn is_a_constructor(&self, name: &str) -> bool {
        self.constructors.contains(name)
    }

    fn check_call(&self, callee: &str, span: Span, argc: usize) -> Result<(), Diagnostic> {
        if self.is_a_constructor(callee) {
            return Ok(());
        }
        if let Some(arities) = self.functions.get(callee) {
            // Any arity the set declares is a call the name can answer; the checker
            // then chooses among the declarations of that arity (part 08 §8.4).
            if !arities.contains(&argc) {
                // Every arity the set declares, not the first one: a program that declares `area`
                // with one and with two arguments was told "function `area` takes 1 argument but 3
                // were given", which is the compiler misdescribing the program in front of it.
                let mut counts = arities.clone();
                counts.sort_unstable();
                counts.dedup();
                let takes = if counts.len() == 1 {
                    arguments(counts[0])
                } else {
                    let listed: Vec<String> = counts.iter().map(|n| n.to_string()).collect();
                    format!("{} arguments", listed.join(" or "))
                };
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3006",
                    format!(
                        "function `{}` takes {takes} but {argc} {} given",
                        crate::link::written_name(callee),
                        were(argc)
                    ),
                    span,
                ));
            }
            return Ok(());
        }
        match builtin_arity(callee) {
            Some(Some(expected)) if expected != argc => Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3007",
                format!(
                    "`{callee}` takes {} but {argc} {} given",
                    arguments(expected),
                    were(argc)
                ),
                span,
            )),
            Some(_) => Ok(()),
            None => {
                // A call through a variable is a call through a function value; the
                // checker knows the variable's type and refuses it when it is not one.
                if self.is_defined(callee) {
                    Ok(())
                } else {
                    Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3009",
                        format!("unknown function `{callee}`"),
                        span,
                    ))
                }
            }
        }
    }

    fn is_defined(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .rev()
            .any(|scope| scope.contains_key(name))
    }

    /// How the binding the program would assign to was bound.
    ///
    /// A name declared with `let` is bound once; `var` is the word for a binding
    /// that changes (part 06, YEV-LEX-11). A parameter is bound once by the call.
    fn binding(&self, name: &str) -> Binding {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
            .unwrap_or(Binding::Let)
    }
}

fn arguments(count: usize) -> String {
    if count == 1 {
        "1 argument".to_string()
    } else {
        format!("{count} arguments")
    }
}

fn were(count: usize) -> &'static str {
    if count == 1 {
        "was"
    } else {
        "were"
    }
}

/// Whether an expression is a literal: the only initializer a `const` accepts
/// until the compiler can evaluate constant expressions (part 06 YEV-LEX-10).
fn is_literal(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Int(..)
            | Expr::IntTyped { .. }
            | Expr::Float(..)
            | Expr::FloatTyped { .. }
            | Expr::Str(..)
            | Expr::Bool(..)
    )
}

/// Check that a whole number fits the type its suffix names.
///
/// The lexer cannot do this: the sign is a separate token, so only the checker
/// knows whether the value being typed is the literal or its negation. `-128#Int8`
/// fits; `128#Int8` does not.
fn check_integer_type(
    value: i128,
    type_name: &str,
    negated: bool,
    span: Span,
) -> Result<(), Diagnostic> {
    let numeric =
        crate::lexer::numeric_suffix(type_name).expect("the lexer checked the suffix name");
    let crate::lexer::NumericKind::Integer { min, max, .. } = numeric.kind else {
        return Ok(());
    };
    let signed = if negated { -value } else { value };
    // The maximum is a `u128`, so a value at or above zero is compared in that
    // width and `UInt128`'s real maximum is the one the message states.
    let below = signed < min;
    let above = signed >= 0 && signed as u128 > max;
    if below || above {
        let range = format!("{min} to {max}");
        return Err(does_not_fit(signed, type_name, &range, span));
    }
    Ok(())
}

/// Check that a literal with a fractional part fits the type its suffix names.
fn check_float_type(value: f64, type_name: &str, span: Span) -> Result<(), Diagnostic> {
    let numeric =
        crate::lexer::numeric_suffix(type_name).expect("the lexer checked the suffix name");
    let crate::lexer::NumericKind::Float { max } = numeric.kind else {
        return Ok(());
    };
    if value.abs() > max {
        let range = format!("-{max:e} to {max:e}");
        return Err(does_not_fit(value, type_name, &range, span));
    }
    Ok(())
}

/// One message for one condition: a value outside the range of the type it names.
fn does_not_fit<T: std::fmt::Display>(
    value: T,
    type_name: &str,
    range: &str,
    span: Span,
) -> Diagnostic {
    Diagnostic::new(
        Phase::Resolve,
        "YEV3015",
        format!("the value `{value}` does not fit in `{type_name}`, which holds {range}"),
        span,
    )
}

/// The type names the language owns: a type or a case cannot take one of them, or a
/// program could write a declaration the checker reads as the builtin.
/// The type names a declaration may not take, in one place a test can read.
///
/// `is_builtin_type_name` is the authority; this list is the same names written out so that the
/// checker in YEV, which cannot call into this file, can be held to them. The test below checks every
/// name here against the predicate, and `compiler/tests/bootstrap_checker.rs` compares this list to the
/// checker's copy in both directions.
pub fn builtin_type_names() -> &'static [&'static str] {
    &[
        "Bool",
        "String",
        "Unit",
        "Option",
        "Result",
        "List",
        "Array",
        "Range",
        "File",
        "Task",
        "TaskGroup",
        "Int8",
        "Int16",
        "Int32",
        "Int64",
        "Int128",
        "UInt8",
        "UInt16",
        "UInt32",
        "UInt64",
        "UInt128",
        "Float16",
        "Float32",
        "Float64",
    ]
}

fn is_builtin_type_name(name: &str) -> bool {
    matches!(
        name,
        "Bool"
            | "String"
            | "Unit"
            | "Option"
            | "Result"
            | "List"
            | "Array"
            | "Range"
            | "File"
            | "Task"
            | "TaskGroup"
    ) || crate::types::numeric_from_name(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;
    use crate::source::Source;

    fn check(text: &str) -> Result<(), Diagnostic> {
        let source = Source::new("test.yev", text);
        let tokens = tokenize(&source).expect("should lex");
        let program = parse(tokens).expect("should parse");
        resolve(&program)
    }

    fn check_error(text: &str) -> Diagnostic {
        check(text).expect_err("expected a check error")
    }

    #[test]
    fn accepts_a_well_formed_program() {
        check("fn add(a: Int64, b: Int64) -> Int64 { return a + b; } print(add(1, 2));")
            .expect("should pass");
    }

    #[test]
    fn functions_may_be_called_before_they_are_declared() {
        check("print(double(2)); fn double(n: Int64) -> Int64 { return n * 2; }")
            .expect("should pass");
    }

    #[test]
    fn functions_may_read_globals_declared_after_them() {
        check("fn total() -> Int64 { return base + 1; } let base = 1; print(total());")
            .expect("should pass");
    }

    #[test]
    fn reports_an_undefined_variable() {
        let diagnostic = check_error("print(missing);");
        assert!(diagnostic.message.contains("undefined variable `missing`"));
    }

    #[test]
    fn reports_a_variable_used_before_its_declaration() {
        let diagnostic = check_error("print(x); let x = 1;");
        assert!(diagnostic.message.contains("undefined variable `x`"));
    }

    #[test]
    fn reports_assignment_to_an_undeclared_variable() {
        let diagnostic = check_error("x = 1;");
        assert!(diagnostic.message.contains("cannot assign to `x`"));
    }

    #[test]
    fn reports_a_block_scoped_variable_used_outside_its_block() {
        let diagnostic = check_error("{ let inner = 1; } print(inner);");
        assert!(diagnostic.message.contains("undefined variable `inner`"));
    }

    #[test]
    fn reports_an_unknown_function() {
        let diagnostic = check_error("print(nope(1));");
        assert!(diagnostic.message.contains("unknown function `nope`"));
    }

    #[test]
    fn reports_too_many_arguments() {
        let diagnostic = check_error("fn f(a: Int64) -> Int64 { return a; } print(f(1, 2));");
        assert!(
            diagnostic
                .message
                .contains("function `f` takes 1 argument but 2 were given"),
            "unexpected message: {}",
            diagnostic.message
        );
    }

    #[test]
    fn reports_too_few_arguments() {
        let diagnostic =
            check_error("fn f(a: Int64, b: Int64) -> Int64 { return a; } print(f(1));");
        assert!(
            diagnostic
                .message
                .contains("function `f` takes 2 arguments but 1 was given"),
            "unexpected message: {}",
            diagnostic.message
        );
    }

    #[test]
    fn reports_a_duplicate_function() {
        let diagnostic = check_error("fn f() -> Int64 { return 1; } fn f() -> Int64 { return 2; }");
        assert!(diagnostic.message.contains("declared more than once"));
    }

    #[test]
    fn reports_a_duplicate_parameter() {
        let diagnostic = check_error("fn f(a: Int64, a: Int64) -> Int64 { return a; }");
        assert!(diagnostic.message.contains("parameter `a` appears twice"));
    }

    #[test]
    fn reports_return_outside_a_function() {
        let diagnostic = check_error("return 1;");
        assert!(diagnostic
            .message
            .contains("`return` can only be used inside a function"));
    }

    #[test]
    fn a_call_through_a_variable_is_left_to_the_checker() {
        // The resolver knows names, not types: a variable may hold a function, so the
        // call is checked where the variable's type is known.
        check("let f = 1; print(f());").expect("the checker refuses this, not the resolver");
    }

    #[test]
    fn shadowing_an_outer_variable_is_allowed() {
        check("let x = 1; { let x = 2; print(x); } print(x);").expect("should pass");
    }

    /// A read of a name is a use, and it carries the scope it was found in and the binding it resolved
    /// to - so a tool can answer "where is this declared" without looking the name up again.
    #[test]
    fn a_use_carries_its_scope_and_the_binding_it_resolved_to() {
        let text = "fn f(n: Int64) -> Int64 {\n    return n;\n}\n";
        let source = crate::source::Source::new("a.yev", text);
        let compiled = crate::compile(&source).expect("it compiles");
        let record = super::resolve_with_record(compiled.program()).expect("it resolves");
        let use_of_n = record
            .uses
            .iter()
            .find(|used| used.name == "n")
            .expect("the return reads n");
        assert_eq!(
            &text[use_of_n.span.start..use_of_n.span.end],
            "n",
            "a use points at the name"
        );
        assert_eq!(use_of_n.scope, 1, "the function's scope, not the file's");
        let binding = use_of_n.binding.expect("a parameter is a binding");
        assert_eq!(
            record.scopes[1].bindings[binding].name, "n",
            "the binding the use resolved to is the parameter"
        );
        let declaration = record.scopes[1].bindings[binding].declaration;
        assert_eq!(&text[declaration.start..declaration.end], "n");
    }

    /// A block inside a function is a scope of its own, and the record has it with what it binds.
    #[test]
    fn the_record_holds_the_scope_a_block_opens() {
        let text = "fn f() -> Int64 {\n    {\n        let inner = 1;\n        print(inner);\n    }\n    return 0;\n}\n";
        let source = crate::source::Source::new("a.yev", text);
        let compiled = crate::compile(&source).expect("it compiles");
        let record = super::resolve_with_record(compiled.program()).expect("it resolves");
        assert_eq!(
            record.scopes.len(),
            3,
            "the file, the function and the block: {:?}",
            record.scopes
        );
        let inner: Vec<&str> = record.scopes[2]
            .bindings
            .iter()
            .map(|binding| binding.name.as_str())
            .collect();
        assert_eq!(inner, vec!["inner"], "the block binds what it declares");
        let range = record.scopes[2].range;
        assert!(
            text[range.start..range.end].starts_with("let inner"),
            "the block's range covers its own statements: {:?}",
            &text[range.start..range.end]
        );
    }

    /// The record holds a scope per function, with the range of the function and the names it binds
    /// where the source writes them - which is what a tool answering "where is this declared" needs.
    #[test]
    fn the_record_holds_a_scope_per_function_with_its_parameters() {
        let text = "fn first(n: Int64, m: Int64) -> Int64 {\n    return n;\n}\n\nfn second() -> Int64 {\n    return 1;\n}\n";
        let source = crate::source::Source::new("a.yev", text);
        let compiled = crate::compile(&source).expect("it compiles");
        let record = super::resolve_with_record(compiled.program()).expect("it resolves");
        assert_eq!(
            record.scopes.len(),
            3,
            "the file and one scope per function, and nothing else: {:?}",
            record.scopes
        );
        let first = &record.scopes[1];
        let names: Vec<&str> = first
            .bindings
            .iter()
            .map(|binding| binding.name.as_str())
            .collect();
        assert_eq!(names, vec!["n", "m"], "the parameters, in order");
        for binding in &first.bindings {
            assert_eq!(
                &text[binding.declaration.start..binding.declaration.end],
                binding.name.as_str(),
                "a binding's declaration is where the source writes the name"
            );
        }
    }
}

#[cfg(test)]
mod builtin_type_name_tests {
    use super::*;

    /// Every name the list holds is a builtin type name, and the list is the size it was measured at.
    #[test]
    fn every_listed_builtin_type_name_is_a_builtin() {
        for name in builtin_type_names() {
            assert!(
                is_builtin_type_name(name),
                "`{name}` is listed as a builtin type name and `is_builtin_type_name` says it is not"
            );
        }
        assert_eq!(
            builtin_type_names().len(),
            24,
            "the list of builtin type names moved; a type added to `is_builtin_type_name` belongs here too"
        );
    }
}

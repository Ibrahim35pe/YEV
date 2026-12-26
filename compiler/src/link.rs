//! What each module's names mean once a project is linked (part 05 §5.6).
//!
//! The modules of a project are merged into one program, and the checker, the interpreter
//! and the resolver all work by name. So each module's declarations are given a name of
//! their own before the merge: the entry module keeps the names it wrote, and every other
//! module's declarations are written `<module>::<name>`, which no program can spell. That
//! is what makes two modules able to declare one name, and it is what a qualified name
//! such as `User.Point` resolves to.
//!
//! This module decides what every name means. Applying it to the tree is the linker's
//! rewrite, which reads the [`ModuleEnv`] built here.

use std::collections::BTreeMap;

use crate::ast::{Expr, Item, Pattern, Program, Stmt};
use crate::diagnostic::{Diagnostic, Phase};
use crate::modules::ModuleSource;
use crate::span::Span;

/// What one module's names mean.
#[derive(Debug, Default)]
pub struct ModuleEnv {
    /// The module's own name.
    pub module: String,
    /// The prefix its declarations carry: empty for the entry module.
    pub prefix: String,
    /// Its own declarations: the name as written, and the name it is known by.
    pub own: BTreeMap<String, String>,
    /// The enum cases it declares: the case's name as written, and the name it is known
    /// by. A case is reached by its bare name, so it needs one of its own too.
    pub cases: BTreeMap<String, String>,
    /// The modules it imports, by the name it writes them under: the last part of the
    /// module's name, or the alias.
    pub qualifiers: BTreeMap<String, String>,
    /// The names it takes from other modules one at a time, `import a.b.{X, Y}`.
    pub selective: BTreeMap<String, String>,
}

impl ModuleEnv {
    /// The name a bare name in this module stands for, if it is one of the module's own
    /// declarations or a name it imports.
    pub fn resolve(&self, name: &str) -> Option<&str> {
        self.own
            .get(name)
            .or_else(|| self.cases.get(name))
            .or_else(|| self.selective.get(name))
            .map(String::as_str)
    }

    /// The prefix a qualifier stands for, as in `User.Point`.
    pub fn qualifier(&self, name: &str) -> Option<&str> {
        self.qualifiers.get(name).map(String::as_str)
    }
}

/// The name a reader wrote, given the name the merged program knows it by.
///
/// A module's declarations carry `<module>::` in front of them so two modules can declare
/// one name, and no program can write that. A message that names a declaration says what
/// the reader wrote, never the internal name.
pub fn written_name(name: &str) -> &str {
    match name.rsplit_once("::") {
        Some((_, written)) => written,
        None => name,
    }
}

/// A declaration of any module, as the linker needs to know it.
#[derive(Debug)]
pub struct Decl {
    /// The module that declares it.
    pub module: String,
    /// Whether it says `pub`.
    pub public: bool,
    /// Whether it is a trait, which is what `sealed` applies to.
    pub trait_decl: bool,
    /// Whether it is a case of an enum: a case is written bare, so a pattern decides
    /// whether a name is one of these or a binding.
    pub case_decl: bool,
    /// Whether the trait is sealed: implemented only in the module that declares it
    /// (part 09 YEV-OBJ-14).
    pub sealed: bool,
}

/// What the whole project's names mean.
#[derive(Debug)]
pub struct Link {
    /// One environment per module, in the order they were given. Every module's own names
    /// are collected before any import is read, so a module may be handed over before or
    /// after the modules it imports; a name a module *imported* is another matter, because
    /// what one module takes from another is read in one pass, so a chain of imports must
    /// arrive dependencies first (which is the order the module graph produces).
    pub envs: Vec<ModuleEnv>,
    /// Every declaration, by the name it is known by.
    pub decls: BTreeMap<String, Decl>,
}

impl Link {
    /// The environment of a module.
    pub fn env(&self, module: &str) -> Option<&ModuleEnv> {
        self.envs.iter().find(|env| env.module == module)
    }
}

/// Work out what every module's names mean, and refuse what cannot be linked.
pub fn analyse(ordered: &[ModuleSource], entry: &str) -> Result<Link, Diagnostic> {
    let mut link = Link {
        envs: Vec::new(),
        decls: BTreeMap::new(),
    };
    for module in ordered {
        let prefix = if module.name == entry {
            String::new()
        } else {
            format!("{}::", module.name)
        };
        let mut env = ModuleEnv {
            module: module.name.clone(),
            prefix: prefix.clone(),
            ..ModuleEnv::default()
        };
        // The module's own declarations, and the names they are known by.
        for item in &module.program.items {
            match item {
                // A macro is a rewrite rather than a declaration the program can reach by name
                // (part 14 §14.2).
                Item::Macro(_) => {}
                Item::Fn(declaration) => {
                    let internal = format!("{prefix}{}", declaration.name);
                    env.own.insert(declaration.name.clone(), internal.clone());
                    link.decls.insert(
                        internal,
                        Decl {
                            module: module.name.clone(),
                            public: declaration.public,
                            trait_decl: false,
                            sealed: false,
                            case_decl: false,
                        },
                    );
                }
                Item::Struct(declaration) => {
                    let internal = format!("{prefix}{}", declaration.name);
                    env.own.insert(declaration.name.clone(), internal.clone());
                    link.decls.insert(
                        internal,
                        Decl {
                            module: module.name.clone(),
                            public: declaration.public,
                            trait_decl: false,
                            sealed: false,
                            case_decl: false,
                        },
                    );
                }
                Item::Enum(declaration) => {
                    let internal = format!("{prefix}{}", declaration.name);
                    env.own.insert(declaration.name.clone(), internal.clone());
                    link.decls.insert(
                        internal.clone(),
                        Decl {
                            module: module.name.clone(),
                            public: declaration.public,
                            trait_decl: false,
                            sealed: false,
                            case_decl: false,
                        },
                    );
                    // A case carries its module's name like every other declaration: a
                    // case is written bare, so without it a private enum's case would be
                    // reachable from anywhere in the project.
                    for case in &declaration.cases {
                        let case_internal = format!("{prefix}{}", case.name);
                        env.cases.insert(case.name.clone(), case_internal.clone());
                        link.decls.insert(
                            case_internal,
                            Decl {
                                module: module.name.clone(),
                                public: declaration.public,
                                trait_decl: false,
                                sealed: false,
                                case_decl: true,
                            },
                        );
                    }
                }
                Item::Trait(declaration) => {
                    let internal = format!("{prefix}{}", declaration.name);
                    env.own.insert(declaration.name.clone(), internal.clone());
                    link.decls.insert(
                        internal,
                        Decl {
                            module: module.name.clone(),
                            public: declaration.public,
                            trait_decl: true,
                            sealed: declaration.sealed,
                            case_decl: false,
                        },
                    );
                }
                Item::Extension(declaration) => {
                    // An extension adds methods to a type; the methods are functions named
                    // after the type, so they are known by the type's name once it is
                    // resolved, which the rewrite does with the environment.
                    let _ = declaration;
                }
                Item::Import(_) | Item::Stmt(_) => {}
            }
        }
        link.envs.push(env);
    }

    // The modules each one imports, and the names it writes them under.
    for module in ordered {
        let mut qualifiers: BTreeMap<String, String> = BTreeMap::new();
        let mut selective: BTreeMap<String, String> = BTreeMap::new();
        for import in module.program.imports() {
            // `modules::order` refuses an import of a module the project does not hold
            // before anything is linked, so a module missing here is the linker being
            // handed modules that were not ordered.
            let Some(target) = link.envs.iter().find(|env| env.module == import.module) else {
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3117",
                    format!(
                        "`{}` imports `{}`, which is not one of the modules being linked",
                        module.name, import.module
                    ),
                    import.span,
                ));
            };
            let qualifier = import
                .alias
                .clone()
                .unwrap_or_else(|| last_part(&import.module).to_string());
            if !import.names.is_empty() {
                for name in &import.names {
                    let Some(internal) = target.resolve(name) else {
                        return Err(Diagnostic::new(
                            Phase::Resolve,
                            "YEV3118",
                            format!(
                                "`{}` takes `{name}` from `{}`, and that module declares nothing by that name",
                                module.name, import.module
                            ),
                            import.span,
                        ));
                    };
                    if let Some(seen) = selective.get(name) {
                        if seen != internal {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3119",
                                format!(
                                    "`{name}` arrives twice in `{}`, and a name that arrives twice is refused rather than resolved by order",
                                    module.name
                                ),
                                import.span,
                            ));
                        }
                    }
                    // What a selective import brings is a declaration of another module,
                    // so it has to say `pub`, whether or not the name is used.
                    if let Some(declared) = link.decls.get(internal) {
                        if declared.module != module.name && !declared.public {
                            return Err(Diagnostic::new(
                                Phase::Resolve,
                                "YEV3122",
                                format!(
                                    "`{name}` is declared in `{}`, and it does not say `pub`: what a module exports is what says `pub`",
                                    declared.module
                                ),
                                import.span,
                            ));
                        }
                    }
                    selective.insert(name.clone(), internal.to_string());
                }
                continue;
            }
            if let Some(seen) = qualifiers.get(&qualifier) {
                if seen != &target.prefix {
                    return Err(Diagnostic::new(
                        Phase::Resolve,
                        "YEV3120",
                        format!(
                            "`{qualifier}` names two modules in `{}`, and a name that arrives twice is refused rather than resolved by order",
                            module.name
                        ),
                        import.span,
                    ));
                }
            }
            qualifiers.insert(qualifier, target.prefix.clone());
        }
        let env = link
            .envs
            .iter_mut()
            .find(|env| env.module == module.name)
            .expect("every module has an environment");
        // A selective name that is also one of the module's own is refused: the module
        // would have two answers for one name.
        for name in selective.keys() {
            if env.own.contains_key(name) || env.cases.contains_key(name) {
                // The caret belongs on the import that brought the name, not on the first
                // line of the first module.
                let span = module
                    .program
                    .imports()
                    .find(|import| import.names.iter().any(|imported| imported == name))
                    .map(|import| import.span)
                    .unwrap_or(Span::new(0, 0));
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3121",
                    format!(
                        "`{name}` arrives from another module and is also declared in `{}`, and a name that arrives twice is refused rather than resolved by order",
                        module.name
                    ),
                    span,
                ));
            }
        }
        env.qualifiers = qualifiers;
        env.selective = selective;
    }

    // A `sealed` trait may be implemented only in the module that declares it
    // (part 09 YEV-OBJ-14).
    for module in ordered {
        let Some(env) = link.env(&module.name) else {
            continue;
        };
        for item in &module.program.items {
            let Item::Extension(declaration) = item else {
                continue;
            };
            let Some((trait_name, trait_span)) = &declaration.trait_name else {
                continue;
            };
            let Some(internal) = env.resolve(trait_name) else {
                continue;
            };
            let Some(declared) = link.decls.get(internal) else {
                continue;
            };
            if !declared.trait_decl || !declared.sealed || declared.module == module.name {
                continue;
            }
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3123",
                format!(
                    "`{trait_name}` is sealed, and it is implemented in `{}` rather than in `{}`, the module that declares it",
                    module.name, declared.module
                ),
                *trait_span,
            ));
        }
    }
    // A `pub` declaration may name only types that are reachable, so a type that does not
    // say `pub` cannot appear in a public signature (part 05 §5.6 YEV-FILE-08).
    for module in ordered {
        let Some(env) = link.env(&module.name) else {
            continue;
        };
        for item in &module.program.items {
            let public = match item {
                Item::Fn(declaration) => declaration.public,
                Item::Struct(declaration) => declaration.public,
                Item::Enum(declaration) => declaration.public,
                Item::Trait(declaration) => declaration.public,
                Item::Extension(declaration) => declaration.public,
                Item::Import(_) | Item::Stmt(_) | Item::Macro(_) => false,
            };
            if !public {
                continue;
            }
            let (declaration_name, written_types) = public_signature(item);
            for (name, span) in written_types {
                let Some(internal) = env.resolve(&name) else {
                    continue;
                };
                let Some(declared) = link.decls.get(internal) else {
                    continue;
                };
                if declared.case_decl || declared.public {
                    continue;
                }
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3127",
                    format!(
                        "`{declaration_name}` says `pub` and its signature names `{name}`, which does not say `pub`: what a module exports is what says `pub`, and a public signature is part of what it exports"
                    ),
                    span,
                ));
            }
        }
    }
    Ok(link)
}

/// The types a declaration writes in its signature, and the name the declaration is known
/// by, for the rule that a `pub` signature names only reachable types.
fn public_signature(item: &Item) -> (String, Vec<(String, Span)>) {
    let mut types = Vec::new();
    match item {
        Item::Fn(declaration) => {
            for param in &declaration.params {
                if let Some(annotation) = &param.annotation {
                    collect_types(annotation, &mut types);
                }
            }
            if let Some(result) = &declaration.return_type {
                collect_types(result, &mut types);
            }
            for clause in &declaration.where_clauses {
                types.push((clause.trait_name.clone(), clause.trait_span));
                for argument in &clause.trait_args {
                    collect_types(argument, &mut types);
                }
            }
            (declaration.name.clone(), types)
        }
        Item::Struct(declaration) => {
            for field in &declaration.fields {
                collect_types(&field.annotation, &mut types);
            }
            (declaration.name.clone(), types)
        }
        Item::Enum(declaration) => {
            for case in &declaration.cases {
                for field in &case.fields {
                    collect_types(&field.annotation, &mut types);
                }
            }
            (declaration.name.clone(), types)
        }
        Item::Trait(declaration) => {
            for method in &declaration.methods {
                for param in &method.params {
                    if let Some(annotation) = &param.annotation {
                        collect_types(annotation, &mut types);
                    }
                }
                if let Some(result) = &method.return_type {
                    collect_types(result, &mut types);
                }
            }
            (declaration.name.clone(), types)
        }
        Item::Extension(declaration) => {
            for method in &declaration.methods {
                for param in &method.params {
                    if let Some(annotation) = &param.annotation {
                        collect_types(annotation, &mut types);
                    }
                }
                if let Some(result) = &method.return_type {
                    collect_types(result, &mut types);
                }
            }
            (declaration.type_name.clone(), types)
        }
        Item::Import(_) | Item::Stmt(_) | Item::Macro(_) => (String::new(), types),
    }
}

/// Every type name written in a type, with where it is written.
fn collect_types(ty: &crate::ast::TypeSyntax, types: &mut Vec<(String, Span)>) {
    if !ty.name.is_empty() {
        types.push((ty.name.clone(), ty.name_span));
    }
    for argument in &ty.args {
        collect_types(argument, types);
    }
    if let Some(tuple) = &ty.tuple {
        for element in tuple {
            collect_types(element, types);
        }
    }
    if let Some(output) = &ty.output {
        collect_types(output, types);
    }
}

fn last_part(module: &str) -> &str {
    module.rsplit('.').next().unwrap_or(module)
}

/// Give every module's declarations a name of their own, and rewrite what refers to them.
///
/// The entry module keeps the names it wrote. Every other module's declarations are
/// written `<module>::<name>`, and every reference to one is rewritten to match, so two
/// modules can declare one name and a qualified name such as `User.Point` becomes the
/// name the rest of the compiler already knows how to look up.
///
/// What `pub` will refuse once the visibility check lands: a name that resolves to another
/// module's declaration which does not say `pub`.
pub fn rewrite(ordered: &[ModuleSource], link: &Link) -> Result<Vec<ModuleSource>, Diagnostic> {
    let mut rewritten = Vec::new();
    for module in ordered {
        let env = link
            .env(&module.name)
            .expect("every module has an environment");
        let mut rewriter = Rewriter {
            env,
            link,
            scopes: Vec::new(),
            type_parameters: Vec::new(),
        };
        let mut program = module.program.clone();
        rewriter.program(&mut program)?;
        rewritten.push(ModuleSource {
            name: module.name.clone(),
            program,
        });
    }
    Ok(rewritten)
}

/// One module's rewrite: its environment, and the names bound inside the declaration it is
/// walking, so a local binding keeps its name and hides an import.
struct Rewriter<'a> {
    env: &'a ModuleEnv,
    link: &'a Link,
    scopes: Vec<Vec<String>>,
    type_parameters: Vec<String>,
}

impl Rewriter<'_> {
    fn program(&mut self, program: &mut Program) -> Result<(), Diagnostic> {
        // An import is not part of the merged program: what it brought is in the names.
        program
            .items
            .retain(|item| !matches!(item, Item::Import(_)));
        // The top level of a program is one scope, so a `let` there hides an import for
        // the statements after it.
        self.scopes.push(Vec::new());
        for item in &mut program.items {
            self.item(item)?;
        }
        self.scopes.pop();
        Ok(())
    }

    fn item(&mut self, item: &mut Item) -> Result<(), Diagnostic> {
        match item {
            // A macro is expanded before the linker runs, so there is no name here to rewrite
            // (part 14 §14.2).
            Item::Macro(_) => {}
            Item::Fn(declaration) => {
                declaration.name = format!("{}{}", self.env.prefix, declaration.name);
                self.function(declaration)?;
            }
            Item::Struct(declaration) => {
                declaration.name = format!("{}{}", self.env.prefix, declaration.name);
                for field in &mut declaration.fields {
                    self.ty(&mut field.annotation)?;
                }
            }
            Item::Enum(declaration) => {
                declaration.name = format!("{}{}", self.env.prefix, declaration.name);
                for case in &mut declaration.cases {
                    // A case carries the module's name and its own, which is the name
                    // `analyse` records for a reference to it.
                    case.name = format!("{}{}", self.env.prefix, case.name);
                    for field in &mut case.fields {
                        self.ty(&mut field.annotation)?;
                    }
                }
            }
            Item::Trait(declaration) => {
                declaration.name = format!("{}{}", self.env.prefix, declaration.name);
                self.type_parameters = declaration
                    .type_params
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect();
                for method in &mut declaration.methods {
                    for param in &mut method.params {
                        if let Some(annotation) = &mut param.annotation {
                            self.ty(annotation)?;
                        }
                    }
                    if let Some(result) = &mut method.return_type {
                        self.ty(result)?;
                    }
                }
                self.type_parameters.clear();
            }
            Item::Extension(declaration) => {
                // The type the extension adds to, and the trait it implements, are names
                // like any other; the methods are functions named after the type, so their
                // names carry the type's rewritten name too.
                declaration.module = self.env.module.clone();
                let written = declaration.type_name.clone();
                let internal = self.type_name(&written, declaration.type_span)?;
                declaration.type_name = internal.clone();
                if let Some((trait_name, trait_span)) = &declaration.trait_name {
                    let resolved = self.type_name(trait_name, *trait_span)?;
                    declaration.trait_name = Some((resolved, *trait_span));
                }
                // A method keeps the name the parser gave it: the rest of the compiler
                // reaches it through the extension's type, which is resolved above, so
                // rewriting the method's own name would name it twice.
                let _ = &internal;
                for method in &mut declaration.methods {
                    self.function(method)?;
                }
            }
            Item::Stmt(statement) => self.statement(statement)?,
            Item::Import(_) => {}
        }
        Ok(())
    }

    fn function(&mut self, declaration: &mut crate::ast::FnDecl) -> Result<(), Diagnostic> {
        self.scopes.push(Vec::new());
        self.type_parameters = declaration
            .type_params
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        for param in &mut declaration.params {
            if let Some(annotation) = &mut param.annotation {
                self.ty(annotation)?;
            }
            self.bind(&param.name);
        }
        if let Some(result) = &mut declaration.return_type {
            self.ty(result)?;
        }
        for clause in &mut declaration.where_clauses {
            clause.trait_name = self.type_name(&clause.trait_name, clause.trait_span)?;
            for argument in &mut clause.trait_args {
                self.ty(argument)?;
            }
        }
        for condition in declaration.requires.iter_mut() {
            self.expr(condition)?;
        }
        for condition in declaration.ensures.iter_mut() {
            self.expr(condition)?;
        }
        self.statements(&mut declaration.body)?;
        self.scopes.pop();
        self.type_parameters.clear();
        Ok(())
    }

    /// A name written in this module, as the merged program knows it.
    ///
    /// A name that resolves to another module's declaration which does not say `pub` is
    /// refused here: that is what `pub` means once a program has more than one module.
    fn name(&self, written: &str, span: Span) -> Result<String, Diagnostic> {
        if self.bound(written) {
            return Ok(written.to_string());
        }
        let Some(internal) = self.env.resolve(written) else {
            return Ok(written.to_string());
        };
        self.visible(internal, written, span)?;
        Ok(internal.to_string())
    }

    /// Refuse a declaration of another module that does not say `pub`.
    fn visible(&self, internal: &str, written: &str, span: Span) -> Result<(), Diagnostic> {
        let Some(declared) = self.link.decls.get(internal) else {
            return Ok(());
        };
        if declared.module == self.env.module || declared.public {
            return Ok(());
        }
        Err(Diagnostic::new(
            Phase::Resolve,
            "YEV3122",
            format!(
                "`{written}` is declared in `{}`, and it does not say `pub`: what a module exports is what says `pub`",
                declared.module
            ),
            span,
        ))
    }

    /// A type written in this module, as the merged program knows it.
    fn type_name(&self, written: &str, span: Span) -> Result<String, Diagnostic> {
        if self.type_parameters.iter().any(|param| param == written) {
            return Ok(written.to_string());
        }
        if let Some((qualifier, rest)) = written.rsplit_once('.') {
            if !self.bound(qualifier) {
                if let Some(prefix) = self.env.qualifier(qualifier) {
                    let resolved = format!("{prefix}{rest}");
                    self.visible(&resolved, written, span)?;
                    return Ok(resolved);
                }
            }
        }
        self.name(written, span)
    }

    fn bound(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .any(|scope| scope.iter().any(|bound| bound == name))
    }

    fn bind(&mut self, name: &str) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(name.to_string());
        }
    }

    fn ty(&mut self, ty: &mut crate::ast::TypeSyntax) -> Result<(), Diagnostic> {
        if !ty.name.is_empty() {
            ty.name = self.type_name(&ty.name, ty.name_span)?;
        }
        for argument in &mut ty.args {
            self.ty(argument)?;
        }
        if let Some(tuple) = &mut ty.tuple {
            for element in tuple {
                self.ty(element)?;
            }
        }
        if let Some(output) = &mut ty.output {
            self.ty(output)?;
        }
        Ok(())
    }

    fn statements(&mut self, statements: &mut Vec<Stmt>) -> Result<(), Diagnostic> {
        for statement in statements {
            self.statement(statement)?;
        }
        Ok(())
    }

    fn statement(&mut self, statement: &mut Stmt) -> Result<(), Diagnostic> {
        match statement {
            Stmt::Let {
                name,
                annotation,
                value,
                ..
            } => {
                if let Some(annotation) = annotation {
                    self.ty(annotation)?;
                }
                self.expr(value)?;
                // The name is bound after its value is read, so `let x = x;` reads the
                // outer `x`, as it does in the resolver.
                self.bind(name);
            }
            Stmt::Assign { value, .. } => self.expr(value)?,
            Stmt::Expr(expr) => self.expr(expr)?,
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.expr(cond)?;
                self.scopes.push(Vec::new());
                self.statements(then_branch)?;
                self.scopes.pop();
                match else_branch {
                    Some(crate::ast::ElseBranch::Block(block)) => {
                        self.scopes.push(Vec::new());
                        self.statements(block)?;
                        self.scopes.pop();
                    }
                    Some(crate::ast::ElseBranch::If(statement)) => self.statement(statement)?,
                    None => {}
                }
            }
            Stmt::While { cond, body, .. } => {
                self.expr(cond)?;
                self.scopes.push(Vec::new());
                self.statements(body)?;
                self.scopes.pop();
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    self.expr(value)?;
                }
            }
            Stmt::For {
                item,
                iterable,
                body,
                ..
            } => {
                self.expr(iterable)?;
                self.scopes.push(Vec::new());
                self.bind(item);
                self.statements(body)?;
                self.scopes.pop();
            }
            Stmt::Loop { body, .. } => {
                self.scopes.push(Vec::new());
                self.statements(body)?;
                self.scopes.pop();
            }
            Stmt::Guard {
                condition,
                otherwise,
                ..
            } => {
                self.expr(condition)?;
                self.scopes.push(Vec::new());
                self.statements(otherwise)?;
                self.scopes.pop();
            }
            Stmt::Defer { body, .. } => {
                self.scopes.push(Vec::new());
                self.statements(body)?;
                self.scopes.pop();
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Match { value, arms, .. } => {
                self.expr(value)?;
                for arm in arms {
                    self.scopes.push(Vec::new());
                    self.pattern(&mut arm.pattern)?;
                    if let Some(guard) = &mut arm.guard {
                        self.expr(guard)?;
                    }
                    self.statements(&mut arm.body)?;
                    self.scopes.pop();
                }
            }
            Stmt::Block { stmts, .. } => {
                self.scopes.push(Vec::new());
                self.statements(stmts)?;
                self.scopes.pop();
            }
        }
        Ok(())
    }

    fn pattern(&mut self, pattern: &mut Pattern) -> Result<(), Diagnostic> {
        match pattern {
            Pattern::Case {
                name,
                name_span,
                bindings,
                ..
            } => {
                *name = self.name(name, *name_span)?;
                for binding in bindings.iter_mut().flatten() {
                    self.bind(binding);
                }
            }
            Pattern::Binding { name, span } => {
                // A bare name in a pattern is a case when it names one, and a binding
                // otherwise. It is resolved the way an expression name is, so a case that
                // arrived by a selective import is a case here too, and a name that
                // resolves to anything else stays a binding.
                let resolved = self.name(name, *span)?;
                let is_case = self
                    .link
                    .decls
                    .get(&resolved)
                    .is_some_and(|declared| declared.case_decl);
                if is_case {
                    *name = resolved;
                } else {
                    self.bind(name);
                }
            }
            Pattern::Wildcard(_) => {}
        }
        Ok(())
    }

    fn expr(&mut self, expr: &mut Expr) -> Result<(), Diagnostic> {
        match expr {
            Expr::Int(_, _)
            | Expr::IntTyped { .. }
            | Expr::FloatTyped { .. }
            | Expr::Float(_, _)
            | Expr::Str(_, _)
            | Expr::Bool(_, _)
            | Expr::None(_) => {}
            // Both are replaced before the linker runs (part 14 §14.2).
            Expr::MacroParam { .. } | Expr::MacroCall { .. } => {}
            Expr::List(items, _) | Expr::Tuple(items, _) => {
                for item in items {
                    self.expr(item)?;
                }
            }
            Expr::Map(entries, _) => {
                for (key, value) in entries {
                    self.expr(key)?;
                    self.expr(value)?;
                }
            }
            Expr::Index { value, index, .. } => {
                self.expr(value)?;
                self.expr(index)?;
            }
            Expr::Element { value, .. } => self.expr(value)?,
            Expr::Field { value, name, .. } => {
                // `User.Point`: a qualifier and a name, which the merged program knows as
                // one name.
                if let Expr::Var {
                    name: qualifier, ..
                } = value.as_ref()
                {
                    if !self.bound(qualifier) {
                        if let Some(prefix) = self.env.qualifier(qualifier) {
                            let resolved = format!("{prefix}{name}");
                            let written = format!("{qualifier}.{name}");
                            self.visible(&resolved, &written, expr.span())?;
                            *expr = Expr::Var {
                                name: resolved,
                                span: expr.span(),
                            };
                            return Ok(());
                        }
                    }
                }
                self.expr(value)?;
            }
            Expr::Cast { value, target, .. } => {
                self.expr(value)?;
                self.ty(target)?;
            }
            Expr::Fallback {
                value, fallback, ..
            } => {
                self.expr(value)?;
                self.expr(fallback)?;
            }
            Expr::Var { name, span } => *name = self.name(name, *span)?,
            Expr::Try { value, .. } => self.expr(value)?,
            Expr::Borrow { value, .. } => self.expr(value)?,
            Expr::Unary { operand, .. } => self.expr(operand)?,
            Expr::Binary { lhs, rhs, .. } => {
                self.expr(lhs)?;
                self.expr(rhs)?;
            }
            Expr::Call {
                callee,
                callee_span,
                args,
                ..
            } => {
                *callee = self.name(callee, *callee_span)?;
                for arg in args {
                    self.expr(&mut arg.value)?;
                }
            }
            Expr::Lambda(lambda) => {
                self.scopes.push(Vec::new());
                for param in &mut lambda.params {
                    if let Some(annotation) = &mut param.annotation {
                        self.ty(annotation)?;
                    }
                    self.bind(&param.name);
                }
                if let Some(result) = &mut lambda.return_type {
                    self.ty(result)?;
                }
                self.statements(&mut lambda.body)?;
                self.scopes.pop();
            }
            Expr::CallValue { callee, args, span } => {
                // `User.id(3)` and `User.Wrap(4)`: a call through a qualified name is a
                // plain call once the name is resolved, and the checker's call path is
                // the one that knows a generic and a constructor.
                if let Expr::Field {
                    value,
                    name,
                    name_span,
                    ..
                } = callee.as_ref()
                {
                    if let Expr::Var {
                        name: qualifier, ..
                    } = value.as_ref()
                    {
                        if !self.bound(qualifier) {
                            if let Some(prefix) = self.env.qualifier(qualifier) {
                                let resolved = format!("{prefix}{name}");
                                let written = format!("{qualifier}.{name}");
                                self.visible(&resolved, &written, *name_span)?;
                                let mut values = Vec::new();
                                for arg in args {
                                    self.expr(&mut arg.value)?;
                                    values.push(arg.clone());
                                }
                                *expr = Expr::Call {
                                    callee: resolved,
                                    callee_span: *name_span,
                                    args: values,
                                    span: *span,
                                };
                                return Ok(());
                            }
                        }
                    }
                }
                self.expr(callee)?;
                for arg in args {
                    self.expr(&mut arg.value)?;
                }
            }
        }
        Ok(())
    }
}

/// Every name a module declares at its top level, by the name it is known by.
pub fn declared_names(program: &Program) -> Vec<&str> {
    let mut names = Vec::new();
    for item in &program.items {
        match item {
            // A macro is not a name a program reaches (part 14 §14.2).
            Item::Macro(_) => {}
            Item::Fn(declaration) => names.push(declaration.name.as_str()),
            Item::Struct(declaration) => names.push(declaration.name.as_str()),
            Item::Enum(declaration) => names.push(declaration.name.as_str()),
            Item::Trait(declaration) => names.push(declaration.name.as_str()),
            Item::Extension(declaration) => {
                for method in &declaration.methods {
                    names.push(method.name.as_str());
                }
            }
            Item::Import(_) | Item::Stmt(_) => {}
        }
    }
    names
}

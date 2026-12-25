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

use crate::ast::{Item, Program};
use crate::diagnostic::{Diagnostic, Phase};
use crate::modules::ModuleSource;
use crate::span::Span;

/// The name a declaration is known by once the project is linked.
pub fn internal_name(module: &str, entry: &str, name: &str) -> String {
    if module == entry {
        name.to_string()
    } else {
        format!("{module}::{name}")
    }
}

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

/// A declaration of any module, as the linker needs to know it.
#[derive(Debug)]
pub struct Decl {
    /// The module that declares it.
    pub module: String,
    /// Whether it says `pub`.
    pub public: bool,
    /// Whether it is a trait.
    pub trait_decl: bool,
}

/// What the whole project's names mean.
#[derive(Debug)]
pub struct Link {
    /// One environment per module, in the order the modules are built.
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
                Item::Fn(declaration) => {
                    let internal = format!("{prefix}{}", declaration.name);
                    env.own.insert(declaration.name.clone(), internal.clone());
                    link.decls.insert(
                        internal,
                        Decl {
                            module: module.name.clone(),
                            public: declaration.public,
                            trait_decl: false,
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
                        },
                    );
                    for case in &declaration.cases {
                        let case_internal = format!("{internal}.{}", case.name);
                        env.cases.insert(case.name.clone(), case_internal.clone());
                        link.decls.insert(
                            case_internal,
                            Decl {
                                module: module.name.clone(),
                                public: declaration.public,
                                trait_decl: false,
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
        let mut imports = Vec::new();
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
            imports.push(import);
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
                return Err(Diagnostic::new(
                    Phase::Resolve,
                    "YEV3121",
                    format!(
                        "`{name}` arrives from another module and is also declared in `{}`, and a name that arrives twice is refused rather than resolved by order",
                        module.name
                    ),
                    Span::new(0, 0),
                ));
            }
        }
        env.qualifiers = qualifiers;
        env.selective = selective;
    }

    Ok(link)
}

fn last_part(module: &str) -> &str {
    module.rsplit('.').next().unwrap_or(module)
}

/// Every name a program declares at the top level, which is what a module may not repeat.
pub fn declared_names(program: &Program) -> Vec<&str> {
    let mut names = Vec::new();
    for item in &program.items {
        match item {
            Item::Fn(declaration) => names.push(declaration.name.as_str()),
            Item::Struct(declaration) => names.push(declaration.name.as_str()),
            Item::Enum(declaration) => names.push(declaration.name.as_str()),
            Item::Trait(declaration) => names.push(declaration.name.as_str()),
            Item::Extension(_) | Item::Import(_) | Item::Stmt(_) => {}
        }
    }
    names
}

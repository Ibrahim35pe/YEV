//! `@derive(Eq)`: the comparison a type asks for, generated as a function a person and a test
//! can read (part 14 §14.4, YEV-META-05).
//!
//! Generation happens once, on the tree the parser produced, before anything is checked: the
//! generated function is an ordinary function from there on, so what runs is what a person reads
//! when the build prints it. Nothing about it depends on the time, the machine or a hash order,
//! so two builds of the same file print the same source.

use crate::ast::{
    AttributeArgument, BinOp, Expr, ExtensionDecl, FnDecl, Item, Param, Stmt, StructDecl,
    TypeSyntax,
};
use crate::diagnostic::{Diagnostic, Phase};

/// The comparison `@derive` generates in this subset.
pub const DERIVED_EQUALITY: &str = "Eq";

/// The name of the method a derived comparison is written as. It is a method of the type that
/// asked for it, so two types that derive `Eq` have one each and neither name stands in for the
/// other: a method is reached through the value it compares.
pub const DERIVED_EQUALITY_FUNCTION: &str = "equal";

/// Expand every `@derive(Eq)` in the program into the function it names, in source order, after
/// the type it belongs to.
pub fn expand(items: &mut Vec<Item>) -> Result<(), Diagnostic> {
    // Each struct is paired with what it generated, so an extension is spliced in after the
    // declaration it belongs to and not after the first struct the walk happens to reach: a type
    // that derives nothing leaves the order alone (part 14 §14.4).
    let mut counts = Vec::with_capacity(items.len());
    let mut generated = Vec::new();
    for item in items.iter() {
        let count = match item {
            Item::Struct(declaration) => {
                let extensions = extensions_of(declaration)?;
                let count = extensions.len();
                generated.extend(extensions);
                count
            }
            _ => 0,
        };
        counts.push(count);
    }
    if generated.is_empty() {
        return Ok(());
    }
    let mut with_generated = Vec::with_capacity(items.len() + generated.len());
    let mut generated = generated.into_iter();
    for (item, count) in items.drain(..).zip(counts) {
        with_generated.push(item);
        for _ in 0..count {
            if let Some(extension) = generated.next() {
                with_generated.push(Item::Extension(extension));
            }
        }
    }
    *items = with_generated;
    Ok(())
}

/// The functions the program's `@derive` attributes generate, in source order. This is what the
/// build prints, and it is worked out from the declarations alone so that printing a file does
/// not depend on having expanded it first.
pub fn generated(items: &[Item]) -> Result<Vec<ExtensionDecl>, Diagnostic> {
    let mut extensions = Vec::new();
    for item in items {
        if let Item::Struct(declaration) = item {
            extensions.extend(extensions_of(declaration)?);
        }
    }
    Ok(extensions)
}

/// The generated source, exactly as the build writes it: one function per derivation, in source
/// order, with a line naming what it was generated from. The same file gives the same text.
pub fn source(extensions: &[ExtensionDecl]) -> String {
    let mut out = String::new();
    for extension in extensions {
        let function = &extension.methods[0];
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!(
            "// generated from `@derive({DERIVED_EQUALITY})`\n"
        ));
        out.push_str(&format!("extension {} {{\n", extension.type_name));
        let parameters: Vec<String> = function
            .params
            .iter()
            .map(|parameter| {
                let annotation = parameter
                    .annotation
                    .as_ref()
                    .map(written_type)
                    .unwrap_or_default();
                format!("{}: {annotation}", parameter.name)
            })
            .collect();
        let result = function
            .return_type
            .as_ref()
            .map(written_type)
            .unwrap_or_default();
        out.push_str(&format!(
            "    fn {}({}) -> {result} {{\n",
            function.name,
            parameters.join(", ")
        ));
        for statement in &function.body {
            out.push_str(&format!("        {}\n", written_statement(statement)));
        }
        out.push_str("    }\n}\n");
    }
    out
}

/// The functions one type's `@derive` attributes generate.
fn extensions_of(declaration: &StructDecl) -> Result<Vec<ExtensionDecl>, Diagnostic> {
    let mut extensions = Vec::new();
    let mut derived_equality: Option<&crate::ast::Attribute> = None;
    for attribute in &declaration.attributes {
        if attribute.name != "derive" {
            continue;
        }
        // The registry's rule, applied here as well so that a build that generates before it
        // checks refuses the same things in the same words.
        if attribute.argument != Some(AttributeArgument::Name(DERIVED_EQUALITY.to_string())) {
            return Err(Diagnostic::new(
                Phase::Resolve,
                "YEV3154",
                format!(
                    "`@derive` names the comparison it generates, and the one this subset generates is `{DERIVED_EQUALITY}`: write `@derive({DERIVED_EQUALITY})`"
                ),
                attribute.span,
            ));
        }
        // A second `@derive` of the same comparison is refused by the checker's one rule for a
        // duplicate attribute; the first one is the derivation this build makes.
        if derived_equality.is_none() {
            derived_equality = Some(attribute);
        }
    }
    let Some(attribute) = derived_equality else {
        return Ok(extensions);
    };
    let mut body = None;
    for field in &declaration.fields {
        // The comparison is written over the fields in the order they are declared, and each
        // field's own position is where a field that cannot be compared is refused, so the
        // diagnostic points at the field rather than at the attribute.
        let left = Expr::Field {
            value: Box::new(Expr::Var {
                name: "a".to_string(),
                span: attribute.span,
            }),
            name: field.name.clone(),
            name_span: field.name_span,
            span: field.name_span,
        };
        let right = Expr::Field {
            value: Box::new(Expr::Var {
                name: "b".to_string(),
                span: attribute.span,
            }),
            name: field.name.clone(),
            name_span: field.name_span,
            span: field.name_span,
        };
        let equal = Expr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(left),
            rhs: Box::new(right),
            span: field.name_span,
        };
        body = Some(match body {
            None => equal,
            Some(written) => Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(written),
                rhs: Box::new(equal),
                span: attribute.span,
            },
        });
    }
    // A type with no fields is equal to any other value of itself, and the generated source says
    // so rather than generating a function with an empty body.
    let value = body.unwrap_or(Expr::Bool(true, attribute.span));
    let type_syntax = |name: &str, name_span| TypeSyntax {
        borrow: None,
        name: name.to_string(),
        name_span,
        args: Vec::new(),
        tuple: None,
        length: None,
        output: None,
        optional: false,
        span: name_span,
    };
    let method = FnDecl {
        attributes: Vec::new(),
        public: declaration.public,
        asynchronous: false,
        name: DERIVED_EQUALITY_FUNCTION.to_string(),
        name_span: attribute.span,
        type_params: Vec::new(),
        hints: Vec::new(),
        where_clauses: Vec::new(),
        params: vec![
            Param {
                name: "a".to_string(),
                span: attribute.span,
                annotation: Some(type_syntax(&declaration.name, declaration.name_span)),
            },
            Param {
                name: "b".to_string(),
                span: attribute.span,
                annotation: Some(type_syntax(&declaration.name, declaration.name_span)),
            },
        ],
        return_type: Some(type_syntax("Bool", attribute.span)),
        requires: Vec::new(),
        ensures: Vec::new(),
        body: vec![Stmt::Return {
            value: Some(value),
            span: attribute.span,
        }],
        span: attribute.span,
    };
    extensions.push(ExtensionDecl {
        public: declaration.public,
        type_name: declaration.name.clone(),
        type_span: declaration.name_span,
        trait_name: None,
        trait_args: Vec::new(),
        methods: vec![method],
        module: String::new(),
        span: attribute.span,
    });
    Ok(extensions)
}

/// A type as the source writes it, for the generated and the emitted text.
///
/// The form is the source's, not a normalized one: `(Int64) -> Int64` is printed with the parentheses
/// the source put around the inputs, and its inputs are inputs rather than type arguments, so they are
/// never printed in angle brackets. The parser records a function type's inputs in `args` (its `name`
/// is empty), which is why the two cases are separated here rather than folded into one.
pub fn written_type(syntax: &TypeSyntax) -> String {
    let mut written = if let Some(output) = &syntax.output {
        let inputs = syntax
            .args
            .iter()
            .map(written_type)
            .collect::<Vec<_>>()
            .join(", ");
        format!("({inputs}) -> {}", written_type(output))
    } else {
        let name = match &syntax.tuple {
            Some(elements) => format!(
                "({})",
                elements
                    .iter()
                    .map(written_type)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => syntax.name.clone(),
        };
        let mut written = name;
        if !syntax.args.is_empty() {
            written.push('<');
            written.push_str(
                &syntax
                    .args
                    .iter()
                    .map(written_type)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            written.push('>');
        }
        if let Some(length) = syntax.length {
            written.push_str(&format!(", {length}"));
        }
        written
    };
    if syntax.optional {
        written = format!("?{written}");
    }
    if let Some(mutable) = syntax.borrow {
        written = if mutable {
            format!("&mut {written}")
        } else {
            format!("&{written}")
        };
    }
    written
}

fn written_statement(statement: &Stmt) -> String {
    match statement {
        Stmt::Return { value, .. } => match value {
            Some(value) => format!("return {};", written_expr(value)),
            None => "return;".to_string(),
        },
        other => format!("{other:?}"),
    }
}

fn written_expr(expr: &Expr) -> String {
    match expr {
        Expr::Var { name, .. } => name.clone(),
        Expr::Field { value, name, .. } => format!("{}.{name}", written_expr(value)),
        Expr::Bool(value, _) => value.to_string(),
        Expr::Binary { op, lhs, rhs, .. } => {
            let operator = match op {
                BinOp::Eq => "==",
                BinOp::And => "&&",
                other => return format!("{other:?}"),
            };
            format!("{} {operator} {}", written_expr(lhs), written_expr(rhs))
        }
        other => format!("{other:?}"),
    }
}

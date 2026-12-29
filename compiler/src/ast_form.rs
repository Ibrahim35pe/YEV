//! The parser's answer in a written form another program can produce (`docs/bootstrap/ast.md`).
//!
//! The bootstrap's third item is a parser written in YEV, and it is held to Stage 0's parser the way
//! the lexer is held to Stage 0's tokens: both sides write the same lines and a test compares them a
//! line at a time. This module is Stage 0's side. It walks the tree the parser built and writes one
//! line a node, in source order, indented by depth, with the node's own facts and its span, so that a
//! difference of structure and a difference of span are both visible on the line that carries it.
//!
//! Every variant of every node the parser answers with has a line here, and the `match` arms have no
//! catch-all: a node added to the syntax tree cannot be left out of the form without this file
//! failing to build, which is what keeps the form from quietly describing less than the parser does.

use crate::ast::{
    Arg, AttributeArgument, BindKind, ElseBranch, Expr, Item, Pattern, Stmt, TypeSyntax, UnOp,
};
use crate::span::Span;

/// The written form of a program's items.
pub fn write(items: &[Item]) -> String {
    let mut out = String::new();
    for item in items {
        write_item(&mut out, item, 0);
    }
    out
}

/// One node's line: the kind, its facts in the order this file writes them, and its span.
fn line(out: &mut String, depth: usize, kind: &str, facts: &[String], span: Span) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(kind);
    for fact in facts {
        out.push(' ');
        out.push_str(fact);
    }
    out.push_str(&format!(" {}..{}\n", span.start, span.end));
}

/// A text's bytes in lowercase hex, the same rule the token form uses: two escaping rules that
/// disagree would make two different texts read the same.
fn hex(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// A list of names, each in hex, separated by commas: a fact is a number, a boolean or a text in
/// hex, and a list of texts is each of them in hex, so nothing here has to be decoded to be read.
fn hex_list(names: &[String]) -> String {
    let written: Vec<String> = names.iter().map(|name| hex(name)).collect();
    written.join(",")
}

fn hex_list_str(names: &[&str]) -> String {
    let written: Vec<String> = names.iter().map(|name| hex(name)).collect();
    written.join(",")
}

/// A written type, in the form the source writes it: the name, its arguments, a borrow and an
/// optional are all part of what the parser read, so all of them are written.
fn written_type(syntax: &TypeSyntax) -> String {
    let mut out = String::new();
    if let Some(mutable) = syntax.borrow {
        out.push_str(if mutable { "&mut " } else { "&" });
    }
    if let Some(elements) = &syntax.tuple {
        let written: Vec<String> = elements.iter().map(written_type).collect();
        out.push('(');
        out.push_str(&written.join(","));
        out.push(')');
    } else {
        out.push_str(&syntax.name);
        if !syntax.args.is_empty() {
            let written: Vec<String> = syntax.args.iter().map(written_type).collect();
            out.push('<');
            out.push_str(&written.join(","));
            out.push('>');
        }
        if let Some(length) = syntax.length {
            out.push(';');
            out.push_str(&length.to_string());
        }
    }
    if syntax.optional {
        out.push('?');
    }
    if let Some(output) = &syntax.output {
        out.push_str(" -> ");
        out.push_str(&written_type(output));
    }
    out
}

/// The span of an item as it is written, which begins at the first attribute in front of it: the
/// attributes are part of what was written there, so a node's span has to hold them.
fn with_attributes(span: Span, attributes: &[crate::ast::Attribute]) -> Span {
    match attributes.first() {
        Some(first) => Span {
            start: first.span.start.min(span.start),
            end: span.end,
        },
        None => span,
    }
}

fn write_attribute(out: &mut String, attribute: &crate::ast::Attribute, depth: usize) {
    let mut facts = vec![format!("name {}", hex(&attribute.name))];
    match &attribute.argument {
        Some(AttributeArgument::Text(text)) => facts.push(format!("text {}", hex(text))),
        Some(AttributeArgument::Name(name)) => facts.push(format!("argument {}", hex(name))),
        None => {}
    }
    line(out, depth, "Attribute", &facts, attribute.span);
}

fn write_item(out: &mut String, item: &Item, depth: usize) {
    match item {
        Item::Import(import) => {
            let mut facts = vec![format!("module {}", hex(&import.module))];
            if !import.names.is_empty() {
                facts.push(format!("names {}", hex_list(&import.names)));
            }
            if let Some(alias) = &import.alias {
                facts.push(format!("alias {}", hex(alias)));
            }
            line(out, depth, "Item::Import", &facts, import.span);
        }
        Item::Fn(function) => {
            let mut facts = vec![
                format!("name {}", hex(&function.name)),
                format!("public {}", function.public),
                format!("async {}", function.asynchronous),
            ];
            if !function.type_params.is_empty() {
                let names: Vec<&str> = function
                    .type_params
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect();
                facts.push(format!("types {}", hex_list_str(&names)));
            }
            if !function.hints.is_empty() {
                facts.push(format!("hints {}", hex_list(&function.hints)));
            }
            line(
                out,
                depth,
                "Item::Fn",
                &facts,
                with_attributes(function.span, &function.attributes),
            );
            for attribute in &function.attributes {
                write_attribute(out, attribute, depth + 1);
            }
            for clause in &function.where_clauses {
                line(
                    out,
                    depth + 1,
                    "Where",
                    &{
                        let mut facts = vec![
                            format!("parameter {}", hex(&clause.parameter)),
                            format!("trait {}", hex(&clause.trait_name)),
                        ];
                        // The trait's arguments, `Iterable<Int64>`: a clause that names none says
                        // `none` rather than saying nothing, so a reader cannot mistake an absent
                        // field for a constraint written without arguments.
                        if clause.trait_args.is_empty() {
                            facts.push("trait_args none".to_string());
                        } else {
                            let written: Vec<String> =
                                clause.trait_args.iter().map(written_type).collect();
                            facts.push(format!("trait_args {}", hex_list(&written)));
                        }
                        facts
                    },
                    clause.trait_span,
                );
            }
            for param in &function.params {
                let mut facts = vec![format!("name {}", hex(&param.name))];
                match &param.annotation {
                    Some(annotation) => {
                        facts.push(format!("type {}", hex(&written_type(annotation))))
                    }
                    None => facts.push("type none".to_string()),
                }
                line(out, depth + 1, "Param", &facts, param.span);
            }
            match &function.return_type {
                Some(result) => line(
                    out,
                    depth + 1,
                    "Result",
                    &[format!("type {}", hex(&written_type(result)))],
                    result.span,
                ),
                None => line(
                    out,
                    depth + 1,
                    "Result",
                    &["type none".to_string()],
                    function.name_span,
                ),
            }
            for requires in &function.requires {
                line(out, depth + 1, "Requires", &[], requires.span());
                write_expr(out, requires, depth + 2);
            }
            for ensures in &function.ensures {
                line(out, depth + 1, "Ensures", &[], ensures.span());
                write_expr(out, ensures, depth + 2);
            }
            for statement in &function.body {
                write_stmt(out, statement, depth + 1);
            }
        }
        Item::Enum(enumeration) => {
            line(
                out,
                depth,
                "Item::Enum",
                &[
                    format!("name {}", hex(&enumeration.name)),
                    format!("public {}", enumeration.public),
                ],
                enumeration.span,
            );
            for case in &enumeration.cases {
                line(
                    out,
                    depth + 1,
                    "Case",
                    &[format!("name {}", hex(&case.name))],
                    case.span,
                );
                for field in &case.fields {
                    line(
                        out,
                        depth + 2,
                        "Field",
                        &[
                            format!("name {}", hex(&field.name)),
                            format!("type {}", hex(&written_type(&field.annotation))),
                        ],
                        field.name_span,
                    );
                }
            }
        }
        Item::Struct(structure) => {
            line(
                out,
                depth,
                "Item::Struct",
                &[
                    format!("name {}", hex(&structure.name)),
                    format!("public {}", structure.public),
                ],
                with_attributes(structure.span, &structure.attributes),
            );
            for attribute in &structure.attributes {
                write_attribute(out, attribute, depth + 1);
            }
            for field in &structure.fields {
                line(
                    out,
                    depth + 1,
                    "Field",
                    &[
                        format!("name {}", hex(&field.name)),
                        format!("type {}", hex(&written_type(&field.annotation))),
                    ],
                    field.name_span,
                );
            }
        }
        Item::Extension(extension) => {
            let mut facts = vec![
                format!("type {}", hex(&extension.type_name)),
                format!("public {}", extension.public),
                format!("module {}", hex(&extension.module)),
            ];
            if let Some((name, _)) = &extension.trait_name {
                facts.push(format!("trait {}", hex(name)));
            }
            if !extension.trait_args.is_empty() {
                let written: Vec<String> = extension.trait_args.iter().map(written_type).collect();
                facts.push(format!("trait_args {}", hex_list(&written)));
            }
            line(out, depth, "Item::Extension", &facts, extension.span);
            for method in &extension.methods {
                write_item(out, &Item::Fn(method.clone()), depth + 1);
            }
        }
        Item::Trait(trait_declaration) => {
            let mut facts = vec![
                format!("name {}", hex(&trait_declaration.name)),
                format!("public {}", trait_declaration.public),
                format!("sealed {}", trait_declaration.sealed),
            ];
            if !trait_declaration.type_params.is_empty() {
                let names: Vec<&str> = trait_declaration
                    .type_params
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect();
                facts.push(format!("types {}", hex_list_str(&names)));
            }
            line(out, depth, "Item::Trait", &facts, trait_declaration.span);
            for method in &trait_declaration.methods {
                line(
                    out,
                    depth + 1,
                    "Method",
                    &[format!("name {}", hex(&method.name))],
                    method.span,
                );
                for param in &method.params {
                    let mut facts = vec![format!("name {}", hex(&param.name))];
                    match &param.annotation {
                        Some(annotation) => {
                            facts.push(format!("type {}", written_type(annotation)))
                        }
                        None => facts.push("type none".to_string()),
                    }
                    line(out, depth + 2, "Param", &facts, param.span);
                }
                // A method's declared result, written the way a function's is: a signature that
                // states none says `none` rather than saying nothing, so a reader of the form cannot
                // mistake an absent line for a unit one.
                match &method.return_type {
                    Some(result) => line(
                        out,
                        depth + 2,
                        "Result",
                        &[format!("type {}", hex(&written_type(result)))],
                        result.span,
                    ),
                    None => line(
                        out,
                        depth + 2,
                        "Result",
                        &["type none".to_string()],
                        method.name_span,
                    ),
                }
            }
        }
        Item::Macro(macro_declaration) => {
            let names: Vec<&str> = macro_declaration
                .params
                .iter()
                .map(|(name, _)| name.as_str())
                .collect();
            line(
                out,
                depth,
                "Item::Macro",
                &[
                    format!("name {}", hex(&macro_declaration.name)),
                    format!("params {}", hex_list_str(&names)),
                ],
                macro_declaration.span,
            );
            write_expr(out, &macro_declaration.body, depth + 1);
        }
        Item::Stmt(statement) => write_stmt(out, statement, depth),
    }
}

fn write_bind(kind: BindKind) -> &'static str {
    match kind {
        BindKind::Let => "let",
        BindKind::Var => "var",
        BindKind::Const => "const",
    }
}

fn write_stmt(out: &mut String, statement: &Stmt, depth: usize) {
    match statement {
        Stmt::Let {
            kind,
            name,
            annotation,
            value,
            span,
            ..
        } => {
            let mut facts = vec![
                format!("kind {}", write_bind(*kind)),
                format!("name {}", hex(name)),
            ];
            match annotation {
                Some(annotation) => facts.push(format!("type {}", hex(&written_type(annotation)))),
                None => facts.push("type none".to_string()),
            }
            line(out, depth, "Stmt::Let", &facts, *span);
            write_expr(out, value, depth + 1);
        }
        Stmt::Assign {
            name, value, span, ..
        } => {
            line(out, depth, "Stmt::Assign", &[format!("name {name}")], *span);
            write_expr(out, value, depth + 1);
        }
        Stmt::Expr(expression) => {
            line(out, depth, "Stmt::Expr", &[], expression.span());
            write_expr(out, expression, depth + 1);
        }
        Stmt::If {
            cond,
            then_branch,
            else_branch,
            span,
        } => {
            line(out, depth, "Stmt::If", &[], *span);
            write_expr(out, cond, depth + 1);
            line(out, depth + 1, "Then", &[], *span);
            for statement in then_branch {
                write_stmt(out, statement, depth + 2);
            }
            if let Some(branch) = else_branch {
                match branch {
                    ElseBranch::Block(statements) => {
                        line(out, depth + 1, "Else", &[], *span);
                        for statement in statements {
                            write_stmt(out, statement, depth + 2);
                        }
                    }
                    ElseBranch::If(nested) => {
                        line(out, depth + 1, "Else", &[], *span);
                        write_stmt(out, nested, depth + 2);
                    }
                }
            }
        }
        Stmt::While { cond, body, span } => {
            line(out, depth, "Stmt::While", &[], *span);
            write_expr(out, cond, depth + 1);
            for statement in body {
                write_stmt(out, statement, depth + 1);
            }
        }
        Stmt::Return { value, span } => {
            line(out, depth, "Stmt::Return", &[], *span);
            if let Some(value) = value {
                write_expr(out, value, depth + 1);
            }
        }
        Stmt::For {
            item,
            iterable,
            body,
            span,
            ..
        } => {
            line(out, depth, "Stmt::For", &[format!("item {item}")], *span);
            write_expr(out, iterable, depth + 1);
            for statement in body {
                write_stmt(out, statement, depth + 1);
            }
        }
        Stmt::Loop { body, span } => {
            line(out, depth, "Stmt::Loop", &[], *span);
            for statement in body {
                write_stmt(out, statement, depth + 1);
            }
        }
        Stmt::Guard {
            condition,
            otherwise,
            span,
        } => {
            line(out, depth, "Stmt::Guard", &[], *span);
            write_expr(out, condition, depth + 1);
            for statement in otherwise {
                write_stmt(out, statement, depth + 1);
            }
        }
        Stmt::Defer { body, span } => {
            line(out, depth, "Stmt::Defer", &[], *span);
            for statement in body {
                write_stmt(out, statement, depth + 1);
            }
        }
        Stmt::Break(span) => line(out, depth, "Stmt::Break", &[], *span),
        Stmt::Continue(span) => line(out, depth, "Stmt::Continue", &[], *span),
        Stmt::Match { value, arms, span } => {
            line(out, depth, "Stmt::Match", &[], *span);
            write_expr(out, value, depth + 1);
            for arm in arms {
                line(out, depth + 1, "Arm", &[], arm.span);
                write_pattern(out, &arm.pattern, depth + 2);
                if let Some(guard) = &arm.guard {
                    line(out, depth + 2, "Guard", &[], guard.span());
                    write_expr(out, guard, depth + 3);
                }
                for statement in &arm.body {
                    write_stmt(out, statement, depth + 2);
                }
            }
        }
        Stmt::Block { stmts, span } => {
            line(out, depth, "Stmt::Block", &[], *span);
            for statement in stmts {
                write_stmt(out, statement, depth + 1);
            }
        }
    }
}

fn write_pattern(out: &mut String, pattern: &Pattern, depth: usize) {
    match pattern {
        Pattern::Case {
            name,
            bindings,
            span,
            ..
        } => {
            let written: Vec<String> = bindings
                .iter()
                .map(|binding| match binding {
                    Some(name) => name.clone(),
                    None => "_".to_string(),
                })
                .collect();
            line(
                out,
                depth,
                "Pattern::Case",
                &[
                    format!("name {}", hex(name)),
                    format!("bindings {}", written.join(",")),
                ],
                *span,
            );
        }
        Pattern::Binding { name, span } => {
            line(
                out,
                depth,
                "Pattern::Binding",
                &[format!("name {name}")],
                *span,
            );
        }
        Pattern::Wildcard(span) => line(out, depth, "Pattern::Wildcard", &[], *span),
    }
}

fn write_arg(out: &mut String, arg: &Arg, depth: usize) {
    match &arg.name {
        Some(name) => line(
            out,
            depth,
            "Arg",
            &[format!("name {name}")],
            arg.value.span(),
        ),
        None => line(out, depth, "Arg", &[], arg.value.span()),
    }
    write_expr(out, &arg.value, depth + 1);
}

fn write_expr(out: &mut String, expression: &Expr, depth: usize) {
    match expression {
        Expr::Int(value, span) => line(out, depth, "Expr::Int", &[value.to_string()], *span),
        Expr::IntTyped {
            value,
            type_name,
            span,
        } => line(
            out,
            depth,
            "Expr::IntTyped",
            &[value.to_string(), type_name.to_string()],
            *span,
        ),
        Expr::FloatTyped {
            value,
            type_name,
            span,
        } => line(
            out,
            depth,
            "Expr::FloatTyped",
            &[written_float(*value), type_name.to_string()],
            *span,
        ),
        Expr::Float(value, span) => {
            line(out, depth, "Expr::Float", &[written_float(*value)], *span)
        }
        Expr::Str(text, span) => line(out, depth, "Expr::Str", &[hex(text)], *span),
        Expr::Bool(value, span) => line(out, depth, "Expr::Bool", &[value.to_string()], *span),
        Expr::None(span) => line(out, depth, "Expr::None", &[], *span),
        Expr::List(values, span) => {
            line(out, depth, "Expr::List", &[], *span);
            for value in values {
                write_expr(out, value, depth + 1);
            }
        }
        Expr::Map(entries, span) => {
            line(out, depth, "Expr::Map", &[], *span);
            for (key, value) in entries {
                line(out, depth + 1, "Entry", &[], *span);
                write_expr(out, key, depth + 2);
                write_expr(out, value, depth + 2);
            }
        }
        Expr::Tuple(values, span) => {
            line(out, depth, "Expr::Tuple", &[], *span);
            for value in values {
                write_expr(out, value, depth + 1);
            }
        }
        Expr::Index { value, index, span } => {
            line(out, depth, "Expr::Index", &[], *span);
            write_expr(out, value, depth + 1);
            write_expr(out, index, depth + 1);
        }
        Expr::Element {
            value,
            index,
            index_span,
            span,
        } => {
            line(out, depth, "Expr::Element", &[index.to_string()], *span);
            line(out, depth + 1, "Position", &[], *index_span);
            write_expr(out, value, depth + 1);
        }
        Expr::Field {
            value, name, span, ..
        } => {
            line(out, depth, "Expr::Field", &[format!("name {name}")], *span);
            write_expr(out, value, depth + 1);
        }
        Expr::Cast {
            value,
            fallible,
            target,
            span,
        } => {
            line(
                out,
                depth,
                "Expr::Cast",
                &[
                    format!("fallible {fallible}"),
                    format!("target {}", hex(&written_type(target))),
                ],
                *span,
            );
            write_expr(out, value, depth + 1);
        }
        Expr::Fallback {
            value,
            fallback,
            span,
        } => {
            line(out, depth, "Expr::Fallback", &[], *span);
            write_expr(out, value, depth + 1);
            write_expr(out, fallback, depth + 1);
        }
        Expr::Var { name, span } => line(
            out,
            depth,
            "Expr::Var",
            &[format!("name {}", hex(name))],
            *span,
        ),
        Expr::MacroParam { name, span } => line(
            out,
            depth,
            "Expr::MacroParam",
            &[format!("name {}", hex(name))],
            *span,
        ),
        Expr::MacroCall {
            name, args, span, ..
        } => {
            line(
                out,
                depth,
                "Expr::MacroCall",
                &[format!("name {name}")],
                *span,
            );
            for arg in args {
                write_expr(out, arg, depth + 1);
            }
        }
        Expr::Try { value, span } => {
            line(out, depth, "Expr::Try", &[], *span);
            write_expr(out, value, depth + 1);
        }
        Expr::Borrow {
            mutable,
            value,
            span,
        } => {
            line(
                out,
                depth,
                "Expr::Borrow",
                &[format!("mutable {mutable}")],
                *span,
            );
            write_expr(out, value, depth + 1);
        }
        Expr::Unary { op, operand, span } => {
            line(
                out,
                depth,
                "Expr::Unary",
                &[written_unop(*op).to_string()],
                *span,
            );
            write_expr(out, operand, depth + 1);
        }
        Expr::Binary { op, lhs, rhs, span } => {
            line(
                out,
                depth,
                "Expr::Binary",
                &[written_binop(*op).to_string()],
                *span,
            );
            write_expr(out, lhs, depth + 1);
            write_expr(out, rhs, depth + 1);
        }
        Expr::Call {
            callee, args, span, ..
        } => {
            line(
                out,
                depth,
                "Expr::Call",
                &[format!("callee {}", hex(callee))],
                *span,
            );
            for arg in args {
                write_arg(out, arg, depth + 1);
            }
        }
        Expr::Lambda(lambda) => {
            line(out, depth, "Expr::Lambda", &[], lambda.span);
            for param in &lambda.params {
                let mut facts = vec![format!("name {}", hex(&param.name))];
                match &param.annotation {
                    Some(annotation) => {
                        facts.push(format!("type {}", hex(&written_type(annotation))))
                    }
                    None => facts.push("type none".to_string()),
                }
                line(out, depth + 1, "Param", &facts, param.span);
            }
            match &lambda.return_type {
                Some(result) => line(
                    out,
                    depth + 1,
                    "Result",
                    &[format!("type {}", hex(&written_type(result)))],
                    result.span,
                ),
                None => line(
                    out,
                    depth + 1,
                    "Result",
                    &["type none".to_string()],
                    lambda.span,
                ),
            }
            for statement in &lambda.body {
                write_stmt(out, statement, depth + 1);
            }
        }
        Expr::CallValue { callee, args, span } => {
            line(out, depth, "Expr::CallValue", &[], *span);
            write_expr(out, callee, depth + 1);
            for arg in args {
                write_arg(out, arg, depth + 1);
            }
        }
    }
}

/// A float in the shortest form that reads back as the same value, which is the rule the token form
/// uses for the same reason: two spellings of one number would be a difference with no meaning.
fn written_float(value: f64) -> String {
    let mut text = format!("{value}");
    if !text.contains('.') && !text.contains('e') && !text.contains("inf") && !text.contains("NaN")
    {
        text.push_str(".0");
    }
    text
}

fn written_unop(op: UnOp) -> &'static str {
    match op {
        UnOp::Neg => "-",
        UnOp::Not => "!",
    }
}

fn written_binop(op: crate::ast::BinOp) -> &'static str {
    op.symbol()
}

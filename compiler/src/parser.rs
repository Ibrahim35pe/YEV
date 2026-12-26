//! The parser: turns tokens into an abstract syntax tree.
//!
//! YEV's grammar is LL(1) and parsed by hand with a recursive-descent parser.
//! Binary operators are handled by one function per precedence level, from the
//! loosest (`||`) to the tightest (`*`, `/`, `%`).

use std::mem::discriminant;

use crate::ast::{
    Arg, Attribute, AttributeArgument, BinOp, BindKind, CaseDecl, ElseBranch, EnumDecl, Expr,
    ExtensionDecl, FieldDecl, FnDecl, ImportDecl, Item, Lambda, MacroDecl, MatchArm, MethodSig,
    Param, Pattern, Program, Stmt, StructDecl, TraitDecl, TypeSyntax, UnOp, WhereClause,
};
use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;
use crate::token::{Token, TokenKind};

/// Parse a token stream into a program.
///
/// The stream must end with [`TokenKind::Eof`], which [`crate::lexer::tokenize`]
/// guarantees.
pub fn parse(tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    Parser { tokens, pos: 0 }.program()
}

/// Mark a declaration `pub`, which is what another module may reach (part 05 §5.6).
fn mark_public(item: Item, span: Option<Span>) -> Result<Item, Diagnostic> {
    let Some(span) = span else { return Ok(item) };
    Ok(match item {
        Item::Fn(mut declaration) => {
            declaration.public = true;
            Item::Fn(declaration)
        }
        Item::Enum(mut declaration) => {
            declaration.public = true;
            Item::Enum(declaration)
        }
        Item::Struct(mut declaration) => {
            declaration.public = true;
            Item::Struct(declaration)
        }
        Item::Extension(mut declaration) => {
            declaration.public = true;
            Item::Extension(declaration)
        }
        Item::Trait(mut declaration) => {
            declaration.public = true;
            Item::Trait(declaration)
        }
        _other => {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2021",
                "`pub` is written before a declaration, and this is not one".to_string(),
                span,
            ))
        }
    })
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn program(mut self) -> Result<Program, Diagnostic> {
        let mut items = Vec::new();
        while !self.check(&TokenKind::Eof) {
            // `@name` and `@name("text")` are attributes: they are read here and carried on
            // the declaration they precede, which is where the checker gives them a meaning
            // (part 14 §14.1).
            let attributes = self.attributes()?;
            // `inline`, `noinline` and `tailrec` are optimisation hints written before a
            // `fn`: the compiler accepts them and the program's meaning is the same
            // with them and without them (part 08 §8.4).
            let mut hints = Vec::new();
            let mut first_hint: Option<Span> = None;
            while let TokenKind::Ident(name) = &self.peek().kind {
                if !matches!(name.as_str(), "inline" | "noinline" | "tailrec") {
                    break;
                }
                let hint = name.clone();
                let span = self.peek().span;
                self.advance();
                first_hint.get_or_insert(span);
                // The same hint written twice says what it said once.
                if !hints.contains(&hint) {
                    hints.push(hint.clone());
                }
            }
            if let Some(span) = first_hint {
                if !self.check(&TokenKind::Fn) {
                    return Err(Diagnostic::new(
                        Phase::Parse,
                        "YEV2014",
                        "a hint such as `inline` is written before a `fn` declaration".to_string(),
                        span,
                    ));
                }
            }
            // `import`: what this module takes from another (part 05 §5.6).
            if self.check(&TokenKind::Import) {
                // An import is not a declaration an attribute applies to, and one written
                // before it is refused here rather than read and dropped (part 14 §14.1).
                self.no_attributes(&attributes)?;
                items.push(Item::Import(self.import_decl()?));
                continue;
            }
            // `pub` before a declaration: the one thing another module may reach.
            let mut public_span = None;
            if self.check(&TokenKind::Pub) {
                public_span = Some(self.peek().span);
                self.advance();
            }
            // `sealed` before a `trait`: it may be implemented only in the module that
            // declares it (part 09 YEV-OBJ-14).
            let mut sealed_span = None;
            if self.check(&TokenKind::Sealed) {
                sealed_span = Some(self.peek().span);
                self.advance();
                if self.check(&TokenKind::Sealed) {
                    return Err(Diagnostic::new(
                        Phase::Parse,
                        "YEV2046",
                        "`sealed` is written before a `trait`, and this is not one".to_string(),
                        self.peek().span,
                    ));
                }
            }
            let asynchronous = self.eat(&TokenKind::Async);
            let declaration = if self.check(&TokenKind::Fn) {
                let mut declaration = self.fn_decl()?;
                declaration.hints = hints;
                declaration.asynchronous = asynchronous.is_some();
                declaration.attributes = attributes;
                Item::Fn(declaration)
            } else if self.check(&TokenKind::Macro) {
                Item::Macro(self.macro_decl()?)
            } else if self.check(&TokenKind::Enum) {
                self.no_attributes(&attributes)?;
                Item::Enum(self.enum_decl()?)
            } else if self.check(&TokenKind::Struct) || self.check(&TokenKind::Record) {
                let mut declaration = self.struct_decl()?;
                declaration.attributes = attributes;
                Item::Struct(declaration)
            } else if self.check(&TokenKind::Extension) {
                // An extension carries no attribute in this subset, so one written before it is
                // refused with the code every misplaced attribute gets (part 14 §14.1).
                self.no_attributes(&attributes)?;
                Item::Extension(self.extension_decl()?)
            } else if self.check(&TokenKind::Trait) {
                self.no_attributes(&attributes)?;
                let mut declaration = self.trait_decl()?;
                declaration.sealed = sealed_span.is_some();
                Item::Trait(declaration)
            } else if let Some(public) = public_span {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2021",
                    "`pub` is written before a declaration, and this is not one".to_string(),
                    public,
                ));
            } else if self.eat(&TokenKind::Semi).is_some() {
                // A stray `;` at the top level is harmless.
                continue;
            } else {
                // A statement is not a declaration an attribute applies to, and the attribute
                // is refused here rather than parsed and dropped (part 14 §14.1).
                self.no_attributes(&attributes)?;
                Item::Stmt(self.statement()?)
            };
            if let (Some(span), false) = (sealed_span, matches!(declaration, Item::Trait(_))) {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2046",
                    "`sealed` is written before a `trait`, and this is not one".to_string(),
                    span,
                ));
            }
            items.push(mark_public(declaration, public_span)?);
        }
        Ok(Program { items })
    }

    // ----------------------------------------------------------------- items

    /// `import a.b;`, `import a.b.{X, Y};` or `import a.b as C;` (part 05 §5.6).
    /// `macro name($a, $b) { <expression> }`: a rewrite the compiler applies before it checks
    /// the program (part 14 §14.2).
    fn macro_decl(&mut self) -> Result<MacroDecl, Diagnostic> {
        let keyword = self.expect(&TokenKind::Macro, "`macro`")?;
        let (name, name_span) = self.identifier("a name after `macro`")?;
        self.expect(&TokenKind::LParen, "`(` after the macro's name")?;
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let token = self.peek().clone();
                let TokenKind::MacroParam(param) = token.kind else {
                    return Err(Diagnostic::new(
                        Phase::Parse,
                        "YEV2044",
                        "a macro's parameter is written `$name`, and here the name has no `$`"
                            .to_string(),
                        token.span,
                    ));
                };
                self.advance();
                params.push((param, token.span));
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "`)` to close the macro's parameters")?;
        self.expect(&TokenKind::LBrace, "`{` before the macro's body")?;
        let body = self.expression()?;
        let close = self.expect(&TokenKind::RBrace, "`}` to close the macro's body")?;
        Ok(MacroDecl {
            name,
            name_span,
            params,
            body,
            span: keyword.span.merge(close.span),
        })
    }

    fn import_decl(&mut self) -> Result<ImportDecl, Diagnostic> {
        let keyword = self.advance();
        let (first, _) = self.identifier("a module name after `import`")?;
        let mut module = first;
        let mut names = Vec::new();
        let mut alias = None;
        loop {
            if self.check(&TokenKind::Dot) {
                self.advance();
                if self.check(&TokenKind::LBrace) {
                    self.advance();
                    while !self.check(&TokenKind::RBrace) {
                        let (name, _) = self.identifier("a name to import")?;
                        names.push(name);
                        if self.eat(&TokenKind::Comma).is_none() {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBrace, "`}` to close the names")?;
                    break;
                }
                let (part, _) = self.identifier("a module name")?;
                module.push('.');
                module.push_str(&part);
                continue;
            }
            if self.check(&TokenKind::As) {
                self.advance();
                let (known, _) = self.identifier("the name the module is known by")?;
                alias = Some(known);
            }
            break;
        }
        let semi = self.expect(&TokenKind::Semi, "`;` after the import")?;
        Ok(ImportDecl {
            module,
            names,
            alias,
            span: keyword.span.merge(semi.span),
        })
    }

    /// `<A, B>`, the type arguments a trait is written with, or none.
    fn type_arguments(&mut self) -> Result<Vec<TypeSyntax>, Diagnostic> {
        let mut args = Vec::new();
        if self.check(&TokenKind::Lt) {
            self.advance();
            loop {
                args.push(self.type_syntax()?);
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
            self.expect(&TokenKind::Gt, "`>` to close the type arguments")?;
        }
        Ok(args)
    }

    /// `<T, U>`, the type parameters a declaration introduces, or none.
    fn type_parameter_list(&mut self) -> Result<Vec<(String, Span)>, Diagnostic> {
        let mut type_params = Vec::new();
        if self.check(&TokenKind::Lt) {
            self.advance();
            loop {
                let (parameter, span) = self.identifier("a type parameter name")?;
                type_params.push((parameter, span));
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
            self.expect(&TokenKind::Gt, "`>` to close the type parameters")?;
        }
        Ok(type_params)
    }

    fn fn_decl(&mut self) -> Result<FnDecl, Diagnostic> {
        let keyword = self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.identifier("a name after `fn`")?;
        let type_params = self.type_parameter_list()?;
        self.expect(&TokenKind::LParen, "`(` after the function name")?;
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let (param_name, span) = self.identifier("a parameter name")?;
                self.expect(&TokenKind::Colon, "`:` and the parameter's type")?;
                let annotation = Some(self.type_syntax()?);
                params.push(Param {
                    name: param_name,
                    span,
                    annotation,
                });
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "`)` to close the parameter list")?;
        let return_type = if self.eat(&TokenKind::Arrow).is_some() {
            Some(self.type_syntax()?)
        } else {
            None
        };
        // `where T: Show, U: Show`: one clause per parameter, written after the
        // result and before the body (part 07 §7.4 YEV-TYPE-18).
        let mut where_clauses = Vec::new();
        if self.eat(&TokenKind::Where).is_some() {
            loop {
                let (parameter, parameter_span) =
                    self.identifier("a type parameter name after `where`")?;
                self.expect(
                    &TokenKind::Colon,
                    "`:` and the trait the parameter is constrained to",
                )?;
                let (trait_name, trait_span) = self.identifier("a trait name")?;
                let trait_args = self.type_arguments()?;
                where_clauses.push(WhereClause {
                    parameter,
                    parameter_span,
                    trait_name,
                    trait_span,
                    trait_args,
                });
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        // `requires <condition>` and `ensures <condition>`, written after the signature
        // and before the body, one clause per `;` (part 12 §12.8). They are contextual
        // words rather than reserved ones: a name may still be called `requires`.
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        loop {
            let clause = match &self.peek().kind {
                TokenKind::Ident(name) if name == "requires" => &mut requires,
                TokenKind::Ident(name) if name == "ensures" => &mut ensures,
                _ => break,
            };
            self.advance();
            let condition = self.expression()?;
            clause.push(condition);
            self.expect(&TokenKind::Semi, "`;` after the clause")?;
        }
        let (body, body_span) = self.block()?;
        Ok(FnDecl {
            attributes: Vec::new(),
            public: false,
            asynchronous: false,
            name,
            name_span,
            type_params,
            hints: Vec::new(),
            where_clauses,
            params,
            return_type,
            requires,
            ensures,
            body,
            span: keyword.span.merge(body_span),
        })
    }

    /// The attributes written before a declaration: `@name` or `@name("text")`, one per `@`
    /// (part 14 §14.1).
    fn attributes(&mut self) -> Result<Vec<Attribute>, Diagnostic> {
        let mut attributes = Vec::new();
        while let TokenKind::At = self.peek().kind {
            let at = self.advance();
            let (name, name_span) = self.identifier("an attribute name")?;
            let mut argument = None;
            let mut span = at.span.merge(name_span);
            if self.eat(&TokenKind::LParen).is_some() {
                let token = self.peek();
                // An attribute carries a text or a name between its parentheses, and which
                // one is the registry's business rather than the parser's (part 14 §14.1).
                let (value, value_span) = match &token.kind {
                    TokenKind::Str(text) => (AttributeArgument::Text(text.clone()), token.span),
                    TokenKind::Ident(name) => (AttributeArgument::Name(name.clone()), token.span),
                    _ => {
                        return Err(Diagnostic::new(
                            Phase::Parse,
                            "YEV2049",
                            "an attribute's argument is a text between double quotes or a name"
                                .to_string(),
                            token.span,
                        ));
                    }
                };
                self.advance();
                let close = self.expect(&TokenKind::RParen, "`)` to close the attribute")?;
                argument = Some(value);
                span = span.merge(value_span).merge(close.span);
            }
            attributes.push(Attribute {
                name,
                argument,
                span,
            });
        }
        Ok(attributes)
    }

    /// An attribute is written before a function or a type, and nowhere else: a declaration
    /// that carries none says so rather than dropping what was written (part 14 §14.1).
    fn no_attributes(&self, attributes: &[Attribute]) -> Result<(), Diagnostic> {
        match attributes.first() {
            Some(attribute) => Err(Diagnostic::new(
                Phase::Parse,
                "YEV2048",
                "an attribute is written before a function or a type declaration that reads it, and this one is written where nothing reads it".to_string(),
                attribute.span,
            )),
            None => Ok(()),
        }
    }

    /// `enum Name { Case(field: T), Other }`
    fn enum_decl(&mut self) -> Result<EnumDecl, Diagnostic> {
        let keyword = self.advance();
        let (name, name_span) = self.identifier("a name after `enum`")?;
        self.expect(&TokenKind::LBrace, "`{` after the enum's name")?;
        let mut cases = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            let (case_name, case_span) = self.identifier("a case name")?;
            let mut fields = Vec::new();
            let mut case_end = case_span;
            if self.eat(&TokenKind::LParen).is_some() {
                if !self.check(&TokenKind::RParen) {
                    loop {
                        fields.push(self.field_decl()?);
                        if self.eat(&TokenKind::Comma).is_none() {
                            break;
                        }
                    }
                }
                case_end = self
                    .expect(&TokenKind::RParen, "`)` to close the case's fields")?
                    .span;
            }
            cases.push(CaseDecl {
                name: case_name,
                name_span: case_span,
                fields,
                span: case_span.merge(case_end),
            });
            if self.eat(&TokenKind::Comma).is_none() {
                break;
            }
        }
        let close = self.expect(&TokenKind::RBrace, "`}` to close the enum")?;
        Ok(EnumDecl {
            public: false,
            name,
            name_span,
            cases,
            span: keyword.span.merge(close.span),
        })
    }

    /// `struct Name { field: T }`, and the same shape for `record`.
    fn struct_decl(&mut self) -> Result<StructDecl, Diagnostic> {
        let keyword = self.advance();
        let (name, name_span) = self.identifier("a name after `struct`")?;
        self.expect(&TokenKind::LBrace, "`{` after the type's name")?;
        let mut fields = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            fields.push(self.field_decl()?);
            if self.eat(&TokenKind::Comma).is_none() {
                break;
            }
        }
        let close = self.expect(&TokenKind::RBrace, "`}` to close the declaration")?;
        Ok(StructDecl {
            attributes: Vec::new(),
            public: false,
            name,
            name_span,
            fields,
            span: keyword.span.merge(close.span),
        })
    }

    /// `name: Type`
    fn field_decl(&mut self) -> Result<FieldDecl, Diagnostic> {
        // A field carries no attribute in this subset, and one written there is refused with the
        // same code an attribute anywhere else without a declaration is (part 14 §14.1).
        let attributes = self.attributes()?;
        self.no_attributes(&attributes)?;
        let (name, name_span) = self.identifier("a field name")?;
        self.expect(&TokenKind::Colon, "`:` and the field's type")?;
        let annotation = self.type_syntax()?;
        Ok(FieldDecl {
            name,
            name_span,
            annotation,
        })
    }

    // ------------------------------------------------------------ statements

    /// `trait Name { fn method(receiver: Self, ...) -> T; }`: the methods a type may
    /// implement (part 09 §9.1, YEV-OBJ-09).
    fn trait_decl(&mut self) -> Result<TraitDecl, Diagnostic> {
        let keyword = self.expect(&TokenKind::Trait, "`trait`")?;
        let (name, name_span) = self.identifier("a name after `trait`")?;
        let type_params = self.type_parameter_list()?;
        self.expect(&TokenKind::LBrace, "`{` to open the trait")?;
        let mut methods = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
            let method_keyword = self.expect(&TokenKind::Fn, "`fn` in the trait")?;
            let (method_name, method_span) = self.identifier("a method name")?;
            self.expect(&TokenKind::LParen, "`(` after the method name")?;
            let mut params = Vec::new();
            if !self.check(&TokenKind::RParen) {
                loop {
                    let (param_name, span) = self.identifier("a parameter name")?;
                    self.expect(&TokenKind::Colon, "`:` and the parameter's type")?;
                    let annotation = Some(self.type_syntax()?);
                    params.push(Param {
                        name: param_name,
                        span,
                        annotation,
                    });
                    if self.eat(&TokenKind::Comma).is_none() {
                        break;
                    }
                }
            }
            self.expect(&TokenKind::RParen, "`)` to close the parameter list")?;
            let return_type = if self.eat(&TokenKind::Arrow).is_some() {
                Some(self.type_syntax()?)
            } else {
                None
            };
            let semi = self.expect(&TokenKind::Semi, "`;` after a method signature")?;
            methods.push(MethodSig {
                name: method_name,
                name_span: method_span,
                params,
                return_type,
                span: method_keyword.span.merge(semi.span),
            });
        }
        let close = self.expect(&TokenKind::RBrace, "`}` to close the trait")?;
        Ok(TraitDecl {
            public: false,
            sealed: false,
            name,
            name_span,
            type_params,
            methods,
            span: keyword.span.merge(close.span),
        })
    }

    /// `extension Type { fn name(receiver: Type, ...) -> T { ... } }`: methods on a
    /// type (part 09 §9.1, YEV-OBJ-11).
    fn extension_decl(&mut self) -> Result<ExtensionDecl, Diagnostic> {
        let keyword = self.expect(&TokenKind::Extension, "`extension`")?;
        let token = self.peek().clone();
        let (type_name, type_span) = match token.kind {
            TokenKind::Ident(name) => {
                self.advance();
                (name, token.span)
            }
            _ => {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2010",
                    "an `extension` names the type it adds methods to, such as `extension Int64`"
                        .to_string(),
                    token.span,
                ));
            }
        };
        let trait_name = if self.eat(&TokenKind::Colon).is_some() {
            let token = self.peek().clone();
            match token.kind {
                TokenKind::Ident(name) => {
                    self.advance();
                    Some((name, token.span))
                }
                _ => {
                    return Err(Diagnostic::new(
                        Phase::Parse,
                        "YEV2013",
                        "an `extension Type: Trait` names the trait it implements".to_string(),
                        token.span,
                    ));
                }
            }
        } else {
            None
        };
        let trait_args = if trait_name.is_some() {
            self.type_arguments()?
        } else {
            Vec::new()
        };
        self.expect(&TokenKind::LBrace, "`{` to open the extension")?;
        let mut methods = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
            if !self.check(&TokenKind::Fn) {
                let token = self.peek().clone();
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2012",
                    "an `extension` holds `fn` declarations, and this is something else"
                        .to_string(),
                    token.span,
                ));
            }
            methods.push(self.fn_decl()?);
        }
        let close = self.expect(&TokenKind::RBrace, "`}` to close the extension")?;
        Ok(ExtensionDecl {
            public: false,
            type_name,
            type_span,
            trait_name,
            trait_args,
            methods,
            module: String::new(),
            span: keyword.span.merge(close.span),
        })
    }

    fn statement(&mut self) -> Result<Stmt, Diagnostic> {
        // A statement is not a declaration an attribute applies to, wherever the statement is
        // written, so an attribute before one is refused here with the code every misplaced
        // attribute gets (part 14 §14.1).
        let attributes = self.attributes()?;
        self.no_attributes(&attributes)?;
        match self.peek().kind {
            TokenKind::Let => self.let_stmt(BindKind::Let),
            TokenKind::Var => self.let_stmt(BindKind::Var),
            TokenKind::Const => self.let_stmt(BindKind::Const),
            TokenKind::If => self.if_stmt(),
            TokenKind::Guard => self.guard_stmt(),
            TokenKind::Defer => self.defer_stmt(),
            TokenKind::While => self.while_stmt(),
            TokenKind::Return => self.return_stmt(),
            TokenKind::For => self.for_stmt(),
            TokenKind::Loop => self.loop_stmt(),
            TokenKind::Break => {
                let keyword = self.advance();
                let end = self.expect(&TokenKind::Semi, "`;` after `break`")?;
                Ok(Stmt::Break(keyword.span.merge(end.span)))
            }
            TokenKind::Continue => {
                let keyword = self.advance();
                let end = self.expect(&TokenKind::Semi, "`;` after `continue`")?;
                Ok(Stmt::Continue(keyword.span.merge(end.span)))
            }
            TokenKind::Match => self.match_stmt(),
            TokenKind::LBrace => {
                let (stmts, span) = self.block()?;
                Ok(Stmt::Block { stmts, span })
            }
            _ => self.expr_stmt(),
        }
    }

    fn let_stmt(&mut self, kind: BindKind) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        let word = match kind {
            BindKind::Let => "let",
            BindKind::Var => "var",
            BindKind::Const => "const",
        };
        let (name, name_span) = self.identifier(&format!("a variable name after `{word}`"))?;
        let annotation = if self.eat(&TokenKind::Colon).is_some() {
            Some(self.type_syntax()?)
        } else {
            None
        };
        self.expect(
            &TokenKind::Assign,
            "`=` and a value after the variable name",
        )?;
        let value = self.expression()?;
        let end = self.expect(
            &TokenKind::Semi,
            &format!("`;` at the end of the `{word}` statement"),
        )?;
        Ok(Stmt::Let {
            kind,
            name,
            name_span,
            annotation,
            value,
            span: keyword.span.merge(end.span),
        })
    }

    /// `for (item in iterable) { .. }`
    fn for_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        self.expect(&TokenKind::LParen, "`(` after `for`")?;
        let (item, item_span) = self.identifier("a name after `for (`")?;
        self.expect(&TokenKind::In, "`in` after the loop's name")?;
        let iterable = self.expression()?;
        self.expect(&TokenKind::RParen, "`)` to close the `for` header")?;
        let (body, body_span) = self.block()?;
        Ok(Stmt::For {
            item,
            item_span,
            iterable,
            body,
            span: keyword.span.merge(body_span),
        })
    }

    /// `loop { .. }`
    fn loop_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        let (body, body_span) = self.block()?;
        Ok(Stmt::Loop {
            body,
            span: keyword.span.merge(body_span),
        })
    }

    /// `match value { when Pattern { .. } }`
    fn match_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        let value = self.expression()?;
        self.expect(&TokenKind::LBrace, "`{` after the matched value")?;
        let mut arms = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            if self.check(&TokenKind::Eof) {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2002",
                    "this block is never closed: `{` has no matching `}`",
                    keyword.span,
                ));
            }
            let start = self.expect(&TokenKind::When, "`when` to open a match arm")?;
            let pattern = self.pattern()?;
            let guard = if self.eat(&TokenKind::If).is_some() {
                self.expect(&TokenKind::LParen, "`(` after `if`")?;
                let guard = self.expression()?;
                self.expect(&TokenKind::RParen, "`)` to close the guard")?;
                Some(guard)
            } else {
                None
            };
            let (body, body_span) = self.block()?;
            arms.push(MatchArm {
                span: start.span.merge(body_span),
                pattern,
                guard,
                body,
            });
        }
        let close = self.expect(&TokenKind::RBrace, "`}` to close the `match`")?;
        Ok(Stmt::Match {
            value,
            arms,
            span: keyword.span.merge(close.span),
        })
    }

    /// A pattern: `Case`, `Case(a, _)`, a bare name, or `_`.
    fn pattern(&mut self) -> Result<Pattern, Diagnostic> {
        let token = self.peek().clone();
        let (name, span) = match token.kind {
            TokenKind::Ident(ref name) => {
                self.advance();
                (name.clone(), token.span)
            }
            _ => {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2008",
                    format!("expected a pattern, found {}", token.kind.describe()),
                    token.span,
                ));
            }
        };
        if name == "_" {
            return Ok(Pattern::Wildcard(span));
        }
        if self.eat(&TokenKind::LParen).is_none() {
            return Ok(Pattern::Binding { name, span });
        }
        let mut bindings = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let binding = self.peek().clone();
                match binding.kind {
                    TokenKind::Ident(ref bound) => {
                        self.advance();
                        bindings.push(if bound == "_" {
                            None
                        } else {
                            Some(bound.clone())
                        });
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            Phase::Parse,
                            "YEV2005",
                            format!(
                                "expected {}, found {}",
                                "a name for a field of the case, or `_`",
                                binding.kind.describe()
                            ),
                            binding.span,
                        ));
                    }
                }
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
        }
        let end = self
            .expect(&TokenKind::RParen, "`)` to close the pattern")?
            .span;
        Ok(Pattern::Case {
            name,
            name_span: span,
            bindings,
            span: span.merge(end),
        })
    }

    fn if_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        self.expect(&TokenKind::LParen, "`(` after `if`")?;
        let cond = self.expression()?;
        self.expect(&TokenKind::RParen, "`)` to close the `if` condition")?;
        let (then_branch, then_span) = self.block()?;
        let mut span = keyword.span.merge(then_span);
        let else_branch = if self.eat(&TokenKind::Else).is_some() {
            if self.check(&TokenKind::If) {
                let nested = self.if_stmt()?;
                span = span.merge(nested.span());
                Some(ElseBranch::If(Box::new(nested)))
            } else {
                let (stmts, else_span) = self.block()?;
                span = span.merge(else_span);
                Some(ElseBranch::Block(stmts))
            }
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_branch,
            else_branch,
            span,
        })
    }

    /// `guard <condition> else { ... }`: the condition has to hold, and the `else` block
    /// leaves the function when it does not (part 10 §10.1).
    fn guard_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        let condition = self.expression()?;
        self.expect(&TokenKind::Else, "`else` after a `guard` condition")?;
        let (otherwise, body_span) = self.block()?;
        Ok(Stmt::Guard {
            condition: Box::new(condition),
            otherwise,
            span: keyword.span.merge(body_span),
        })
    }

    /// `defer { ... }`: the block runs when the enclosing scope exits (part 10 §10.1).
    fn defer_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        let (body, body_span) = self.block()?;
        Ok(Stmt::Defer {
            body,
            span: keyword.span.merge(body_span),
        })
    }

    fn while_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        self.expect(&TokenKind::LParen, "`(` after `while`")?;
        let cond = self.expression()?;
        self.expect(&TokenKind::RParen, "`)` to close the `while` condition")?;
        let (body, body_span) = self.block()?;
        Ok(Stmt::While {
            cond,
            body,
            span: keyword.span.merge(body_span),
        })
    }

    fn return_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let keyword = self.advance();
        if let Some(semi) = self.eat(&TokenKind::Semi) {
            return Ok(Stmt::Return {
                value: None,
                span: keyword.span.merge(semi.span),
            });
        }
        let value = self.expression()?;
        let end = self.expect(&TokenKind::Semi, "`;` at the end of the `return` statement")?;
        Ok(Stmt::Return {
            value: Some(value),
            span: keyword.span.merge(end.span),
        })
    }

    fn expr_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let expr = self.expression()?;
        if self.check(&TokenKind::Assign) {
            let target_span = expr.span();
            let Expr::Var { name, span } = expr else {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2001",
                    "only a variable can be assigned to; this expression is not a variable",
                    target_span,
                ));
            };
            self.advance();
            let value = self.expression()?;
            let end = self.expect(&TokenKind::Semi, "`;` at the end of the assignment")?;
            return Ok(Stmt::Assign {
                name,
                name_span: span,
                value,
                span: span.merge(end.span),
            });
        }
        self.expect(&TokenKind::Semi, "`;` after the expression")?;
        Ok(Stmt::Expr(expr))
    }

    /// `{ statements }`, returning the statements and the braces' span.
    fn block(&mut self) -> Result<(Vec<Stmt>, Span), Diagnostic> {
        let open = self.expect(&TokenKind::LBrace, "`{` to open a block")?;
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) {
            if self.check(&TokenKind::Eof) {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2002",
                    "this block is never closed: `{` has no matching `}`",
                    open.span,
                ));
            }
            if self.eat(&TokenKind::Semi).is_some() {
                continue;
            }
            stmts.push(self.statement()?);
        }
        let close = self.advance();
        Ok((stmts, open.span.merge(close.span)))
    }

    // ----------------------------------------------------------- expressions

    fn expression(&mut self) -> Result<Expr, Diagnostic> {
        self.fallback_expr()
    }

    /// `a ?? b`, which is looser than `||`: the fallback takes a whole condition
    /// on either side.
    fn fallback_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.or_expr()?;
        while self.check(&TokenKind::QuestionQuestion) {
            self.advance();
            let rhs = self.or_expr()?;
            let span = lhs.span().merge(rhs.span());
            lhs = Expr::Fallback {
                value: Box::new(lhs),
                fallback: Box::new(rhs),
                span,
            };
        }
        Ok(lhs)
    }

    fn or_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.and_expr()?;
        while self.check(&TokenKind::OrOr) {
            self.advance();
            let rhs = self.and_expr()?;
            lhs = binary(BinOp::Or, lhs, rhs);
        }
        Ok(lhs)
    }

    fn and_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.equality_expr()?;
        while self.check(&TokenKind::AndAnd) {
            self.advance();
            let rhs = self.equality_expr()?;
            lhs = binary(BinOp::And, lhs, rhs);
        }
        Ok(lhs)
    }

    fn equality_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.comparison_expr()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::BangEq => BinOp::NotEq,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.comparison_expr()?;
            lhs = binary(op, lhs, rhs);
        }
    }

    fn comparison_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.additive_expr()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::LtEq => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::GtEq => BinOp::Ge,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.additive_expr()?;
            lhs = binary(op, lhs, rhs);
        }
    }

    fn additive_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.multiplicative_expr()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.multiplicative_expr()?;
            lhs = binary(op, lhs, rhs);
        }
    }

    /// `value as Type` and `value as? Type`, which bind tighter than `*` and
    /// looser than a prefix operator.
    fn cast_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.unary_expr()?;
        loop {
            let fallible = match self.peek().kind {
                TokenKind::As => false,
                TokenKind::AsQuestion => true,
                _ => return Ok(expr),
            };
            self.advance();
            let target = self.type_syntax()?;
            let span = expr.span().merge(target.span);
            expr = Expr::Cast {
                value: Box::new(expr),
                fallible,
                target,
                span,
            };
        }
    }

    /// A type as it is written: a name, an optional `?` in front of it, and the
    /// arguments between `<` and `>`.
    fn type_syntax(&mut self) -> Result<TypeSyntax, Diagnostic> {
        let start = self.peek().span;
        // `&T` and `&mut T`: a borrow, which a parameter may take and nothing else may
        // hold (part 11 §11.5).
        let mut borrow = None;
        if self.eat(&TokenKind::Amp).is_some() {
            let mutable = match &self.peek().kind {
                TokenKind::Ident(name) if name == "mut" => {
                    self.advance();
                    true
                }
                _ => false,
            };
            borrow = Some(mutable);
        }
        let optional = self.eat(&TokenKind::Question).is_some();
        // `(A, B)`: a tuple type, which has no name of its own; `(A, B) -> R`: a
        // function type, which has no name either.
        if self.check(&TokenKind::LParen) {
            self.advance();
            let mut elements = Vec::new();
            if !self.check(&TokenKind::RParen) {
                loop {
                    elements.push(self.type_syntax()?);
                    if self.eat(&TokenKind::Comma).is_none() {
                        break;
                    }
                }
            }
            let close = self.expect(&TokenKind::RParen, "`)` to close the type's inputs")?;
            if self.eat(&TokenKind::Arrow).is_some() {
                let output = self.type_syntax()?;
                let span = start.merge(output.span);
                return Ok(TypeSyntax {
                    borrow,
                    name: String::new(),
                    name_span: span,
                    args: elements,
                    tuple: None,
                    length: None,
                    output: Some(Box::new(output)),
                    optional,
                    span,
                });
            }
            // One element and no arrow is a grouping, not a one-element tuple: `?((A) -> B)` is an
            // optional of a function type, and reading it as an optional of a tuple of one function
            // made the two spellings of the same type disagree.
            if elements.len() == 1 {
                let mut inner = elements.remove(0);
                if optional {
                    inner.optional = true;
                }
                if borrow.is_some() {
                    inner.borrow = borrow;
                }
                return Ok(inner);
            }
            return Ok(TypeSyntax {
                borrow,
                name: String::new(),
                name_span: start.merge(close.span),
                args: Vec::new(),
                tuple: Some(elements),
                length: None,
                output: None,
                optional,
                span: start.merge(close.span),
            });
        }
        let token = self.peek().clone();
        let (name, name_span) = match token.kind {
            TokenKind::Ident(ref name) => {
                self.advance();
                (name.clone(), token.span)
            }
            _ => {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2007",
                    format!("expected a type name, found {}", token.kind.describe()),
                    token.span,
                ));
            }
        };
        let mut args = Vec::new();
        let mut length = None;
        let mut span = start.merge(name_span);
        if self.eat(&TokenKind::Lt).is_some() {
            loop {
                // `Array<T, N>` names its length with a number, not a type.
                if name == "Array" && !args.is_empty() {
                    let token = self.peek().clone();
                    let wanted = usize::try_from(match token.kind {
                        TokenKind::Int(value) => value,
                        _ => i128::from(-1),
                    })
                    .ok();
                    match wanted {
                        Some(found) => {
                            self.advance();
                            if found == 0 {
                                return Err(Diagnostic::new(
                                    Phase::Parse,
                                    "YEV2005",
                                    format!(
                                        "expected {}, found {}",
                                        "a length of at least one for `Array<T, N>`",
                                        token.kind.describe()
                                    ),
                                    token.span,
                                ));
                            }
                            length = Some(found);
                        }
                        None => {
                            return Err(Diagnostic::new(
                                Phase::Parse,
                                "YEV2005",
                                format!(
                                    "expected {}, found {}",
                                    "a length after the comma in `Array<T, N>`",
                                    token.kind.describe()
                                ),
                                token.span,
                            ));
                        }
                    }
                    break;
                }
                args.push(self.type_syntax()?);
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
            let close = self.expect(&TokenKind::Gt, "`>` to close the type's arguments")?;
            span = span.merge(close.span);
        }
        Ok(TypeSyntax {
            borrow,
            name,
            name_span,
            args,
            tuple: None,
            length,
            output: None,
            optional,
            span,
        })
    }

    fn multiplicative_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut lhs = self.cast_expr()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Rem,
                _ => return Ok(lhs),
            };
            self.advance();
            let rhs = self.cast_expr()?;
            lhs = binary(op, lhs, rhs);
        }
    }

    fn unary_expr(&mut self) -> Result<Expr, Diagnostic> {
        if let Some(amp) = self.eat(&TokenKind::Amp) {
            let mutable = match &self.peek().kind {
                TokenKind::Ident(name) if name == "mut" => {
                    self.advance();
                    true
                }
                _ => false,
            };
            let value = self.unary_expr()?;
            let span = amp.span.merge(value.span());
            return Ok(Expr::Borrow {
                mutable,
                value: Box::new(value),
                span,
            });
        }
        let op = match self.peek().kind {
            TokenKind::Minus => UnOp::Neg,
            TokenKind::Bang => UnOp::Not,
            _ => return self.call_expr(),
        };
        let operator = self.advance();
        let operand = self.unary_expr()?;
        let span = operator.span.merge(operand.span());
        Ok(Expr::Unary {
            op,
            operand: Box::new(operand),
            span,
        })
    }

    fn call_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.primary()?;
        loop {
            // `value?`: the `ok` inside a `Result`, or the error the function returns
            // at once (part 12 §12.8).
            if self.check(&TokenKind::Question) {
                let token = self.advance();
                let span = expr.span().merge(token.span);
                expr = Expr::Try {
                    value: Box::new(expr),
                    span,
                };
                continue;
            }
            if self.check(&TokenKind::Dot) {
                self.advance();
                // `value.0` reads one element of a tuple, `value.field` reads a field.
                if let TokenKind::Int(index) = self.peek().kind {
                    let token = self.advance();
                    let index = usize::try_from(index).map_err(|_| {
                        Diagnostic::new(
                            Phase::Parse,
                            "YEV2004",
                            format!("expected an expression, found {}", token.kind.describe()),
                            token.span,
                        )
                    })?;
                    let span = expr.span().merge(token.span);
                    expr = Expr::Element {
                        value: Box::new(expr),
                        index,
                        index_span: token.span,
                        span,
                    };
                    continue;
                }
                let (name, name_span) = self.identifier("a field name or a position after `.`")?;
                let span = expr.span().merge(name_span);
                expr = Expr::Field {
                    value: Box::new(expr),
                    name,
                    name_span,
                    span,
                };
                continue;
            }
            if self.check(&TokenKind::LBracket) {
                self.advance();
                let index = self.expression()?;
                let close = self.expect(&TokenKind::RBracket, "`]` to close the position")?;
                let span = expr.span().merge(close.span);
                expr = Expr::Index {
                    value: Box::new(expr),
                    index: Box::new(index),
                    span,
                };
                continue;
            }
            // `name!(args)` is a macro call: the `!` makes it a rewrite rather than a call of a
            // function (part 14 §14.2).
            if self.check(&TokenKind::Bang)
                && self
                    .peek_nth(1)
                    .is_some_and(|next| matches!(next.kind, TokenKind::LParen))
            {
                let bang = self.advance();
                let Expr::Var {
                    name,
                    span: name_span,
                } = expr
                else {
                    return Err(Diagnostic::new(
                        Phase::Parse,
                        "YEV2045",
                        "a macro is called by its name, so `!` follows a name".to_string(),
                        bang.span,
                    ));
                };
                self.expect(&TokenKind::LParen, "`(` after `!`")?;
                let mut args = Vec::new();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        args.push(self.expression()?);
                        if self.eat(&TokenKind::Comma).is_none() {
                            break;
                        }
                    }
                }
                let close = self.expect(&TokenKind::RParen, "`)` to close the macro call")?;
                expr = Expr::MacroCall {
                    name,
                    name_span,
                    args,
                    span: name_span.merge(close.span),
                };
                continue;
            }
            if !self.check(&TokenKind::LParen) {
                return Ok(expr);
            }
            let open = self.advance();
            let mut args = Vec::new();
            if !self.check(&TokenKind::RParen) {
                loop {
                    // `name: value` names the field an argument fills; anything else
                    // is a positional argument.
                    let looks_named = matches!(&self.peek().kind, TokenKind::Ident(name) if name != "_")
                        && self
                            .tokens
                            .get(self.pos + 1)
                            .is_some_and(|next| next.kind == TokenKind::Colon);
                    let named = if looks_named {
                        let token = self.advance();
                        self.advance();
                        match token.kind {
                            TokenKind::Ident(name) => Some((name, token.span)),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let value = self.expression()?;
                    args.push(match named {
                        Some((name, name_span)) => Arg {
                            name: Some(name),
                            name_span: Some(name_span),
                            value,
                        },
                        None => Arg {
                            name: None,
                            name_span: None,
                            value,
                        },
                    });
                    if self.eat(&TokenKind::Comma).is_none() {
                        break;
                    }
                }
            }
            let close = self.expect(&TokenKind::RParen, "`)` to close the call")?;
            let span = expr.span().merge(close.span);
            expr = match expr {
                Expr::Var {
                    name,
                    span: callee_span,
                } => Expr::Call {
                    callee: name,
                    callee_span,
                    args,
                    span,
                },
                other => {
                    // A call through anything but a name is a call through the
                    // value the expression holds: a field, a position, or a
                    // parenthesised expression. A function type has no
                    // parameter names, so its arguments are positional.
                    if let Some(named) = args.iter().find(|arg| arg.name.is_some()) {
                        return Err(Diagnostic::new(
                                Phase::Parse,
                                "YEV2009",
                                "a call through a value takes its arguments in order: a function type has no parameter names to fill",
                                named.name_span.unwrap_or(open.span),
                            ));
                    }
                    Expr::CallValue {
                        callee: Box::new(other),
                        args,
                        span,
                    }
                }
            };
        }
    }

    fn primary(&mut self) -> Result<Expr, Diagnostic> {
        let token = self.peek().clone();
        let expr = match token.kind {
            TokenKind::Int(value) => Expr::Int(value, token.span),
            TokenKind::IntTyped(value, type_name) => Expr::IntTyped {
                value,
                type_name,
                span: token.span,
            },
            TokenKind::FloatTyped(value, type_name) => Expr::FloatTyped {
                value,
                type_name,
                span: token.span,
            },
            TokenKind::Float(value) => Expr::Float(value, token.span),
            TokenKind::Str(ref value) => Expr::Str(value.clone(), token.span),
            TokenKind::True => Expr::Bool(true, token.span),
            TokenKind::False => Expr::Bool(false, token.span),
            TokenKind::None => Expr::None(token.span),
            TokenKind::LBracket => {
                self.advance();
                // `[a, b]` is a list; `[key: value]` is a map.
                if !self.check(&TokenKind::RBracket) {
                    let first = self.expression()?;
                    if self.eat(&TokenKind::Colon).is_some() {
                        let mut entries = vec![(first, self.expression()?)];
                        while self.eat(&TokenKind::Comma).is_some() {
                            let key = self.expression()?;
                            self.expect(&TokenKind::Colon, "`:` between a key and its value")?;
                            entries.push((key, self.expression()?));
                        }
                        let close = self.expect(&TokenKind::RBracket, "`]` to close the map")?;
                        return Ok(Expr::Map(entries, token.span.merge(close.span)));
                    }
                    let mut items = vec![first];
                    while self.eat(&TokenKind::Comma).is_some() {
                        items.push(self.expression()?);
                    }
                    let close = self.expect(&TokenKind::RBracket, "`]` to close the list")?;
                    return Ok(Expr::List(items, token.span.merge(close.span)));
                }
                let close = self.expect(&TokenKind::RBracket, "`]` to close the list")?;
                return Ok(Expr::List(Vec::new(), token.span.merge(close.span)));
            }
            TokenKind::Ident(ref name) => {
                // `name!(args)` is a macro call: a rewrite the compiler applies before it checks
                // the program (part 14 §14.2).
                if self.check(&TokenKind::Bang)
                    && self
                        .peek_nth(1)
                        .is_some_and(|next| matches!(next.kind, TokenKind::LParen))
                {
                    let name = name.clone();
                    let name_span = token.span;
                    self.advance();
                    self.expect(&TokenKind::LParen, "`(` after `!`")?;
                    let mut args = Vec::new();
                    if !self.check(&TokenKind::RParen) {
                        loop {
                            args.push(self.expression()?);
                            if self.eat(&TokenKind::Comma).is_none() {
                                break;
                            }
                        }
                    }
                    let close = self.expect(&TokenKind::RParen, "`)` to close the macro call")?;
                    return Ok(Expr::MacroCall {
                        name,
                        name_span,
                        args,
                        span: name_span.merge(close.span),
                    });
                }
                Expr::Var {
                    name: name.clone(),
                    span: token.span,
                }
            }
            // `$name` in a macro's body: the parameter an argument goes in (part 14 §14.2).
            TokenKind::MacroParam(ref name) => Expr::MacroParam {
                name: name.clone(),
                span: token.span,
            },
            // `fn (x: Int64) -> Int64 { ... }` is an anonymous function: a declaration
            // without a name, written where a value is wanted (part 08 §8.5).
            TokenKind::Fn => {
                let keyword = self.advance();
                self.expect(&TokenKind::LParen, "`(` after `fn`")?;
                let mut params = Vec::new();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        let (param_name, span) = self.identifier("a parameter name")?;
                        self.expect(&TokenKind::Colon, "`:` and the parameter's type")?;
                        let annotation = Some(self.type_syntax()?);
                        params.push(Param {
                            name: param_name,
                            span,
                            annotation,
                        });
                        if self.eat(&TokenKind::Comma).is_none() {
                            break;
                        }
                    }
                }
                self.expect(&TokenKind::RParen, "`)` to close the parameter list")?;
                let return_type = if self.eat(&TokenKind::Arrow).is_some() {
                    Some(self.type_syntax()?)
                } else {
                    None
                };
                let (body, body_span) = self.block()?;
                return Ok(Expr::Lambda(Box::new(Lambda {
                    params,
                    return_type,
                    body,
                    span: keyword.span.merge(body_span),
                })));
            }
            TokenKind::LParen => {
                self.advance();
                let first = self.expression()?;
                // `(a, b)` is a tuple; `(a)` is just a grouping.
                if self.eat(&TokenKind::Comma).is_some() {
                    let mut items = vec![first];
                    loop {
                        items.push(self.expression()?);
                        if self.eat(&TokenKind::Comma).is_none() {
                            break;
                        }
                    }
                    let close = self.expect(&TokenKind::RParen, "`)` to close the tuple")?;
                    return Ok(Expr::Tuple(items, token.span.merge(close.span)));
                }
                self.expect(&TokenKind::RParen, "`)` to close the group")?;
                return Ok(first);
            }
            _ => {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2004",
                    format!("expected an expression, found {}", token.kind.describe()),
                    token.span,
                ));
            }
        };
        self.advance();
        Ok(expr)
    }

    // -------------------------------------------------------------- plumbing

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    /// The token `n` places ahead, when the file has one.
    fn peek_nth(&self, n: usize) -> Option<&Token> {
        self.tokens.get(self.pos + n)
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        token
    }

    fn check(&self, kind: &TokenKind) -> bool {
        discriminant(&self.peek().kind) == discriminant(kind)
    }

    fn eat(&mut self, kind: &TokenKind) -> Option<Token> {
        if self.check(kind) {
            Some(self.advance())
        } else {
            None
        }
    }

    fn expect(&mut self, kind: &TokenKind, expectation: &str) -> Result<Token, Diagnostic> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            let token = self.peek().clone();
            Err(Diagnostic::new(
                Phase::Parse,
                "YEV2005",
                format!("expected {}, found {}", expectation, token.kind.describe()),
                token.span,
            ))
        }
    }

    fn identifier(&mut self, expectation: &str) -> Result<(String, Span), Diagnostic> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident(name) => {
                self.advance();
                Ok((name, token.span))
            }
            _ => Err(Diagnostic::new(
                Phase::Parse,
                "YEV2006",
                format!("expected {}, found {}", expectation, token.kind.describe()),
                token.span,
            )),
        }
    }
}

fn binary(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
    let span = lhs.span().merge(rhs.span());
    Expr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::source::Source;

    fn parse_text(text: &str) -> Program {
        let source = Source::new("test.yev", text);
        let tokens = tokenize(&source).expect("should lex");
        parse(tokens).expect("should parse")
    }

    fn parse_error(text: &str) -> Diagnostic {
        let source = Source::new("test.yev", text);
        let tokens = tokenize(&source).expect("should lex");
        parse(tokens).expect_err("should fail to parse")
    }

    fn first_expr(text: &str) -> Expr {
        let program = parse_text(text);
        match program.items.into_iter().next() {
            Some(Item::Stmt(Stmt::Expr(expr))) => expr,
            other => panic!("expected an expression statement, got {other:?}"),
        }
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        match first_expr("1 + 2 * 3;") {
            Expr::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
                ..
            } => {
                assert!(matches!(*lhs, Expr::Int(1, _)));
                assert!(matches!(*rhs, Expr::Binary { op: BinOp::Mul, .. }));
            }
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn parentheses_override_precedence() {
        match first_expr("(1 + 2) * 3;") {
            Expr::Binary {
                op: BinOp::Mul,
                lhs,
                rhs,
                ..
            } => {
                assert!(matches!(*lhs, Expr::Binary { op: BinOp::Add, .. }));
                assert!(matches!(*rhs, Expr::Int(3, _)));
            }
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn comparison_binds_looser_than_arithmetic() {
        match first_expr("a + 1 < b * 2;") {
            Expr::Binary {
                op: BinOp::Lt,
                lhs,
                rhs,
                ..
            } => {
                assert!(matches!(*lhs, Expr::Binary { op: BinOp::Add, .. }));
                assert!(matches!(*rhs, Expr::Binary { op: BinOp::Mul, .. }));
            }
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn logical_or_is_the_loosest_operator() {
        match first_expr("a || b && c;") {
            Expr::Binary {
                op: BinOp::Or, rhs, ..
            } => assert!(matches!(*rhs, Expr::Binary { op: BinOp::And, .. })),
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn unary_minus_is_right_associative() {
        match first_expr("- - 1;") {
            Expr::Unary {
                op: UnOp::Neg,
                operand,
                ..
            } => assert!(matches!(*operand, Expr::Unary { op: UnOp::Neg, .. })),
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn calls_take_arguments_and_nest() {
        match first_expr("print(gcd(48, 18), \"done\");") {
            Expr::Call { callee, args, .. } => {
                assert_eq!(callee, "print");
                assert_eq!(args.len(), 2);
                assert!(matches!(args[0].value, Expr::Call { .. }));
                assert!(matches!(args[1].value, Expr::Str(_, _)));
            }
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn a_call_with_no_arguments_parses() {
        match first_expr("tick();") {
            Expr::Call { callee, args, .. } => {
                assert_eq!(callee, "tick");
                assert!(args.is_empty());
            }
            other => panic!("unexpected tree: {other:?}"),
        }
    }

    #[test]
    fn parses_a_function_declaration() {
        let program = parse_text("fn add(a: Int64, b: Int64) -> Int64 { return a + b; }");
        let function = program.functions().next().expect("one function");
        assert_eq!(function.name, "add");
        assert_eq!(function.params.len(), 2);
        assert_eq!(function.params[1].name, "b");
        assert!(matches!(function.body[0], Stmt::Return { .. }));
    }

    #[test]
    fn parses_let_and_assignment() {
        let program = parse_text("let x = 1;\nx = x + 1;");
        assert!(matches!(program.items[0], Item::Stmt(Stmt::Let { .. })));
        match &program.items[1] {
            Item::Stmt(Stmt::Assign { name, value, .. }) => {
                assert_eq!(name, "x");
                assert!(matches!(value, Expr::Binary { op: BinOp::Add, .. }));
            }
            other => panic!("unexpected item: {other:?}"),
        }
    }

    #[test]
    fn parses_else_if_chains() {
        let program =
            parse_text("if (a) { print(1); } else if (b) { print(2); } else { print(3); }");
        match &program.items[0] {
            Item::Stmt(Stmt::If {
                else_branch: Some(ElseBranch::If(nested)),
                ..
            }) => match &**nested {
                Stmt::If {
                    else_branch: Some(ElseBranch::Block(_)),
                    ..
                } => {}
                other => panic!("expected a final else block, got {other:?}"),
            },
            other => panic!("unexpected item: {other:?}"),
        }
    }

    #[test]
    fn parses_a_while_loop_and_a_bare_return() {
        let program = parse_text("fn f(n: Int64) { while (n > 0) { n = n - 1; } return; }");
        let function = program.functions().next().expect("one function");
        assert!(matches!(function.body[0], Stmt::While { .. }));
        match &function.body[1] {
            Stmt::Return { value: None, .. } => {}
            other => panic!("expected a bare return, got {other:?}"),
        }
    }

    #[test]
    fn tolerates_stray_semicolons() {
        let program = parse_text(";;let x = 1;;");
        assert_eq!(program.items.len(), 1);
    }

    #[test]
    fn reports_a_missing_semicolon() {
        let diagnostic = parse_error("let x = 1");
        assert!(
            diagnostic.message.contains("expected `;`"),
            "unexpected message: {}",
            diagnostic.message
        );
    }

    #[test]
    fn reports_a_missing_closing_brace() {
        let diagnostic = parse_error("fn f() { print(1);");
        assert!(diagnostic.message.contains("never closed"));
    }

    #[test]
    fn reports_a_missing_condition_paren() {
        let diagnostic = parse_error("if a { }");
        assert!(diagnostic.message.contains("expected `(` after `if`"));
    }

    #[test]
    fn reports_a_non_variable_assignment_target() {
        let diagnostic = parse_error("1 + 2 = 3;");
        assert!(diagnostic
            .message
            .contains("only a variable can be assigned to"));
    }

    #[test]
    fn a_call_through_a_value_takes_its_arguments_in_order() {
        let diagnostic = parse_error("steps[0](x: 3);");
        assert!(diagnostic
            .message
            .contains("a call through a value takes its arguments in order"));
    }

    #[test]
    fn reports_a_missing_expression() {
        let diagnostic = parse_error("let x = ;");
        assert!(diagnostic.message.contains("expected an expression"));
    }

    #[test]
    fn reports_a_keyword_used_as_a_name() {
        let diagnostic = parse_error("let while = 1;");
        assert!(diagnostic.message.contains("expected a variable name"));
    }
}

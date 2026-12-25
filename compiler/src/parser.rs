//! The parser: turns tokens into an abstract syntax tree.
//!
//! YEV's grammar is LL(1) and parsed by hand with a recursive-descent parser.
//! Binary operators are handled by one function per precedence level, from the
//! loosest (`||`) to the tightest (`*`, `/`, `%`).

use std::mem::discriminant;

use crate::ast::{
    BinOp, BindKind, ElseBranch, Expr, FnDecl, Item, Param, Program, Stmt, TypeSyntax, UnOp,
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

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn program(mut self) -> Result<Program, Diagnostic> {
        let mut items = Vec::new();
        while !self.check(&TokenKind::Eof) {
            if self.check(&TokenKind::Fn) {
                items.push(Item::Fn(self.fn_decl()?));
            } else if self.eat(&TokenKind::Semi).is_some() {
                // A stray `;` at the top level is harmless.
            } else {
                items.push(Item::Stmt(self.statement()?));
            }
        }
        Ok(Program { items })
    }

    // ----------------------------------------------------------------- items

    fn fn_decl(&mut self) -> Result<FnDecl, Diagnostic> {
        let keyword = self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.identifier("a name after `fn`")?;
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
        let (body, body_span) = self.block()?;
        Ok(FnDecl {
            name,
            name_span,
            params,
            return_type,
            body,
            span: keyword.span.merge(body_span),
        })
    }

    // ------------------------------------------------------------ statements

    fn statement(&mut self) -> Result<Stmt, Diagnostic> {
        match self.peek().kind {
            TokenKind::Let => self.let_stmt(BindKind::Let),
            TokenKind::Var => self.let_stmt(BindKind::Var),
            TokenKind::Const => self.let_stmt(BindKind::Const),
            TokenKind::If => self.if_stmt(),
            TokenKind::While => self.while_stmt(),
            TokenKind::Return => self.return_stmt(),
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
        let optional = self.eat(&TokenKind::Question).is_some();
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
        let mut span = start.merge(name_span);
        if self.eat(&TokenKind::Lt).is_some() {
            loop {
                args.push(self.type_syntax()?);
                if self.eat(&TokenKind::Comma).is_none() {
                    break;
                }
            }
            let close = self.expect(&TokenKind::Gt, "`>` to close the type's arguments")?;
            span = span.merge(close.span);
        }
        Ok(TypeSyntax {
            name,
            name_span,
            args,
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
        while self.check(&TokenKind::LParen) {
            let open = self.advance();
            let mut args = Vec::new();
            if !self.check(&TokenKind::RParen) {
                loop {
                    args.push(self.expression()?);
                    if self.eat(&TokenKind::Comma).is_none() {
                        break;
                    }
                }
            }
            let close = self.expect(&TokenKind::RParen, "`)` to close the call")?;
            let span = expr.span().merge(close.span);
            expr =
                match expr {
                    Expr::Var {
                        name,
                        span: callee_span,
                    } => Expr::Call {
                        callee: name,
                        callee_span,
                        args,
                        span,
                    },
                    _ => {
                        return Err(Diagnostic::new(Phase::Parse, "YEV2003",
                        "only a function name can be called; this expression is followed by `(`",
                        open.span,
                    ));
                    }
                };
        }
        Ok(expr)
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
            TokenKind::Ident(ref name) => Expr::Var {
                name: name.clone(),
                span: token.span,
            },
            TokenKind::LParen => {
                self.advance();
                let inner = self.expression()?;
                self.expect(&TokenKind::RParen, "`)` to close the group")?;
                return Ok(inner);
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
                assert!(matches!(args[0], Expr::Call { .. }));
                assert!(matches!(args[1], Expr::Str(_, _)));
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
    fn reports_calling_something_that_is_not_a_name() {
        let diagnostic = parse_error("(1 + 2)(3);");
        assert!(diagnostic
            .message
            .contains("only a function name can be called"));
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

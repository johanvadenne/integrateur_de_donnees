//! Parser DSL Rust-like.

use crate::ast::{Block, Expr, ObjectEntry, Stmt};
use crate::lex::Token;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
        }
    }

    pub fn parse_program(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while !self.is_eof() {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    pub fn parse_expression_only(&mut self) -> Result<Expr, String> {
        let expr = self.parse_or()?;
        if !self.is_eof() {
            return Err("expression invalide : jeton inattendu".into());
        }
        Ok(expr)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        if self.eat(&Token::Let) {
            let name = self.expect_ident()?;
            self.expect_op("=")?;
            let value = self.parse_or()?;
            let _ = self.eat(&Token::Semi);
            return Ok(Stmt::Let { name, value });
        }
        if self.eat(&Token::Return) {
            let value = self.parse_or()?;
            let _ = self.eat(&Token::Semi);
            return Ok(Stmt::Return(value));
        }
        let expr = self.parse_or()?;
        let _ = self.eat(&Token::Semi);
        Ok(Stmt::Expr(expr))
    }

    fn parse_block(&mut self) -> Result<Block, String> {
        self.expect(&Token::LBrace)?;
        let mut stmts = Vec::new();
        let mut tail = None;
        while !self.check(&Token::RBrace) {
            if self.is_eof() {
                return Err("bloc non terminé".into());
            }
            // Peek whether remaining is a bare expression without stmt keyword
            let save = self.pos;
            if matches!(
                self.peek(),
                Some(Token::Let | Token::Return)
            ) {
                stmts.push(self.parse_stmt()?);
                continue;
            }
            let expr = self.parse_or()?;
            if self.eat(&Token::Semi) {
                stmts.push(Stmt::Expr(expr));
            } else if self.check(&Token::RBrace) {
                tail = Some(Box::new(expr));
                break;
            } else {
                // treat as stmt expression without semicolon if next is another stmt start
                stmts.push(Stmt::Expr(expr));
                if self.pos == save {
                    return Err("bloc invalide".into());
                }
            }
        }
        self.expect(&Token::RBrace)?;
        Ok(Block { stmts, tail })
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while self.eat_op("||") {
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: "||",
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_cmp()?;
        while self.eat_op("&&") {
            let right = self.parse_cmp()?;
            left = Expr::Binary {
                op: "&&",
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_add()?;
        while let Some(op) = self.eat_any_op(&["==", "!=", "<", "<=", ">", ">="]) {
            let right = self.parse_add()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        while let Some(op) = self.eat_any_op(&["+", "-"]) {
            let right = self.parse_mul()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.eat_any_op(&["*", "/", "%"]) {
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.eat_op("!") {
            return Ok(Expr::Unary {
                op: "!",
                expr: Box::new(self.parse_unary()?),
            });
        }
        if self.eat_op("-") {
            return Ok(Expr::Unary {
                op: "-",
                expr: Box::new(self.parse_unary()?),
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&Token::Dot) {
                let name = self.expect_ident()?;
                expr = Expr::Field {
                    object: Box::new(expr),
                    name,
                };
            } else if self.eat(&Token::LBracket) {
                let index = self.parse_or()?;
                self.expect(&Token::RBracket)?;
                expr = Expr::Index {
                    object: Box::new(expr),
                    index: Box::new(index),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        self.enter()?;
        let result = self.parse_primary_inner();
        self.leave();
        result
    }

    fn parse_primary_inner(&mut self) -> Result<Expr, String> {
        if self.eat(&Token::Null) {
            return Ok(Expr::Null);
        }
        if self.eat(&Token::True) {
            return Ok(Expr::Bool(true));
        }
        if self.eat(&Token::False) {
            return Ok(Expr::Bool(false));
        }
        if let Some(Token::Num(n)) = self.peek().cloned() {
            self.pos += 1;
            return Ok(Expr::Num(n));
        }
        if let Some(Token::Str(s)) = self.peek().cloned() {
            self.pos += 1;
            return Ok(Expr::Str(s));
        }
        if let Some(Token::Ident(name)) = self.peek().cloned() {
            self.pos += 1;
            return Ok(Expr::Ident(name));
        }
        if self.eat(&Token::LParen) {
            let expr = self.parse_or()?;
            self.expect(&Token::RParen)?;
            return Ok(expr);
        }
        if self.eat(&Token::If) {
            let cond = self.parse_or()?;
            let then_block = self.parse_block()?;
            let else_block = if self.eat(&Token::Else) {
                if self.check(&Token::If) {
                    // else if → wrap as block with if expr
                    let nested = self.parse_primary()?;
                    Some(Block {
                        stmts: vec![],
                        tail: Some(Box::new(nested)),
                    })
                } else {
                    Some(self.parse_block()?)
                }
            } else {
                None
            };
            return Ok(Expr::If {
                cond: Box::new(cond),
                then_block,
                else_block,
            });
        }
        if self.check(&Token::LBrace) {
            return self.parse_object();
        }
        if self.eat(&Token::LBracket) {
            let mut items = Vec::new();
            if !self.check(&Token::RBracket) {
                loop {
                    items.push(self.parse_or()?);
                    if self.eat(&Token::Comma) {
                        if self.check(&Token::RBracket) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.expect(&Token::RBracket)?;
            return Ok(Expr::Array(items));
        }
        Err("expression attendue".into())
    }

    fn parse_object(&mut self) -> Result<Expr, String> {
        self.expect(&Token::LBrace)?;
        let mut entries = Vec::new();
        if !self.check(&Token::RBrace) {
            loop {
                if self.eat(&Token::DotDotDot) {
                    entries.push(ObjectEntry::Spread(self.parse_or()?));
                } else {
                    let key = if let Some(Token::Ident(k)) = self.peek().cloned() {
                        self.pos += 1;
                        k
                    } else if let Some(Token::Str(k)) = self.peek().cloned() {
                        self.pos += 1;
                        k
                    } else {
                        return Err("clé d'objet attendue".into());
                    };
                    self.expect(&Token::Colon)?;
                    let value = self.parse_or()?;
                    entries.push(ObjectEntry::Field { key, value });
                }
                if self.eat(&Token::Comma) {
                    if self.check(&Token::RBrace) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect(&Token::RBrace)?;
        Ok(Expr::Object(entries))
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > 64 {
            return Err("expression trop imbriquée".into());
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn check(&self, tok: &Token) -> bool {
        self.peek() == Some(tok)
    }

    fn eat(&mut self, tok: &Token) -> bool {
        if self.check(tok) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_op(&mut self, op: &'static str) -> bool {
        if matches!(self.peek(), Some(Token::Op(o)) if *o == op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_any_op(&mut self, ops: &[&'static str]) -> Option<&'static str> {
        if let Some(Token::Op(o)) = self.peek() {
            if let Some(found) = ops.iter().copied().find(|c| *c == *o) {
                self.pos += 1;
                return Some(found);
            }
        }
        None
    }

    fn expect(&mut self, tok: &Token) -> Result<(), String> {
        if self.eat(tok) {
            Ok(())
        } else {
            Err(format!("jeton attendu : {tok:?}"))
        }
    }

    fn expect_op(&mut self, op: &'static str) -> Result<(), String> {
        if self.eat_op(op) {
            Ok(())
        } else {
            Err(format!("opérateur « {op} » attendu"))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.peek().cloned() {
            Some(Token::Ident(s)) => {
                self.pos += 1;
                Ok(s)
            }
            _ => Err("identifiant attendu".into()),
        }
    }
}

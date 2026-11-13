//! Mini-langage d'expressions FT-11 v0 (filtre / transform).
//! Grammaire : or → and → unary → cmp → sum → product → primary.
//! Accès champ : `nom` ou `row.nom`. Pas d'eval JS.

use std::collections::HashMap;

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Str(String),
    Num(f64),
    Op(&'static str),
    LParen,
    RParen,
    Not,
}

#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
}

impl Value {
    fn as_bool(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty() && s != "0" && s != "false",
        }
    }

    fn as_num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::Str(s) => s.trim().parse().ok(),
            Value::Null => None,
        }
    }

    fn as_str(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    n.to_string()
                }
            }
            Value::Str(s) => s.clone(),
        }
    }
}

pub fn eval_bool(expr: &str, row: &HashMap<String, String>) -> Result<bool, AppError> {
    Ok(eval_value(expr, row)?.as_bool())
}

pub fn eval_to_string(expr: &str, row: &HashMap<String, String>) -> Result<String, AppError> {
    Ok(eval_value(expr, row)?.as_str())
}

fn eval_value(expr: &str, row: &HashMap<String, String>) -> Result<Value, AppError> {
    let tokens = tokenize(expr)?;
    if tokens.is_empty() {
        return Err(AppError::BadRequest("expression vide".into()));
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        row,
        depth: 0,
    };
    let value = parser.parse_or()?;
    if parser.pos != parser.tokens.len() {
        return Err(AppError::BadRequest(
            "expression invalide : jeton inattendu".into(),
        ));
    }
    Ok(value)
}

fn tokenize(input: &str) -> Result<Vec<Token>, AppError> {
    if input.len() > 2048 {
        return Err(AppError::BadRequest(
            "expression trop longue (max 2048)".into(),
        ));
    }
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '\'' | '"' => {
                let quote = c;
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != quote {
                    s.push(chars[i]);
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(AppError::BadRequest("chaîne non terminée".into()));
                }
                i += 1;
                tokens.push(Token::Str(s));
            }
            '&' if chars.get(i + 1) == Some(&'&') => {
                tokens.push(Token::Op("&&"));
                i += 2;
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                tokens.push(Token::Op("||"));
                i += 2;
            }
            '=' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op("=="));
                i += 2;
            }
            '!' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op("!="));
                i += 2;
            }
            '>' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op(">="));
                i += 2;
            }
            '<' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op("<="));
                i += 2;
            }
            '!' => {
                tokens.push(Token::Not);
                i += 1;
            }
            '>' => {
                tokens.push(Token::Op(">"));
                i += 1;
            }
            '<' => {
                tokens.push(Token::Op("<"));
                i += 1;
            }
            '+' => {
                tokens.push(Token::Op("+"));
                i += 1;
            }
            '-' => {
                tokens.push(Token::Op("-"));
                i += 1;
            }
            '*' => {
                tokens.push(Token::Op("*"));
                i += 1;
            }
            '/' => {
                tokens.push(Token::Op("/"));
                i += 1;
            }
            '%' => {
                tokens.push(Token::Op("%"));
                i += 1;
            }
            ',' => {
                tokens.push(Token::Op(","));
                i += 1;
            }
            '.' => {
                return Err(AppError::BadRequest("point inattendu dans l’expression".into()));
            }
            c if c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                let n: f64 = raw
                    .parse()
                    .map_err(|_| AppError::BadRequest(format!("nombre invalide : {raw}")))?;
                tokens.push(Token::Num(n));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                i += 1;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
                {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                match raw.as_str() {
                    "true" => tokens.push(Token::Ident("true".into())),
                    "false" => tokens.push(Token::Ident("false".into())),
                    "null" => tokens.push(Token::Ident("null".into())),
                    _ => tokens.push(Token::Ident(raw)),
                }
            }
            other => {
                return Err(AppError::BadRequest(format!(
                    "caractère inattendu dans l’expression : {other}"
                )));
            }
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    row: &'a HashMap<String, String>,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn bump_depth(&mut self) -> Result<(), AppError> {
        self.depth += 1;
        if self.depth > 64 {
            return Err(AppError::BadRequest(
                "expression trop imbriquée".into(),
            ));
        }
        Ok(())
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_or(&mut self) -> Result<Value, AppError> {
        self.bump_depth()?;
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Op("||"))) {
            self.next();
            let right = self.parse_and()?;
            left = Value::Bool(left.as_bool() || right.as_bool());
        }
        self.depth -= 1;
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_unary()?;
        while matches!(self.peek(), Some(Token::Op("&&"))) {
            self.next();
            let right = self.parse_unary()?;
            left = Value::Bool(left.as_bool() && right.as_bool());
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Value, AppError> {
        if matches!(self.peek(), Some(Token::Not)) {
            self.next();
            let v = self.parse_unary()?;
            return Ok(Value::Bool(!v.as_bool()));
        }
        if matches!(self.peek(), Some(Token::Op("-"))) {
            self.next();
            let v = self.parse_unary()?;
            let n = v
                .as_num()
                .ok_or_else(|| AppError::BadRequest("négation non numérique".into()))?;
            return Ok(Value::Num(-n));
        }
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Value, AppError> {
        let left = self.parse_sum()?;
        let op = match self.peek() {
            Some(Token::Op(op @ ("==" | "!=" | ">" | ">=" | "<" | "<="))) => {
                let o = *op;
                self.next();
                o
            }
            _ => return Ok(left),
        };
        let right = self.parse_sum()?;
        Ok(Value::Bool(compare(&left, op, &right)))
    }

    fn parse_sum(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_product()?;
        loop {
            match self.peek() {
                Some(Token::Op("+" | "-")) => {
                    let op = match self.next() {
                        Some(Token::Op(o)) => o,
                        _ => unreachable!(),
                    };
                    let right = self.parse_product()?;
                    left = arithmetic(&left, op, &right)?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_product(&mut self) -> Result<Value, AppError> {
        let mut left = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Token::Op("*" | "/" | "%")) => {
                    let op = match self.next() {
                        Some(Token::Op(o)) => o,
                        _ => unreachable!(),
                    };
                    let right = self.parse_primary()?;
                    left = arithmetic(&left, op, &right)?;
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_primary(&mut self) -> Result<Value, AppError> {
        match self.next() {
            Some(Token::LParen) => {
                let v = self.parse_or()?;
                match self.next() {
                    Some(Token::RParen) => Ok(v),
                    _ => Err(AppError::BadRequest("parenthèse fermante manquante".into())),
                }
            }
            Some(Token::Num(n)) => Ok(Value::Num(n)),
            Some(Token::Str(s)) => Ok(Value::Str(s)),
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_or()?);
                            if matches!(self.peek(), Some(Token::Op(","))) {
                                self.next();
                                continue;
                            }
                            break;
                        }
                    }
                    match self.next() {
                        Some(Token::RParen) => call_fn(&name, &args),
                        _ => Err(AppError::BadRequest(format!(
                            "parenthèse fermante manquante pour {name}()"
                        ))),
                    }
                } else {
                    lookup_ident(&name, self.row)
                }
            }
            Some(Token::Not) | Some(Token::Op(_)) | Some(Token::RParen) | None => Err(
                AppError::BadRequest("expression invalide".into()),
            ),
        }
    }
}

fn lookup_ident(name: &str, row: &HashMap<String, String>) -> Result<Value, AppError> {
    match name {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        "null" => return Ok(Value::Null),
        _ => {}
    }
    let path = name.strip_prefix("row.").unwrap_or(name);
    if let Some(raw) = row.get(path) {
        return Ok(cell_value(raw));
    }
    Ok(Value::Null)
}

fn call_fn(name: &str, args: &[Value]) -> Result<Value, AppError> {
    match name {
        "upper" => {
            let v = args
                .first()
                .ok_or_else(|| AppError::BadRequest("upper(x) attend 1 argument".into()))?;
            Ok(Value::Str(v.as_str().to_uppercase()))
        }
        "lower" => {
            let v = args
                .first()
                .ok_or_else(|| AppError::BadRequest("lower(x) attend 1 argument".into()))?;
            Ok(Value::Str(v.as_str().to_lowercase()))
        }
        "trim" => {
            let v = args
                .first()
                .ok_or_else(|| AppError::BadRequest("trim(x) attend 1 argument".into()))?;
            Ok(Value::Str(v.as_str().trim().to_string()))
        }
        "len" => {
            let v = args
                .first()
                .ok_or_else(|| AppError::BadRequest("len(x) attend 1 argument".into()))?;
            Ok(Value::Num(v.as_str().chars().count() as f64))
        }
        "round" => {
            let v = args
                .first()
                .ok_or_else(|| AppError::BadRequest("round(x) attend 1 argument".into()))?;
            let n = v
                .as_num()
                .ok_or_else(|| AppError::BadRequest("round(x) : nombre attendu".into()))?;
            Ok(Value::Num(n.round()))
        }
        "coalesce" => {
            for a in args {
                if !matches!(a, Value::Null) && !a.as_str().is_empty() {
                    return Ok(a.clone());
                }
            }
            Ok(Value::Null)
        }
        other => Err(AppError::BadRequest(format!(
            "fonction inconnue : {other}"
        ))),
    }
}

fn cell_value(raw: &str) -> Value {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if let Ok(n) = t.parse::<f64>() {
        return Value::Num(n);
    }
    Value::Str(raw.to_string())
}

fn compare(left: &Value, op: &str, right: &Value) -> bool {
    if let (Some(a), Some(b)) = (left.as_num(), right.as_num()) {
        return match op {
            "==" => (a - b).abs() < f64::EPSILON,
            "!=" => (a - b).abs() >= f64::EPSILON,
            ">" => a > b,
            ">=" => a >= b,
            "<" => a < b,
            "<=" => a <= b,
            _ => false,
        };
    }
    let a = left.as_str();
    let b = right.as_str();
    match op {
        "==" => a == b,
        "!=" => a != b,
        ">" => a > b,
        ">=" => a >= b,
        "<" => a < b,
        "<=" => a <= b,
        _ => false,
    }
}

fn arithmetic(left: &Value, op: &str, right: &Value) -> Result<Value, AppError> {
    if op == "+" {
        if matches!(left, Value::Str(_)) || matches!(right, Value::Str(_)) {
            return Ok(Value::Str(format!("{}{}", left.as_str(), right.as_str())));
        }
    }
    let a = left
        .as_num()
        .ok_or_else(|| AppError::BadRequest("opérande non numérique".into()))?;
    let b = right
        .as_num()
        .ok_or_else(|| AppError::BadRequest("opérande non numérique".into()))?;
    let n = match op {
        "+" => a + b,
        "-" => a - b,
        "*" => a * b,
        "/" => {
            if b == 0.0 {
                return Err(AppError::BadRequest("division par zéro".into()));
            }
            a / b
        }
        "%" => {
            if b == 0.0 {
                return Err(AppError::BadRequest("modulo par zéro".into()));
            }
            a % b
        }
        _ => return Err(AppError::BadRequest("opérateur inconnu".into())),
    };
    Ok(Value::Num(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn filter_compare() {
        let r = row(&[("quantite", "3"), ("statut", "OK")]);
        assert!(eval_bool("quantite > 0 && statut == \"OK\"", &r).unwrap());
        assert!(!eval_bool("quantite < 1", &r).unwrap());
    }

    #[test]
    fn filter_string_equality() {
        let r = row(&[("pays", "FR"), ("actif", "1")]);
        assert!(eval_bool("pays == \"FR\"", &r).unwrap());
        assert!(!eval_bool("pays == \"BE\"", &r).unwrap());
    }

    #[test]
    fn filter_or_and_parens() {
        let r = row(&[("score", "10"), ("ville", "Paris")]);
        assert!(eval_bool("(score >= 10) || ville == \"Lyon\"", &r).unwrap());
        assert!(!eval_bool("score < 5 && ville == \"Paris\"", &r).unwrap());
    }

    #[test]
    fn filter_missing_field_is_falsey() {
        let r = row(&[("a", "1")]);
        // Champ absent → valeur vide / 0 → comparaison fausse (pas d’erreur).
        assert!(!eval_bool("b > 0", &r).unwrap());
    }

    #[test]
    fn arithmetic_transform() {
        let r = row(&[("prix", "10")]);
        assert_eq!(eval_to_string("prix * 1.2", &r).unwrap(), "12");
    }
}

//! Mini-évaluateur d'expressions pour les conditions (T-043/T-044).
//!
//! Grammaire :
//! ```text
//! expr    := and ('||' and)*
//! and     := unary ('&&' unary)*
//! unary   := '!' unary | cmp
//! cmp     := operand (op operand)?        op ∈ {==, !=, >=, <=, >, <, ~=}
//! operand := '(' expr ')' | littéral | chemin
//! ```
//! Chemins : `row.champ.sous_champ` sur la ligne JSON courante.
//! Littéraux : nombres, chaînes ('…' ou "…"), true/false/null.
//! `~=` teste une regex sur la valeur convertie en chaîne.

use serde_json::Value;

pub fn eval(expr: &str, row: &Value) -> anyhow::Result<bool> {
    Ok(truthy(&eval_value(expr, row)?))
}

/// Évalue une expression et retourne sa valeur (utilisé par map pour les
/// champs calculés) : `row.prix * …` n'est pas supporté (pas d'arithmétique
/// en v1), mais chemins, littéraux, comparaisons et logique le sont.
pub fn eval_value(expr: &str, row: &Value) -> anyhow::Result<Value> {
    let tokens = tokenize(expr)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        row,
    };
    let value = parser.parse_or()?;
    if parser.pos != parser.tokens.len() {
        anyhow::bail!("expression invalide : jeton inattendu après la fin");
    }
    Ok(value)
}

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

fn tokenize(input: &str) -> anyhow::Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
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
                    anyhow::bail!("chaîne non terminée");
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
            '!' => {
                tokens.push(Token::Not);
                i += 1;
            }
            '>' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op(">="));
                i += 2;
            }
            '<' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op("<="));
                i += 2;
            }
            '>' => {
                tokens.push(Token::Op(">"));
                i += 1;
            }
            '<' => {
                tokens.push(Token::Op("<"));
                i += 1;
            }
            '~' if chars.get(i + 1) == Some(&'=') => {
                tokens.push(Token::Op("~="));
                i += 2;
            }
            c if c.is_ascii_digit() || c == '-' => {
                let start = i;
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                let num = text
                    .parse::<f64>()
                    .map_err(|_| anyhow::anyhow!("nombre invalide : {text}"))?;
                tokens.push(Token::Num(num));
            }
            c if c.is_alphanumeric() || c == '_' => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
                {
                    i += 1;
                }
                tokens.push(Token::Ident(chars[start..i].iter().collect()));
            }
            other => anyhow::bail!("caractère inattendu : {other}"),
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    row: &'a Value,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn parse_or(&mut self) -> anyhow::Result<Value> {
        let mut left = self.parse_and()?;
        while self.peek() == Some(&Token::Op("||")) {
            self.pos += 1;
            let right = self.parse_and()?;
            left = Value::Bool(truthy(&left) || truthy(&right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> anyhow::Result<Value> {
        let mut left = self.parse_unary()?;
        while self.peek() == Some(&Token::Op("&&")) {
            self.pos += 1;
            let right = self.parse_unary()?;
            left = Value::Bool(truthy(&left) && truthy(&right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> anyhow::Result<Value> {
        if self.peek() == Some(&Token::Not) {
            self.pos += 1;
            let value = self.parse_unary()?;
            return Ok(Value::Bool(!truthy(&value)));
        }
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> anyhow::Result<Value> {
        let left = self.parse_operand()?;
        let op = match self.peek() {
            Some(Token::Op(op)) if *op != "&&" && *op != "||" => *op,
            _ => return Ok(left),
        };
        self.pos += 1;
        let right = self.parse_operand()?;
        Ok(Value::Bool(compare(op, &left, &right)?))
    }

    fn parse_operand(&mut self) -> anyhow::Result<Value> {
        match self.tokens.get(self.pos).cloned() {
            Some(Token::LParen) => {
                self.pos += 1;
                let value = self.parse_or()?;
                if self.peek() != Some(&Token::RParen) {
                    anyhow::bail!("parenthèse fermante manquante");
                }
                self.pos += 1;
                Ok(value)
            }
            Some(Token::Num(n)) => {
                self.pos += 1;
                Ok(serde_json::json!(n))
            }
            Some(Token::Str(s)) => {
                self.pos += 1;
                Ok(Value::String(s))
            }
            Some(Token::Ident(ident)) => {
                self.pos += 1;
                match ident.as_str() {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    "null" => Ok(Value::Null),
                    _ => Ok(resolve_path(&ident, self.row)),
                }
            }
            other => anyhow::bail!("opérande attendu, trouvé {other:?}"),
        }
    }
}

/// Résout `row.a.b` dans la ligne. Chemin inconnu → null.
fn resolve_path(path: &str, row: &Value) -> Value {
    let mut parts = path.split('.');
    let root = parts.next().unwrap_or_default();
    if root != "row" {
        return Value::Null;
    }
    let mut current = row;
    for part in parts {
        match current.get(part) {
            Some(v) => current = v,
            None => return Value::Null,
        }
    }
    current.clone()
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(_) => true,
    }
}

fn compare(op: &str, left: &Value, right: &Value) -> anyhow::Result<bool> {
    match op {
        "==" => Ok(loose_eq(left, right)),
        "!=" => Ok(!loose_eq(left, right)),
        "~=" => {
            let pattern = right
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("~= attend une regex en chaîne"))?;
            let re =
                regex::Regex::new(pattern).map_err(|e| anyhow::anyhow!("regex invalide : {e}"))?;
            Ok(re.is_match(&as_string(left)))
        }
        ">" | "<" | ">=" | "<=" => {
            let ordering = match (as_number(left), as_number(right)) {
                (Some(l), Some(r)) => l.partial_cmp(&r),
                _ => as_string(left)
                    .partial_cmp(&as_string(right))
                    .map(Some)
                    .unwrap_or(None),
            };
            let Some(ord) = ordering else {
                return Ok(false);
            };
            Ok(match op {
                ">" => ord.is_gt(),
                "<" => ord.is_lt(),
                ">=" => ord.is_ge(),
                _ => ord.is_le(),
            })
        }
        other => anyhow::bail!("opérateur inconnu : {other}"),
    }
}

/// Égalité tolérante : 1 == 1.0, "120" == 120 (données CSV non typées).
fn loose_eq(left: &Value, right: &Value) -> bool {
    match (as_number(left), as_number(right)) {
        (Some(l), Some(r)) => l == r,
        _ => left == right,
    }
}

/// Nombre, avec coercition des chaînes numériques (valeurs issues de CSV).
fn as_number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn as_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row() -> Value {
        json!({ "name": "Ada", "age": 36, "email": "ada@example.com", "vip": true,
                "address": { "city": "Paris" } })
    }

    #[test]
    fn comparisons() {
        assert!(eval("row.age >= 18", &row()).unwrap());
        assert!(!eval("row.age < 18", &row()).unwrap());
        assert!(eval("row.name == 'Ada'", &row()).unwrap());
        assert!(eval("row.name != 'Bob'", &row()).unwrap());
    }

    #[test]
    fn logic_and_parens() {
        assert!(eval("row.age >= 18 && row.vip", &row()).unwrap());
        assert!(eval("row.age < 18 || row.name == 'Ada'", &row()).unwrap());
        assert!(eval("!(row.age < 18) && (row.vip || false)", &row()).unwrap());
    }

    #[test]
    fn nested_paths_and_missing() {
        assert!(eval("row.address.city == 'Paris'", &row()).unwrap());
        assert!(!eval("row.inconnu == 'x'", &row()).unwrap());
        assert!(eval("row.inconnu == null", &row()).unwrap());
    }

    #[test]
    fn regex_match() {
        assert!(eval("row.email ~= '^[a-z]+@'", &row()).unwrap());
        assert!(!eval("row.email ~= 'gmail'", &row()).unwrap());
        assert!(eval("row.email ~= '(", &row()).is_err());
    }

    #[test]
    fn numeric_loose_eq() {
        assert!(eval("row.age == 36.0", &row()).unwrap());
    }

    #[test]
    fn csv_string_coercion() {
        let r = json!({ "montant": "120" });
        assert!(eval("row.montant >= 50", &r).unwrap());
        assert!(eval("row.montant == 120", &r).unwrap());
        assert!(!eval("row.montant < 50", &r).unwrap());
    }

    #[test]
    fn invalid_expressions() {
        assert!(eval("row.age >=", &row()).is_err());
        assert!(eval("(row.age", &row()).is_err());
    }
}

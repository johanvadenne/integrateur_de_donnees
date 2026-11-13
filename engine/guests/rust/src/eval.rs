//! Évaluateur DSL Rust-like.

use std::collections::HashMap;

use crate::ast::{Block, Expr, ObjectEntry, Stmt};
use crate::value::Value;

#[derive(Debug)]
enum Flow {
    Value(Value),
    Return(Value),
}

pub struct Env {
    scopes: Vec<HashMap<String, Value>>,
}

impl Env {
    pub fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
        }
    }

    pub fn bind_root(&mut self, name: impl Into<String>, value: Value) {
        self.scopes[0].insert(name.into(), value);
    }

    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn get(&self, name: &str) -> Option<Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    fn set_local(&mut self, name: String, value: Value) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, value);
        }
    }
}

pub fn eval_expression(expr: &Expr, env: &mut Env) -> Result<Value, String> {
    match eval_expr(expr, env)? {
        Flow::Value(v) | Flow::Return(v) => Ok(v),
    }
}

pub fn eval_program(stmts: &[Stmt], env: &mut Env) -> Result<Value, String> {
    let mut last = Value::Null;
    for stmt in stmts {
        match eval_stmt(stmt, env)? {
            Flow::Return(v) => return Ok(v),
            Flow::Value(v) => last = v,
        }
    }
    Ok(last)
}

fn eval_stmt(stmt: &Stmt, env: &mut Env) -> Result<Flow, String> {
    match stmt {
        Stmt::Let { name, value } => {
            let v = eval_expression(value, env)?;
            env.set_local(name.clone(), v);
            Ok(Flow::Value(Value::Null))
        }
        Stmt::Return(expr) => Ok(Flow::Return(eval_expression(expr, env)?)),
        Stmt::Expr(expr) => Ok(Flow::Value(eval_expression(expr, env)?)),
    }
}

fn eval_block(block: &Block, env: &mut Env) -> Result<Flow, String> {
    env.push();
    let result = (|| {
        for stmt in &block.stmts {
            match eval_stmt(stmt, env)? {
                Flow::Return(v) => return Ok(Flow::Return(v)),
                Flow::Value(_) => {}
            }
        }
        if let Some(tail) = &block.tail {
            Ok(Flow::Value(eval_expression(tail, env)?))
        } else {
            Ok(Flow::Value(Value::Null))
        }
    })();
    env.pop();
    result
}

fn eval_expr(expr: &Expr, env: &mut Env) -> Result<Flow, String> {
    let value = match expr {
        Expr::Null => Value::Null,
        Expr::Bool(b) => Value::Bool(*b),
        Expr::Num(n) => Value::Num(*n),
        Expr::Str(s) => Value::Str(s.clone()),
        Expr::Ident(name) => env
            .get(name)
            .ok_or_else(|| format!("variable inconnue : {name}"))?,
        Expr::Unary { op, expr } => {
            let v = eval_expression(expr, env)?;
            match *op {
                "!" => Value::Bool(!v.as_bool()),
                "-" => {
                    let n = v
                        .as_num()
                        .ok_or_else(|| "négation : nombre attendu".to_string())?;
                    Value::Num(-n)
                }
                other => return Err(format!("opérateur unaire inconnu : {other}")),
            }
        }
        Expr::Binary { op, left, right } => {
            if *op == "&&" {
                let l = eval_expression(left, env)?;
                if !l.as_bool() {
                    Value::Bool(false)
                } else {
                    Value::Bool(eval_expression(right, env)?.as_bool())
                }
            } else if *op == "||" {
                let l = eval_expression(left, env)?;
                if l.as_bool() {
                    Value::Bool(true)
                } else {
                    Value::Bool(eval_expression(right, env)?.as_bool())
                }
            } else {
                let l = eval_expression(left, env)?;
                let r = eval_expression(right, env)?;
                eval_binary(op, &l, &r)?
            }
        }
        Expr::Field { object, name } => {
            let obj = eval_expression(object, env)?;
            obj.get_field(name)?
        }
        Expr::Index { object, index } => {
            let obj = eval_expression(object, env)?;
            let idx = eval_expression(index, env)?;
            obj.get_index(&idx)?
        }
        Expr::If {
            cond,
            then_block,
            else_block,
        } => {
            let c = eval_expression(cond, env)?;
            if c.as_bool() {
                match eval_block(then_block, env)? {
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                    Flow::Value(v) => v,
                }
            } else if let Some(eb) = else_block {
                match eval_block(eb, env)? {
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                    Flow::Value(v) => v,
                }
            } else {
                Value::Null
            }
        }
        Expr::Object(entries) => {
            let mut map = HashMap::new();
            for entry in entries {
                match entry {
                    ObjectEntry::Spread(e) => {
                        let v = eval_expression(e, env)?;
                        match v {
                            Value::Object(o) => {
                                for (k, val) in o {
                                    map.insert(k, val);
                                }
                            }
                            other => {
                                return Err(format!(
                                    "spread attend un objet, reçu {}",
                                    other.type_name()
                                ));
                            }
                        }
                    }
                    ObjectEntry::Field { key, value } => {
                        map.insert(key.clone(), eval_expression(value, env)?);
                    }
                }
            }
            Value::Object(map)
        }
        Expr::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(eval_expression(item, env)?);
            }
            Value::Array(out)
        }
    };
    Ok(Flow::Value(value))
}

fn eval_binary(op: &str, left: &Value, right: &Value) -> Result<Value, String> {
    match op {
        "==" => Ok(Value::Bool(values_equal(left, right))),
        "!=" => Ok(Value::Bool(!values_equal(left, right))),
        "<" | "<=" | ">" | ">=" => {
            if let (Some(a), Some(b)) = (left.as_num(), right.as_num()) {
                Ok(Value::Bool(match op {
                    "<" => a < b,
                    "<=" => a <= b,
                    ">" => a > b,
                    ">=" => a >= b,
                    _ => unreachable!(),
                }))
            } else {
                let a = left.as_str();
                let b = right.as_str();
                Ok(Value::Bool(match op {
                    "<" => a < b,
                    "<=" => a <= b,
                    ">" => a > b,
                    ">=" => a >= b,
                    _ => unreachable!(),
                }))
            }
        }
        "+" => {
            if let (Some(a), Some(b)) = (left.as_num(), right.as_num()) {
                Ok(Value::Num(a + b))
            } else {
                Ok(Value::Str(format!("{}{}", left.as_str(), right.as_str())))
            }
        }
        "-" | "*" | "/" | "%" => {
            let a = left
                .as_num()
                .ok_or_else(|| format!("op « {op} » : nombre attendu à gauche"))?;
            let b = right
                .as_num()
                .ok_or_else(|| format!("op « {op} » : nombre attendu à droite"))?;
            let n = match op {
                "-" => a - b,
                "*" => a * b,
                "/" => {
                    if b == 0.0 {
                        return Err("division par zéro".into());
                    }
                    a / b
                }
                "%" => {
                    if b == 0.0 {
                        return Err("modulo par zéro".into());
                    }
                    a % b
                }
                _ => unreachable!(),
            };
            Ok(Value::Num(n))
        }
        other => Err(format!("opérateur inconnu : {other}")),
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Num(x), Value::Num(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Num(x), Value::Str(y)) | (Value::Str(y), Value::Num(x)) => {
            y.trim().parse::<f64>().ok() == Some(*x)
        }
        (Value::Bool(x), Value::Str(y)) | (Value::Str(y), Value::Bool(x)) => {
            match y.trim().to_ascii_lowercase().as_str() {
                "true" | "1" => *x,
                "false" | "0" => !*x,
                _ => false,
            }
        }
        _ => a == b,
    }
}

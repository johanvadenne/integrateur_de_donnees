# Guest Rust — DSL BorderFlow (FT-25)

Interpréteur **Rust-like limité** compilé en `wasm32-wasip1`.  
Aucun appel à `rustc` à l’exécution : le code utilisateur est interprété dans
la sandbox Wasmtime (fuel + mémoire, WASI stdio only).

## Modes

| Mode | Entrée injectée | Sortie |
|------|-----------------|--------|
| `filter` | `row` / `input` | booléen (truthy → garder) |
| `row` | `row` / `input` | objet |
| `batch` | `rows` / `input` | tableau d’objets |

## Grammaire minimale

```
program   := stmt*
stmt      := "let" ident "=" expr ";"
           | "return" expr ";"
           | expr ";"

expr      := or
or        := and ( "||" and )*
and       := cmp ( "&&" cmp )*
cmp       := add ( ("=="|"!="|"<"|"<="|">"|">=") add )*
add       := mul ( ("+"|"-") mul )*
mul       := unary ( ("*"|"/"|"%") unary )*
unary     := ("!"|"-") unary | postfix
postfix   := primary ( "." ident | "[" expr "]" )*
primary   := number | string | true | false | null | ident
           | "(" expr ")" | if_expr | object | array

if_expr   := "if" expr block ( "else" ( block | if_expr ) )?
block     := "{" stmt* expr? "}"
object    := "{" ( "..." expr | (ident|string) ":" expr ) ("," ...)? "}"
array     := "[" ( expr ("," ...)? )? "]"
```

Commentaires : `// …` et `/* … */`.

## Exemples

Filtre :

```text
row.quantite > 0
```

```text
if row.statut == "OK" { true } else { false }
```

Script `row` :

```text
{ ...row, "total": row.q * row.prix }
```

```text
let n = row.n;
return { "n": n, "ok": true };
```

Script `batch` :

```text
return rows;
```

## Hors scope

Boucles `while`/`for`, fonctions utilisateur, macros, `unsafe`, accès FS/réseau,
crates externes, compilation `rustc` → WASM à la volée.

## Build

```bash
./engine/guests/build.sh
# → engine/assets/rust_runtime.wasm
```

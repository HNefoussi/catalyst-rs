# Catalyst-RS Roadmap

> The [README](README.md) documents the code that exists today. This file is the
> living plan for what comes next: phase scope, status, and an actionable
> [next step](#next-step).

Status legend: ✅ done · 🎯 active / next · ⏳ planned.

---

## Current status

**Phase 1 is complete, and the first slice of Phase 2 is implemented.** The
project can parse SQL with `sqlparser`, lower it into validated logical plans,
and build, inspect, print, and rewrite plans. The optimizer still has no
concrete rules.

What exists today:

- `catalyst-core`: `DataType`/`Field`/`Schema`, `Expr` (`Column`, `Literal`,
  `BinaryExpr`, `Alias`), `LogicalPlan` (`Scan`, `Filter`, `Project`), the
  `TreeNode` traversal/transform framework, plan formatting, and explicit
  errors.
- `catalyst-optimizer`: the `Rule` trait, `Optimizer`, `AppliedRule`, and
  `OptimizeResult`.
- `catalyst-sql`: `sqlparser` AST → `LogicalPlan` lowering, a table `Catalog`,
  and `Error`/`Result` types for parse, unsupported, and analysis failures.
- `catalyst-cli`: a runnable demo that parses SQL (or accepts a query as
  arguments), prints the plan, inspects it, and exercises the optimizer scaffold.
- Workspace tests, formatting, and lint checks.

What does **not** exist yet: concrete optimization rules, physical plans,
execution, and runtime statistics.

---

## Can phases 2 and 3 be swapped?

Yes. They are independent branches on top of Phase 1:

```text
Phase 1 (core) ──┬── Phase 2: SQL parsing and analysis  (via sqlparser + our lowering)
                 └── Phase 3: rule-based optimization
```

- The parser depends on `Expr`, `LogicalPlan`, `Schema`, and `Error` — all
  delivered in Phase 1.
- Rules depend on `LogicalPlan` and `TreeNode` — also delivered in Phase 1.
  Plans can come from the Rust API or from the parser, so rules work with
  either source.
- Phases 4–6 should come after both: they need a plan source and optimized
  plans.

We are doing parsing first to get an end-to-end `SQL → plan` path early, and
because analysis forces explicit decisions about aliases and column resolution
that rules later rely on. If you prefer rules first, swap the two sections
below and rewrite the [next step](#next-step); nothing else breaks.

---

## Phase overview

| Phase | Title | Status | Outcome |
| --- | --- | --- | --- |
| 1 | Foundation and core abstractions | ✅ | Core data structures, tree framework, optimizer scaffold, CLI demo |
| 2 | SQL parsing and analysis | 🎯 | SQL text → `sqlparser` AST → lowered and validated `LogicalPlan` |
| 3 | Rule-based optimization | ⏳ | Concrete Catalyst-inspired rules with rule-batch explain output |
| 4 | Physical planning | ⏳ | Logical plan → physical operators |
| 5 | Query execution | ⏳ | Iterator-based execution over in-memory data |
| 6 | Adaptive Query Execution | ⏳ | Runtime statistics and plan re-optimization |

---

## Phase 1 — Foundation and core abstractions ✅

Delivered:

- [x] Rust workspace with `catalyst-core`, `catalyst-optimizer`, and
      `catalyst-cli`.
- [x] Schema model: `Null`, `Boolean`, `Int32`, `Int64`, `Float64`, `Utf8`;
      qualified fields, nullability, strict column resolution, `project`,
      `join`, and `with_qualifier`.
- [x] Expression tree: literals, columns, aliases, and arithmetic/comparison/
      logical binary operators with precedence-aware printing, type inference,
      nullability inference, and column collection.
- [x] Logical plan tree: `Scan`, `Filter`, `Project` with derived schemas and
      validation.
- [x] Generic `TreeNode`: `foreach`, `collect`, `find`, `exists`,
      `map_children`, `transform_down`, and `transform_up`.
- [x] Human-readable plan printer and debug box tree.
- [x] Fixpoint optimizer scaffold (`Rule`, `Optimizer`, `AppliedRule`).
- [x] CLI demo and test coverage.

---

## Phase 2 — SQL parsing and analysis 🎯

**Goal:** accept SQL text and turn it into the same validated logical plans the
Rust API builds today.

**Approach:** use [`sqlparser`](https://docs.rs/sqlparser/latest/sqlparser/) for
lexing, parsing, and the AST; our code owns **lowering** and **analysis**.
`sqlparser` explicitly does no semantic analysis ("the parser does not
distinguish between expressions of different types"), so column resolution and
type checking remain ours.

**Dependency:** `sqlparser = "0.64"` belongs in the new `catalyst-sql` crate
only. `catalyst-core` stays dependency-free.

### Why a parser library instead of a handwritten parser

- Lexing, precedence, quoting, dialects, and source spans come for free.
- Parser errors are readable, and lowering errors can use AST spans.
- The project is about the optimizer, not about maintaining a SQL grammar.

### Work items

- [x] **Crate wiring.** `catalyst-sql` added to the workspace with a path
      dependency on `catalyst-core` and `sqlparser = "0.64"`.
- [x] **Parse entry point.** `Parser::parse_sql(&GenericDialect, sql)` requires
      exactly one statement and wraps `ParserError` in `catalyst_sql::Error`.
- [x] **Catalog.** `Catalog` maps table names to schemas; the CLI seeds it from
      `users_schema()`.
- [x] **Statement lowering.** `Statement::Query` → `SetExpr::Select`; other
      statements and set operations return explicit errors.
- [x] **Plan lowering.** `from` → `scan`, `selection` → `filter`,
      `projection` → `project`.
- [x] **Expression lowering.** Columns, qualified columns, literals, binary
      operators, and nested expressions are mapped; everything else returns
      `Error::Unsupported`.
- [x] **Wildcards.** `SELECT *` expands from the catalog schema.
- [x] **Analysis.** The scan schema is qualified with the table name, then
      `LogicalPlan::validate()` checks columns and types.
- [x] **CLI integration.** Default demo SQL plus an optional query passed as
      command-line arguments.
- [x] **Tests.** 15 integration tests plus a doctest covering lowering,
      analysis, and all error paths.
- [x] **Version policy.** Minor version pinned; lowering patterns use `..`
      where AST nodes gain fields.

### Follow-ups before Phase 2 is closed

- [ ] Table aliases (`FROM users u`) and qualified references through them.
- [ ] Explicit numeric-literal typing policy (currently: smallest type that
      fits).
- [ ] Span information for parser errors (`ParserError` in 0.64 carries a
      message only; lowering errors already use `Spanned`).
- [ ] Decide whether to add unary `NOT`/negation to core `Expr`.

### AST → `LogicalPlan` mapping

| `sqlparser::ast` | `catalyst_core` |
| --- | --- |
| `Statement::Query(Box<Query>)` → `Query.body: SetExpr::Select(Box<Select>)` | lowering entry point |
| `Select.from` → `TableWithJoins.relation` → `TableFactor::Table { name, .. }` | `LogicalPlan::scan(table, schema)` |
| `Select.selection: Option<Expr>` | `LogicalPlan::filter(lower_expr(predicate))` |
| `Select.projection: Vec<SelectItem>` → `UnnamedExpr` / `ExprWithAlias { expr, alias }` | `.project(vec![...])` / `expr.alias(alias.value)` |
| `Expr::Identifier(Ident { value, .. })` | `Expr::col(value)` |
| `Expr::CompoundIdentifier([table, col])` | `Expr::qualified_col(table, col)` |
| `Expr::Value(ValueWithSpan { value, .. })` | `Expr::lit(...)`: `Number` → Int32/Int64/Float64, `SingleQuotedString` → Utf8, `Boolean`, `Null` |
| `Expr::BinaryOp { left, op, right }` | `Expr::binary(lower(left), map_op(op), lower(right))` |
| `Expr::Nested(expr)` | recurse |
| any other variant | `Error::Unsupported` with the feature and span when available |

Operator mapping is a small `match`: `Plus`, `Minus`, `Multiply`, `Divide`,
`Modulo`, `Eq`, `NotEq`, `Lt`, `LtEq`, `Gt`, `GtEq`, `And`, `Or` all have direct
counterparts in `catalyst_core::BinaryOperator`. Precedence is handled by
`sqlparser`; our precedence-aware printer remains output-only.

### Caveats / out of scope for Phase 2

- `Expr` has no unary `NOT` or negation, so `NOT x` and `-1` must be rejected
  (or add variants to core in a later phase).
- The AST has ~60 expression variants plus JOIN, GROUP BY, ORDER BY, functions,
  casts, and subqueries. Reject them explicitly with errors that include spans
  when available.
- SQL numbers are untyped strings in the AST; lowering currently uses the
  smallest fitting type (`Int32` → `Int64` → `Float64`). Revisit that policy if
  needed.
- Choose one dialect (`GenericDialect` is the pragmatic default) and keep it
  consistent in tests.
- `sqlparser` evolves; recent releases added span fields, so destructure with
  `..` or use field access rather than exhaustive struct patterns.

### Acceptance criteria

- `SELECT name, age FROM users WHERE age > 25` produces a plan equal to the
  current API-built demo plan (`Project → Filter → Scan`).
- Invalid SQL returns a wrapped parser error instead of panicking; lowering
  errors include AST spans where available.
- Unknown columns and type mismatches are reported during analysis.
- Unsupported SQL features fail with an explicit error, not a wrong plan.
- `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D
  warnings`, and `cargo fmt --all -- --check` all pass.
- README status and this roadmap are updated as items complete.

---

## Phase 3 — Rule-based optimization ⏳

**Goal:** turn the optimizer scaffold into a real optimizer that rewrites
logical plans correctly and explainably. By this point plans can come from the
SQL parser **or** the Rust API; rules work with both.

### Work items

- [ ] **Constant folding.** Evaluate binary expressions whose operands are
      literals (`1 + 2`, `age > 3 AND true`, string concatenation if added).
      Handle `NULL`, division by zero, and numeric promotion safely.
- [ ] **Boolean simplification.** Apply identities such as `p AND true → p`,
      `p OR false → p`, `p AND false → false`, and `p OR true → true`.
- [ ] **Predicate pushdown.** Move `Filter` nodes closer to `Scan`, combining
      stacked filters with `AND`. Do not push a predicate through a `Project`
      that hides or renames a referenced column.
- [ ] **Projection pruning.** Collect required columns from the root down and
      drop unused `Project` expressions; narrow `Scan` schemas with
      `Schema::project`.
- [ ] **Rule batches and explain output.** Group rules into named batches and
      expose a readable trace of applied rules (the `AppliedRule` type already
      exists).
- [ ] **CLI integration.** Register the rules in `catalyst-cli` and print the
      plan before optimization, after optimization, and the applied rules.
- [ ] **Tests.** One test module per rule plus optimizer-level tests for
      fixpoint termination and idempotence.

### Suggested implementation order

1. Constant folding — self-contained, exercises expression `transform_up`.
2. Boolean simplification — reuses the expression rewriter.
3. Predicate pushdown — first rule that restructures the plan tree.
4. Projection pruning — depends on reliable column collection.
5. Explain output and CLI wiring — makes the earlier rules observable.

New rules belong in `crates/catalyst-optimizer/src/rules/`; expose them from
`crates/catalyst-optimizer/src/lib.rs` so the CLI and tests can use them.

### Acceptance criteria

- Every rule is deterministic and returns the input unchanged when it does not
  apply, so the fixpoint loop terminates.
- `LogicalPlan::validate()` succeeds both before and after optimization, for
  parsed plans and API-built plans alike.
- CLI output shows the before/after plans and the rules that fired.
- Verification commands from [Phase 2](#phase-2--sql-parsing-and-analysis)
  pass.

---

## Phase 4 — Physical planning ⏳

**Goal:** choose executable operators for an optimized logical plan.

- [ ] `PhysicalPlan` enum: scan, filter, projection, and later join/aggregate.
- [ ] Strategy selection and a simple cost model.
- [ ] Physical `EXPLAIN` output distinct from the logical plan printer.
- [ ] Tests covering strategy choices and plan shape.

---

## Phase 5 — Query execution ⏳

**Goal:** run a physical plan over in-memory tables.

- [ ] Row and/or columnar batch representation.
- [ ] Iterator-based scan, filter, and projection operators.
- [ ] End-to-end `SQL text → plan → rows` path in the CLI.
- [ ] Joins and aggregates once the operator set is stable.

---

## Phase 6 — Adaptive Query Execution ⏳

**Goal:** use runtime information to improve plans while a query runs.

- [ ] Collect row-count and selectivity statistics at operator boundaries.
- [ ] Re-optimize remaining plan fragments at checkpoints.
- [ ] Adaptive shuffle and join-strategy selection.
- [ ] Tests that compare static and adaptive plans.

---

## Next step

**The first Phase 2 slice is complete.** `catalyst-sql` parses one SQL statement
with `sqlparser`, lowers the supported `SELECT` subset into a validated
`LogicalPlan`, and the CLI prints the SQL text, plan, and output schema. The demo
query `SELECT name, age FROM users WHERE age > 25` produces the same
`Project → Filter → Scan` plan as the Rust API. See the completed
[Phase 2 work items](#phase-2--sql-parsing-and-analysis) for the full list.

Remaining work to close Phase 2:

1. [ ] Add table aliases (`FROM users u`) and qualified references through
       them.
2. [ ] Confirm the numeric-literal typing policy; today it is the smallest
       fitting type: `i32` → `i64` → `f64`.
3. [ ] Improve parser diagnostics: `ParserError` in `sqlparser` 0.64 carries a
       message only, while lowering errors already use `Spanned` locations.
4. [ ] Decide whether unary `NOT` and negation belong in core `Expr` or should
       remain unsupported.

After those follow-ups, start [Phase 3](#phase-3--rule-based-optimization).
Verification for this slice:

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

---

## Maintaining this roadmap

When a phase or item is completed:

1. Tick the checkbox in this file.
2. Update the phase overview table and the "Current status" summary.
3. Update the README so it always describes the code that exists today.
4. Point the README's [next step](README.md#roadmap-and-next-steps) here rather
   than duplicating task-level detail.

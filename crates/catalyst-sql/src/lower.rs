//! Lowering from `sqlparser`'s AST to `catalyst_core::LogicalPlan`.

use catalyst_core::{BinaryOperator as CoreBinaryOperator, Expr, Literal, LogicalPlan};
use sqlparser::ast::Spanned;
use sqlparser::ast::{
    BinaryOperator as SqlBinaryOperator, Expr as SqlExpr, GroupByExpr, Ident, Select, SelectItem,
    SetExpr, Statement, TableFactor, Value, ValueWithSpan,
};
use sqlparser::tokenizer::Span;

use crate::catalog::Catalog;
use crate::error::{Error, Location, Result};

/// Convert a parsed statement into a logical plan.
pub(crate) fn lower_statement(statement: &Statement, catalog: &Catalog) -> Result<LogicalPlan> {
    let Statement::Query(query) = statement else {
        return Err(Error::unsupported(format!("statement `{statement}`"), None));
    };

    reject_query_clauses(query)?;

    let SetExpr::Select(select) = query.body.as_ref() else {
        return Err(unsupported(
            "set operations (UNION, EXCEPT, INTERSECT)",
            query.as_ref(),
        ));
    };

    lower_select(select, catalog)
}

fn lower_select(select: &Select, catalog: &Catalog) -> Result<LogicalPlan> {
    reject_select_clauses(select)?;

    let mut from = select.from.iter();
    let first = from
        .next()
        .ok_or_else(|| unsupported("SELECT without a FROM clause", select))?;
    if from.next().is_some() {
        return Err(unsupported("multiple tables in FROM", select));
    }
    if !first.joins.is_empty() {
        return Err(unsupported("JOIN", select));
    }

    let table_name = match &first.relation {
        TableFactor::Table { name, .. } => {
            if name.0.len() != 1 {
                return Err(unsupported("schema-qualified table names", select));
            }
            match name.0[0].as_ident() {
                Some(ident) => ident.value.clone(),
                None => return Err(unsupported("function-based table names", select)),
            }
        }
        _ => return Err(unsupported("FROM sources other than a table", select)),
    };

    let schema = catalog
        .table(&table_name)
        .ok_or_else(|| Error::TableNotFound {
            name: table_name.clone(),
        })?;
    let qualified = schema.with_qualifier(table_name.clone());
    let mut plan = LogicalPlan::scan(table_name, qualified);

    if let Some(predicate) = &select.selection {
        plan = plan.filter(lower_expr(predicate)?);
    }

    let mut exprs = Vec::with_capacity(select.projection.len());
    for item in &select.projection {
        match item {
            SelectItem::UnnamedExpr(expr) => exprs.push(lower_expr(expr)?),
            SelectItem::ExprWithAlias { expr, alias } => {
                exprs.push(lower_expr(expr)?.alias(alias.value.clone()));
            }
            SelectItem::Wildcard(_) => {
                for field in schema.fields() {
                    exprs.push(Expr::col(field.name.clone()));
                }
            }
            SelectItem::ExprWithAliases { .. } => {
                return Err(unsupported("multiple aliases on one projection", item));
            }
            SelectItem::QualifiedWildcard(..) => {
                return Err(unsupported("qualified wildcard", item));
            }
        }
    }
    if exprs.is_empty() {
        return Err(unsupported("empty projection", select));
    }

    let plan = plan.project(exprs);
    plan.validate().map_err(Error::from)?;
    Ok(plan)
}

/// Lower a SQL expression into a `catalyst_core::Expr`.
///
/// Supported: column references (qualified and unqualified), literals, binary
/// operators, and parenthesized expressions. Everything else is reported as an
/// unsupported feature instead of being silently mis-planned.
pub(crate) fn lower_expr(expr: &SqlExpr) -> Result<Expr> {
    match expr {
        SqlExpr::Identifier(Ident { value, .. }) => Ok(Expr::col(value)),
        SqlExpr::CompoundIdentifier(parts) => {
            if parts.len() != 2 {
                return Err(unsupported(
                    "column references with more than two parts",
                    expr,
                ));
            }
            Ok(Expr::qualified_col(
                parts[0].value.clone(),
                parts[1].value.clone(),
            ))
        }
        SqlExpr::Value(value) => lower_value(value, expr),
        SqlExpr::BinaryOp { left, op, right } => {
            let left = lower_expr(left)?;
            let right = lower_expr(right)?;
            Ok(Expr::binary(left, lower_binary_op(op)?, right))
        }
        SqlExpr::Nested(inner) => lower_expr(inner),
        other => Err(unsupported(format!("expression `{other}`"), other)),
    }
}

fn lower_value(value: &ValueWithSpan, node: &SqlExpr) -> Result<Expr> {
    match &value.value {
        Value::Null => Ok(Expr::lit(Literal::Null)),
        Value::Boolean(value) => Ok(Expr::lit(*value)),
        Value::SingleQuotedString(value) => Ok(Expr::lit(value.clone())),
        Value::Number(raw, _) => lower_number(raw),
        other => Err(unsupported(format!("literal {other:?}"), node)),
    }
}

/// SQL numbers are untyped strings: use the smallest type that fits.
fn lower_number(raw: &str) -> Result<Expr> {
    let looks_integer = !raw.contains('.') && !raw.contains('e') && !raw.contains('E');

    if looks_integer {
        if let Ok(value) = raw.parse::<i32>() {
            return Ok(Expr::lit(value));
        }
        if let Ok(value) = raw.parse::<i64>() {
            return Ok(Expr::lit(value));
        }
    }

    if let Ok(value) = raw.parse::<f64>() {
        return Ok(Expr::lit(value));
    }

    Err(Error::unsupported(format!("numeric literal `{raw}`"), None))
}

fn lower_binary_op(op: &SqlBinaryOperator) -> Result<CoreBinaryOperator> {
    Ok(match op {
        SqlBinaryOperator::Plus => CoreBinaryOperator::Plus,
        SqlBinaryOperator::Minus => CoreBinaryOperator::Minus,
        SqlBinaryOperator::Multiply => CoreBinaryOperator::Multiply,
        SqlBinaryOperator::Divide => CoreBinaryOperator::Divide,
        SqlBinaryOperator::Modulo => CoreBinaryOperator::Modulo,
        SqlBinaryOperator::Eq => CoreBinaryOperator::Eq,
        SqlBinaryOperator::NotEq => CoreBinaryOperator::NotEq,
        SqlBinaryOperator::Lt => CoreBinaryOperator::Lt,
        SqlBinaryOperator::LtEq => CoreBinaryOperator::LtEq,
        SqlBinaryOperator::Gt => CoreBinaryOperator::Gt,
        SqlBinaryOperator::GtEq => CoreBinaryOperator::GtEq,
        SqlBinaryOperator::And => CoreBinaryOperator::And,
        SqlBinaryOperator::Or => CoreBinaryOperator::Or,
        other => return Err(Error::unsupported(format!("operator `{other}`"), None)),
    })
}

fn reject_query_clauses(query: &sqlparser::ast::Query) -> Result<()> {
    if query.with.is_some() {
        return Err(unsupported("WITH (CTEs)", query));
    }
    if query.order_by.is_some() {
        return Err(unsupported("ORDER BY", query));
    }
    if query.limit_clause.is_some() {
        return Err(unsupported("LIMIT / OFFSET", query));
    }
    if query.fetch.is_some() {
        return Err(unsupported("FETCH", query));
    }
    if !query.locks.is_empty() {
        return Err(unsupported("locking clauses", query));
    }
    Ok(())
}

fn reject_select_clauses(select: &Select) -> Result<()> {
    if select.distinct.is_some() {
        return Err(unsupported("SELECT DISTINCT", select));
    }
    if select.top.is_some() {
        return Err(unsupported("TOP", select));
    }
    if select.into.is_some() {
        return Err(unsupported("SELECT INTO", select));
    }
    if select.having.is_some() {
        return Err(unsupported("HAVING", select));
    }
    if !select.lateral_views.is_empty() {
        return Err(unsupported("LATERAL VIEW", select));
    }
    if select.qualify.is_some() {
        return Err(unsupported("QUALIFY", select));
    }
    if has_group_by(&select.group_by) {
        return Err(unsupported("GROUP BY", select));
    }
    Ok(())
}

fn has_group_by(group_by: &GroupByExpr) -> bool {
    match group_by {
        GroupByExpr::All(_) => true,
        GroupByExpr::Expressions(exprs, modifiers) => !exprs.is_empty() || !modifiers.is_empty(),
    }
}

fn location_of<T: Spanned + ?Sized>(node: &T) -> Option<Location> {
    let span = node.span();
    if span == Span::empty() {
        return None;
    }
    Some(Location {
        line: span.start.line,
        column: span.start.column,
    })
}

fn unsupported<T: Spanned + ?Sized>(feature: impl Into<String>, node: &T) -> Error {
    Error::unsupported(feature, location_of(node))
}

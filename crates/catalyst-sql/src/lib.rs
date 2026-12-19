//! # Catalyst-RS SQL
//!
//! SQL frontend for Catalyst-RS. [`sqlparser`] handles lexing, parsing, and the
//! AST; this crate lowers the AST into [`catalyst_core::LogicalPlan`] and
//! validates the result with the core analyzer.
//!
//! ```
//! use catalyst_core::{DataType, Field, LogicalPlan, Schema};
//! use catalyst_sql::{parse, Catalog};
//!
//! let schema = Schema::new(vec![
//!     Field::new("id", DataType::Int64),
//!     Field::new("name", DataType::Utf8),
//!     Field::new("age", DataType::Int32),
//! ]);
//! let catalog = Catalog::new().with_table("users", schema);
//!
//! let plan = parse("SELECT name FROM users WHERE age > 25", &catalog)?;
//! assert!(matches!(plan, LogicalPlan::Project(_)));
//! # Ok::<(), catalyst_sql::Error>(())
//! ```

mod catalog;
mod error;
mod lower;

pub use catalog::Catalog;
pub use error::{Error, Location, Result};

use catalyst_core::LogicalPlan;
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;

/// Parse one SQL statement and lower it into a validated logical plan.
///
/// Supported syntax for now: `SELECT <items> FROM <table> [WHERE <predicate>]`
/// with column references, literals, binary operators, aliases, and `*`.
/// Unsupported SQL is reported as [`Error::Unsupported`] rather than producing
/// an incorrect plan.
pub fn parse(sql: &str, catalog: &Catalog) -> Result<LogicalPlan> {
    let statements = Parser::parse_sql(&GenericDialect, sql)?;
    if statements.len() != 1 {
        return Err(Error::StatementCount {
            actual: statements.len(),
        });
    }

    lower::lower_statement(&statements[0], catalog)
}

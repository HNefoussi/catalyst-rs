use std::fmt;

use catalyst_core::Error as CoreError;
use sqlparser::parser::ParserError;

/// A source position reported by `sqlparser` spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub line: u64,
    pub column: u64,
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}, column {}", self.line, self.column)
    }
}

/// Errors produced while parsing SQL or lowering it to a logical plan.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The SQL text could not be parsed.
    Parse { message: String },
    /// The input did not contain exactly one SQL statement.
    StatementCount { actual: usize },
    /// Valid SQL that Catalyst-RS does not support yet.
    Unsupported {
        feature: String,
        location: Option<Location>,
    },
    /// A referenced table is missing from the catalog.
    TableNotFound { name: String },
    /// Plan construction or validation failed in `catalyst-core`.
    Plan(CoreError),
}

impl Error {
    pub fn parse(message: impl Into<String>) -> Self {
        Self::Parse {
            message: message.into(),
        }
    }

    pub fn unsupported(feature: impl Into<String>, location: Option<Location>) -> Self {
        Self::Unsupported {
            feature: feature.into(),
            location,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { message } => write!(f, "parse error: {message}"),
            Self::StatementCount { actual } => {
                write!(f, "expected exactly one SQL statement, found {actual}")
            }
            Self::Unsupported { feature, location } => {
                write!(f, "unsupported SQL feature: {feature}")?;
                match location {
                    Some(location) => write!(f, " at {location}"),
                    None => Ok(()),
                }
            }
            Self::TableNotFound { name } => write!(f, "table not found: {name}"),
            Self::Plan(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Plan(error) => Some(error),
            Self::Parse { .. }
            | Self::StatementCount { .. }
            | Self::Unsupported { .. }
            | Self::TableNotFound { .. } => None,
        }
    }
}

impl From<ParserError> for Error {
    fn from(error: ParserError) -> Self {
        Self::parse(error.to_string())
    }
}

impl From<CoreError> for Error {
    fn from(error: CoreError) -> Self {
        Self::Plan(error)
    }
}

/// Result alias used throughout the SQL crate.
pub type Result<T> = std::result::Result<T, Error>;

use std::collections::HashMap;

use catalyst_core::Schema;

/// A minimal in-memory catalog mapping table names to schemas.
///
/// This is the bridge between SQL identifiers and the schemas used by
/// `LogicalPlan::scan`. Real engines would look tables up in a catalog service;
/// for now a `HashMap` is enough to exercise lowering and analysis.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    tables: HashMap<String, Schema>,
}

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a table schema, replacing any existing entry.
    pub fn register(&mut self, name: impl Into<String>, schema: Schema) {
        self.tables.insert(name.into(), schema);
    }

    /// Builder-style variant of [`Catalog::register`].
    pub fn with_table(mut self, name: impl Into<String>, schema: Schema) -> Self {
        self.register(name, schema);
        self
    }

    pub fn table(&self, name: &str) -> Option<&Schema> {
        self.tables.get(name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.tables.contains_key(name)
    }
}

impl FromIterator<(String, Schema)> for Catalog {
    fn from_iter<T: IntoIterator<Item = (String, Schema)>>(iter: T) -> Self {
        Self {
            tables: iter.into_iter().collect(),
        }
    }
}

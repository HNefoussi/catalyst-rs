use catalyst_core::{DataType, Error as CoreError, Expr, Field, LogicalPlan, Schema};
use catalyst_sql::{parse, Catalog, Error};

fn users_schema() -> Schema {
    Schema::new(vec![
        Field::new("id", DataType::Int64).not_null(),
        Field::new("name", DataType::Utf8),
        Field::new("age", DataType::Int32),
    ])
}

fn catalog() -> Catalog {
    Catalog::new().with_table("users", users_schema())
}

#[test]
fn lowers_demo_query_to_the_api_built_plan() {
    let expected = LogicalPlan::scan("users", users_schema().with_qualifier("users"))
        .filter(Expr::col("age").gt(Expr::lit(25)))
        .project(vec![Expr::col("name"), Expr::col("age")]);

    let plan = parse("SELECT name, age FROM users WHERE age > 25", &catalog()).unwrap();

    assert_eq!(plan, expected);
    assert_eq!(
        plan.to_string(),
        "Project: [name, age]\n    |\nFilter: age > 25\n    |\nScan: users"
    );
    assert_eq!(
        plan.schema().unwrap().to_string(),
        "[name: Utf8, age: Int32]"
    );
}

#[test]
fn resolves_qualified_column_references() {
    let plan = parse("SELECT name FROM users WHERE users.age >= 25", &catalog()).unwrap();

    assert_eq!(
        plan.to_string(),
        "Project: [name]\n    |\nFilter: users.age >= 25\n    |\nScan: users"
    );
}

#[test]
fn expands_wildcard_from_the_catalog_schema() {
    let plan = parse("SELECT * FROM users", &catalog()).unwrap();

    assert_eq!(
        plan.to_string(),
        "Project: [id, name, age]\n    |\nScan: users"
    );
    assert_eq!(
        plan.schema().unwrap().to_string(),
        "[id: Int64, name: Utf8, age: Int32]"
    );
}

#[test]
fn lowers_aliases_arithmetic_and_parentheses() {
    let plan = parse("SELECT (age + 1) * 2 AS next_age FROM users", &catalog()).unwrap();

    assert_eq!(
        plan.to_string(),
        "Project: [(age + 1) * 2 AS next_age]\n    |\nScan: users"
    );
    assert_eq!(plan.schema().unwrap().to_string(), "[next_age: Int32]");
}

#[test]
fn lowers_boolean_predicates_and_string_literals() {
    let plan = parse(
        "SELECT name FROM users WHERE name = 'Alice' AND age < 30",
        &catalog(),
    )
    .unwrap();

    assert_eq!(
        plan.to_string(),
        "Project: [name]\n    |\nFilter: name = 'Alice' AND age < 30\n    |\nScan: users"
    );
}

#[test]
fn chooses_the_smallest_numeric_literal_type() {
    let plan = parse(
        "SELECT 7 AS small, 2147483648 AS big, 1.5 AS ratio FROM users",
        &catalog(),
    )
    .unwrap();

    assert_eq!(
        plan.schema().unwrap().to_string(),
        "[small: Int32, big: Int64, ratio: Float64]"
    );
}

#[test]
fn lowers_null_literals() {
    let plan = parse("SELECT NULL AS nothing FROM users", &catalog()).unwrap();

    assert_eq!(plan.schema().unwrap().to_string(), "[nothing: Null]");
}

#[test]
fn reports_unsupported_expressions() {
    let error = parse("SELECT LEFT(name, 2) FROM users", &catalog()).unwrap_err();

    assert!(matches!(error, Error::Unsupported { .. }));
    assert!(error.to_string().contains("unsupported SQL feature"));
}

#[test]
fn reports_unsupported_clauses() {
    let statements = [
        "SELECT DISTINCT name FROM users",
        "SELECT name FROM users GROUP BY name",
        "SELECT name FROM users ORDER BY name",
        "SELECT name FROM users LIMIT 1",
        "SELECT name FROM users, users",
        "SELECT name FROM users WHERE NOT (age > 25)",
        "SELECT name FROM users WHERE age IS NULL",
        "WITH recent AS (SELECT name FROM users) SELECT name FROM recent",
    ];

    for sql in statements {
        assert!(
            matches!(parse(sql, &catalog()), Err(Error::Unsupported { .. })),
            "expected an unsupported-feature error for: {sql}"
        );
    }
}

#[test]
fn reports_non_select_statements() {
    let error = parse("CREATE TABLE accounts (id INT)", &catalog()).unwrap_err();

    assert!(matches!(error, Error::Unsupported { .. }));
}

#[test]
fn reports_statement_count_errors() {
    assert_eq!(
        parse("", &catalog()).unwrap_err(),
        Error::StatementCount { actual: 0 }
    );
    assert_eq!(
        parse("SELECT name FROM users; SELECT age FROM users", &catalog()).unwrap_err(),
        Error::StatementCount { actual: 2 }
    );
}

#[test]
fn reports_syntax_errors_without_panicking() {
    let error = parse("SELCT name FROM users", &catalog()).unwrap_err();

    assert!(matches!(error, Error::Parse { .. }));
    assert!(error.to_string().contains("parse error"));
}

#[test]
fn reports_missing_tables() {
    let error = parse("SELECT name FROM accounts", &catalog()).unwrap_err();

    assert_eq!(
        error,
        Error::TableNotFound {
            name: "accounts".to_string()
        }
    );
}

#[test]
fn reports_analysis_errors_from_core() {
    let missing = parse("SELECT missing FROM users", &catalog()).unwrap_err();
    assert!(matches!(
        missing,
        Error::Plan(CoreError::ColumnNotFound { .. })
    ));

    let non_boolean = parse("SELECT name FROM users WHERE age", &catalog()).unwrap_err();
    assert!(matches!(
        non_boolean,
        Error::Plan(CoreError::TypeMismatch { .. })
    ));
}

#[test]
fn catalog_can_register_tables_imperatively() {
    let mut catalog = Catalog::new();
    catalog.register("users", users_schema());

    assert!(catalog.contains("users"));
    assert!(parse("SELECT name FROM users", &catalog).is_ok());
}

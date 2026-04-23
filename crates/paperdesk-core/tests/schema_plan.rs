use paperdesk_core::storage::schema::{
    initial_migration_sql, latest_schema_version, migrations, required_tables,
    INITIAL_MIGRATION_ID, MIGRATION_STRATEGY,
};

#[test]
fn initial_migration_covers_the_m1_minimal_table_set() {
    let sql = initial_migration_sql();

    for table in required_tables() {
        assert!(
            sql.contains(&format!("CREATE TABLE IF NOT EXISTS {}", table.name)),
            "expected migration to define table `{}`",
            table.name
        );
    }

    assert!(sql.contains("PRAGMA user_version = 1;"));
    assert!(MIGRATION_STRATEGY.contains("append-only"));
    assert_eq!(latest_schema_version(), 1);
    assert_eq!(migrations().len(), 1);
    assert_eq!(migrations()[0].id, INITIAL_MIGRATION_ID);
}

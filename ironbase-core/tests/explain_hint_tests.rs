// Tests for explain() and hint() functionality
use ironbase_core::DatabaseCore;
use serde_json::json;
use tempfile::TempDir;

#[test]
fn test_explain_with_index() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("users").unwrap();

    // Create index on age
    collection
        .create_index("age".to_string(), false, false)
        .unwrap();

    // Explain equality query - should use index
    let plan = collection.explain(&json!({"age": 25})).unwrap();

    // New explain format: chosenPlan contains the selected plan details
    let chosen = plan.get("chosenPlan").unwrap();
    assert_eq!(chosen.get("queryPlan").unwrap(), "IndexScan");
    assert_eq!(chosen.get("indexUsed").unwrap(), "users_age");
    assert_eq!(chosen.get("stage").unwrap(), "FETCH_WITH_INDEX");
    assert_eq!(chosen.get("indexType").unwrap(), "equality");

    // New fields
    assert!(plan.get("candidates").is_some());
    assert!(plan.get("selectionReason").is_some());
}

#[test]
fn test_explain_range_query() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("products").unwrap();

    // Create index on price
    collection
        .create_index("price".to_string(), false, false)
        .unwrap();

    // Explain range query - should use IndexRangeScan
    let plan = collection
        .explain(&json!({
            "price": {
                "$gte": 100,
                "$lt": 500
            }
        }))
        .unwrap();

    // New explain format: chosenPlan contains the selected plan details
    let chosen = plan.get("chosenPlan").unwrap();
    assert_eq!(chosen.get("queryPlan").unwrap(), "IndexRangeScan");
    assert_eq!(chosen.get("indexUsed").unwrap(), "products_price");
    assert_eq!(chosen.get("stage").unwrap(), "FETCH_WITH_INDEX");
    assert_eq!(chosen.get("indexType").unwrap(), "range");

    // Verify range details
    let range = chosen.get("range").unwrap();
    assert_eq!(range.get("inclusiveStart").unwrap(), true);
    assert_eq!(range.get("inclusiveEnd").unwrap(), false);
}

#[test]
fn test_explain_without_index() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("users").unwrap();

    // No index on name field
    // Explain query - should use CollectionScan
    let plan = collection.explain(&json!({"name": "Alice"})).unwrap();

    // New explain format: chosenPlan contains the selected plan details
    let chosen = plan.get("chosenPlan").unwrap();
    assert_eq!(chosen.get("queryPlan").unwrap(), "CollectionScan");
    assert_eq!(chosen.get("indexUsed").unwrap(), &json!(null));
    assert_eq!(chosen.get("stage").unwrap(), "FULL_SCAN");
    assert_eq!(chosen.get("estimatedCost").unwrap(), "O(n)");

    // Empty candidates when no index available
    assert_eq!(plan.get("candidateCount").unwrap(), 0);
}

#[test]
fn test_hint_forces_index_usage() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("users").unwrap();

    // Create index on age
    collection
        .create_index("age".to_string(), false, false)
        .unwrap();

    // Insert test data
    for i in 0..50 {
        let mut fields = std::collections::HashMap::new();
        fields.insert("name".to_string(), json!(format!("User{}", i)));
        fields.insert("age".to_string(), json!(i % 10)); // Ages 0-9, 5 docs each
        db.insert_one("users", fields).unwrap();
    }

    // Refresh collection reference after inserts
    let collection = db.collection("users").unwrap();

    // Query with hint
    let results = collection
        .find_with_hint(&json!({"age": 5}), "users_age")
        .unwrap();

    assert_eq!(results.len(), 5); // Should find all 5 docs with age=5
}

#[test]
fn test_hint_with_range_query() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("products").unwrap();

    // Create index on price
    collection
        .create_index("price".to_string(), false, false)
        .unwrap();

    // Insert test products
    for i in 0..20 {
        let mut fields = std::collections::HashMap::new();
        fields.insert("name".to_string(), json!(format!("Product{}", i)));
        fields.insert("price".to_string(), json!(i * 10));
        db.insert_one("products", fields).unwrap();
    }

    // Refresh collection reference after inserts
    let collection = db.collection("products").unwrap();

    // Range query with hint
    let results = collection
        .find_with_hint(
            &json!({
                "price": {
                    "$gte": 50,
                    "$lt": 150
                }
            }),
            "products_price",
        )
        .unwrap();

    assert_eq!(results.len(), 10); // Prices 50-140 (10 products)
}

#[test]
fn test_hint_invalid_index() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("users").unwrap();

    // Try to use non-existent index
    let result = collection.find_with_hint(&json!({"age": 25}), "nonexistent_index");

    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("not found"));
}

/// #325: as MongoDB, a hint the filter cannot use still answers the query
/// (it was an "Cannot use index" error): every matching document, also one
/// without the indexed field, which the index has no key for
#[test]
fn test_hint_wrong_field() {
    use ironbase_core::find_options::FindOptions;
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("users").unwrap();
    for doc in [
        json!({"name": "Alice", "age": 30}),
        json!({"name": "Bob", "age": 25}),
        json!({"name": "Alice"}),
    ] {
        db.insert_one("users", serde_json::from_value(doc).unwrap())
            .unwrap();
    }
    collection
        .create_index("age".to_string(), false, false)
        .unwrap();

    // The age index for a name query: both Alices, also the one without age
    let alices = collection
        .find_with_hint(&json!({"name": "Alice"}), "users_age")
        .unwrap();
    assert_eq!(alices.len(), 2);

    // Empty filter, sorted and limited, through the extended path
    let options = FindOptions::new()
        .with_sort(vec![("age".to_string(), -1)])
        .with_limit(2);
    let top = collection
        .find_with_hint_ext(&json!({}), "users_age", options)
        .unwrap();
    let ages: Vec<_> = top.iter().map(|d| d.get("age").cloned()).collect();
    assert_eq!(ages, vec![Some(json!(30)), Some(json!(25))]);
    assert_eq!(
        collection
            .find_with_hint_ext(&json!({}), "users_age", FindOptions::new())
            .unwrap()
            .len(),
        3
    );

    // The `_id` index answers too (it planned nothing before)
    assert_eq!(
        collection
            .find_with_hint(&json!({"name": "Bob"}), "users_id")
            .unwrap()
            .len(),
        1
    );

    // An unknown index is still an error
    let err = collection
        .find_with_hint_ext(&json!({}), "nonexistent_index", FindOptions::new())
        .unwrap_err();
    assert!(err.to_string().contains("not found"), "{err}");
}

#[test]
fn test_explain_and_hint_consistency() {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.mlite");

    let db = DatabaseCore::open(&db_path).unwrap();
    let collection = db.collection("users").unwrap();

    // Create index
    collection
        .create_index("age".to_string(), false, false)
        .unwrap();

    // Insert data
    for i in 0..10 {
        let mut fields = std::collections::HashMap::new();
        fields.insert("age".to_string(), json!(i));
        db.insert_one("users", fields).unwrap();
    }

    // Refresh collection reference after inserts
    let collection = db.collection("users").unwrap();

    let query = json!({"age": 5});

    // 1. Explain should show it will use index (new format)
    let plan = collection.explain(&query).unwrap();
    let chosen = plan.get("chosenPlan").unwrap();
    assert_eq!(chosen.get("queryPlan").unwrap(), "IndexScan");
    assert_eq!(chosen.get("indexUsed").unwrap(), "users_age");

    // 2. Normal find (auto index selection)
    let results_auto = collection.find(&query).unwrap();

    // 3. Hinted find (manual index selection)
    let results_hint = collection.find_with_hint(&query, "users_age").unwrap();

    // Both should return same results
    assert_eq!(results_auto.len(), results_hint.len());
    assert_eq!(results_auto.len(), 1);
}

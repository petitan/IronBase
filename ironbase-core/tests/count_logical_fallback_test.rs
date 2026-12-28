use std::collections::HashMap;

use ironbase_core::storage::MemoryStorage;
use ironbase_core::DatabaseCore;
use serde_json::json;

fn create_memory_db() -> (DatabaseCore<MemoryStorage>, String) {
    let db = DatabaseCore::<MemoryStorage>::open_memory().unwrap();
    let coll_name = "test".to_string();
    let _ = db.collection(&coll_name).unwrap();
    (db, coll_name)
}

#[test]
fn test_count_with_and_no_index_fallback() {
    let (db, coll_name) = create_memory_db();
    let collection = db.collection(&coll_name).unwrap();

    for i in 0..10 {
        db.insert_one(
            &coll_name,
            HashMap::from([
                (
                    "status".to_string(),
                    json!(if i % 2 == 0 { "active" } else { "inactive" }),
                ),
                ("value".to_string(), json!(i)),
            ]),
        )
        .unwrap();
    }

    // Only index on status; the value clause is not indexed
    collection
        .create_index("status".to_string(), false, false)
        .unwrap();

    let query = json!({
        "$and": [
            {"status": "active"},
            {"value": {"$gt": 3}}
        ]
    });

    let count = collection.count_documents(&query).unwrap();
    assert_eq!(count, 3);
}

/// Bounds of different types on one field (`{$gt: "", $gte: 0}`) match no
/// document. The planner kept only the tighter of `$gt`/`$gte` (or
/// `$lt`/`$lte`) and so dropped the other bound's type: the uncovered
/// count fast path counted the numeric range, `find` matched nothing
/// (found by `pbt_query_differential`).
#[test]
fn test_count_mixed_type_bounds_match_find() {
    let (db, coll_name) = create_memory_db();
    let collection = db.collection(&coll_name).unwrap();
    collection
        .create_index("o.y".to_string(), false, false)
        .unwrap();
    for value in [json!(0), json!(5), json!("m")] {
        db.insert_one(
            &coll_name,
            HashMap::from([("o".to_string(), json!({ "y": value }))]),
        )
        .unwrap();
    }

    for query in [
        json!({"o.y": {"$gt": "", "$gte": 0}}),
        json!({"$and": [{"o.y": {"$gt": ""}}, {"o.y": {"$gte": 0, "$lte": 10}}]}),
        json!({"o.y": {"$lt": "z", "$lte": 100}}),
        json!({"$and": [{"o.y": {"$lte": 100}}, {"o.y": {"$lt": "z"}}]}),
    ] {
        let found = collection.find(&query).unwrap().len() as u64;
        assert_eq!(found, 0, "find {query}");
        assert_eq!(
            collection.count_documents(&query).unwrap(),
            found,
            "count {query}"
        );
    }

    // One type per field still uses the index and counts right
    let numeric = json!({"o.y": {"$gt": 0, "$gte": 1}});
    assert_eq!(collection.count_documents(&numeric).unwrap(), 1);
    let strings = json!({"o.y": {"$gt": "a", "$gte": "b"}});
    assert_eq!(collection.count_documents(&strings).unwrap(), 1);
}

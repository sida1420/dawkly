//! Regression fixtures use frozen IDs and dates.
use dawkly_core::workspace::{Block, Schedule};
use serde_json::{from_value, Value};
fn reference() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/schedule/reference.json"
    ))
    .unwrap_or_else(|e| panic!("invalid reference fixture: {e}"))
}
#[test]
fn repeat_planning_and_editing() {
    let f = reference();
    for (i, c) in f["examples"].as_array().unwrap().iter().enumerate() {
        let mut schedule: Schedule = from_value(c["schedule"].clone()).unwrap();
        let source: Block = from_value(c["block"].clone()).unwrap();
        let mut serial = c["seed"].as_i64().unwrap();
        let plan = schedule.plan_repeat(
            &source,
            from_value(c["settings"].clone()).unwrap(),
            1,
            c["now"].as_i64().unwrap(),
            c["analyzed"].as_bool().unwrap(),
        );
        let starts = plan
            .as_ref()
            .map(|p| p.starts.as_slice())
            .unwrap_or_default();
        assert_eq!(c["starts"], serde_json::json!(starts), "preview {i}");
        if let Some(plan) = plan {
            schedule.save_repeat(plan, || {
                serial += 1;
                format!("id-{serial}")
            });
        }
        assert_eq!(
            schedule,
            from_value(c["result"].clone()).unwrap(),
            "save {i}"
        );
    }
}
#[test]
fn break_repeat_keeps_exceptions() {
    let f = reference();
    let mut schedule: Schedule = from_value(f["overrides"].clone()).unwrap();
    schedule.break_repeat(
        f["overrides"]["series"][0]["id"].as_str().unwrap(),
        f["breakAt"].as_i64().unwrap(),
    );
    assert_eq!(schedule, from_value(f["broken"].clone()).unwrap());
}
#[test]
fn recent_patterns() {
    for case in reference()["observed"].as_array().unwrap() {
        let data: Schedule = from_value(case["data"].clone()).unwrap();
        let suggestions = data.analyze(case["now"].as_i64().unwrap());
        assert_eq!(
            serde_json::to_value(suggestions).unwrap(),
            case["suggestions"]
        );
    }
}

#[test]
fn range_roundtrip_and_duplicate_suppression() {
    let f = reference();
    let schedule: Schedule = from_value(f["overrides"].clone()).unwrap();
    let day = f["day"].as_i64().unwrap();
    let file = schedule.export_range(day, day + 30, true).unwrap();
    assert_eq!(serde_json::to_value(&file).unwrap(), f["range"]);
    let original: Schedule = from_value(f["original"].clone()).unwrap();
    let mut n = 0;
    let plan = original
        .plan_import(&f["range"].to_string(), || {
            n += 1;
            n.to_string()
        })
        .unwrap();
    assert_eq!(
        plan.schedule,
        from_value(f["imported"]["schedule"].clone()).unwrap()
    );
    assert_eq!(
        plan.skipped,
        f["imported"]["skipped"].as_u64().unwrap() as usize
    );
    assert_eq!(
        plan.schedule
            .plan_import(&f["range"].to_string(), || panic!())
            .unwrap()
            .added,
        0
    );
    assert_eq!(
        schedule
            .plan_import(&f["range"].to_string(), || panic!())
            .unwrap()
            .added,
        0
    );
    let without = schedule.export_range(day, day + 30, false).unwrap();
    assert!(serde_json::to_value(without).unwrap()["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|b| b.get("note").is_none()));
}
#[test]
fn standalone_import_uses_the_validated_title() {
    let mut file = reference()["range"].clone();
    file["blocks"].as_array_mut().unwrap().truncate(1);
    file["blocks"][0]["standalone"] = true.into();
    file["blocks"][0]["activity"] = format!("{}Lab  ", " ".repeat(60)).into();
    let plan = Schedule::default()
        .plan_import(&file.to_string(), || "id".into())
        .unwrap();
    assert_eq!(
        plan.schedule.blocks[0].profile.title.as_deref(),
        Some("Lab")
    );
    assert!(plan.schedule.activities.is_empty());
}
#[test]
fn invalid_range_is_rejected_before_ids_or_changes() {
    let f = reference();
    let schedule = Schedule::default();
    for (key, v) in [
        ("start", "2026-02-30T10:00"),
        ("end", "2026-12-10T24:00"),
        ("activity", "  "),
        ("color", "#12"),
    ] {
        let mut bad = f["range"].clone();
        bad["blocks"][1][key] = Value::from(v);
        assert!(schedule.plan_import(&bad.to_string(), || panic!()).is_err());
    }
}
#[test]
fn activity_options() {
    let f = reference();
    let mut schedule = Schedule::default();
    schedule.activities = from_value(f["library"].clone()).unwrap();
    for case in f["searches"].as_array().unwrap() {
        let query = case["query"].as_str().unwrap();
        let picker = schedule.suggestions(query, &Default::default());
        let expected: Vec<_> = case["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            picker.options.iter().map(|o| o.name()).collect::<Vec<_>>(),
            expected,
            "{query}"
        );
        assert_eq!(
            picker.default.map_or(-1, |i| i as i64),
            case["defaultIndex"].as_i64().unwrap(),
            "{query}"
        );
    }
}
#[test]
fn copy_skips_unmoved_series() {
    let f = reference();
    let schedule: Schedule = from_value(f["overrides"].clone()).unwrap();
    let day = f["day"].as_i64().unwrap();
    let copies = schedule.copy_week(day + 14, |_| true, || "copy".into());
    let mut expected = f["copied"]["additions"].clone();
    for item in expected.as_array_mut().unwrap() {
        item["id"] = "copy".into();
    }
    assert_eq!(serde_json::to_value(copies.blocks).unwrap(), expected);
    assert_eq!(
        copies.skipped,
        f["copied"]["skipped"].as_u64().unwrap() as usize
    );
}

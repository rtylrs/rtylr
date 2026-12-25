use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn lists_attach_each_items_to_the_right_checklist() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in [
        "hr_onboarding_checklist_templates",
        "hr_onboarding_checklist_items",
        "hr_onboarding_employee_checklists",
        "hr_onboarding_employee_checklist_items",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    let repository = SqlxOnboardingRepository::new(pool);
    let template = |name: &str| CreateTemplateParams {
        name: name.to_string(),
        trigger_type: "onboarding".to_string(),
        ..Default::default()
    };
    let item = |title: &str, due_offset_days| CreateTemplateItemParams {
        title: title.to_string(),
        assignee_role: "employee".to_string(),
        due_offset_days,
        ..Default::default()
    };
    let second = repository
        .create_template(71, &template("B"))
        .await
        .unwrap();
    let first = repository
        .create_template(71, &template("A"))
        .await
        .unwrap();
    let empty = repository
        .create_template(71, &template("C"))
        .await
        .unwrap();
    for (template_id, title, days) in [
        (first.id, "late", 9),
        (second.id, "other", 1),
        (first.id, "early", 2),
    ] {
        repository
            .create_template_item(71, template_id, &item(title, days))
            .await
            .unwrap();
    }

    let titles = |templates: Vec<ChecklistTemplateRecord>| {
        templates
            .into_iter()
            .map(|template| {
                let items: Vec<_> = template.items.into_iter().map(|item| item.title).collect();
                (template.name, items.join(","))
            })
            .collect::<Vec<_>>()
    };
    let (templates, total) = repository.list_templates(71, 10, 0).await.unwrap();
    let expected = [("A", "early,late"), ("B", "other"), ("C", "")]
        .map(|(name, items)| (name.to_string(), items.to_string()));
    assert_eq!((titles(templates), total), (expected.to_vec(), 3));
    let (templates, total) = repository.list_templates(71, 1, 1).await.unwrap();
    assert_eq!((titles(templates), total), (vec![expected[1].clone()], 3));
    assert_eq!(repository.list_templates(72, 10, 0).await.unwrap().1, 0);

    let day = |day| NaiveDate::from_ymd_opt(2001, 1, day).unwrap();
    let started = repository
        .trigger_checklist(71, 5, first.id, day(1))
        .await
        .unwrap();
    let due: Vec<_> = started
        .items
        .iter()
        .map(|item| (item.due_date.as_str(), item.status.as_str()))
        .collect();
    assert_eq!(
        due,
        [("2001-01-03", "incomplete"), ("2001-01-10", "incomplete")]
    );
    let without_items = repository
        .trigger_checklist(71, 5, empty.id, day(2))
        .await
        .unwrap();
    assert!(without_items.items.is_empty());
    let (checklists, total) = repository
        .list_employee_checklists(71, 5, 10, 0)
        .await
        .unwrap();
    let found: Vec<_> = checklists
        .iter()
        .map(|checklist| (checklist.id, checklist.items.len()))
        .collect();
    assert_eq!(found, [(without_items.id, 0), (started.id, 2)]);
    assert_eq!(total, 2);
}

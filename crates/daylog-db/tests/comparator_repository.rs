use chrono::NaiveDate;
use daylog_db::comparator::ComparatorRepository;
use sqlx::PgPool;
use uuid::Uuid;

async fn insert_user(pool: &PgPool, nik: &str, name: &str) -> Uuid {
    sqlx::query_scalar!(
        "INSERT INTO users (nik, email, full_name) VALUES ($1, $2, $3) RETURNING id",
        nik,
        format!("{nik}@daylog.test"),
        name,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn comparator_repository_reads_subject_and_matrix_inputs(pool: PgPool) {
    let repo = ComparatorRepository::new(pool.clone());
    let alice = insert_user(&pool, "CMP-001", "Alice").await;
    let bob = insert_user(&pool, "CMP-002", "Bob").await;

    assert_eq!(
        repo.user_status(alice).await.unwrap().as_deref(),
        Some("active")
    );
    assert_eq!(repo.user_status(Uuid::new_v4()).await.unwrap(), None);
    assert!(repo.active_roles(alice).await.unwrap().is_empty());
    assert!(repo.active_team_ids(alice).await.unwrap().is_empty());
    assert!(repo.reporting_edges().await.unwrap().is_empty());
    assert!(repo.holidays().await.unwrap().is_empty());
    assert!(repo.active_team_memberships().await.unwrap().is_empty());

    let employees = repo.active_employees().await.unwrap();
    let names: Vec<&str> = employees.iter().map(|e| e.full_name.as_str()).collect();
    assert_eq!(names, vec!["Alice", "Bob"]);
    assert_eq!(employees[1].id, bob);

    let from = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let to = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    assert!(repo.diary_cells(from, to).await.unwrap().is_empty());
    assert!(repo.approved_leaves(from, to).await.unwrap().is_empty());
    assert!(repo.activity_counts(from, to).await.unwrap().is_empty());
    assert!(repo
        .team_branch_activities(from, to)
        .await
        .unwrap()
        .is_empty());
}

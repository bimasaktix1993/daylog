#![allow(dead_code)]

use axum::Router;
use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

/// Lightweight wrapper around a test database pool and optional Axum router.
pub struct TestApp {
    pub pool: PgPool,
    pub router: Option<Router>,
}

impl TestApp {
    pub fn new(pool: PgPool) -> Self {
        Self { pool, router: None }
    }

    pub fn with_router(mut self, router: Router) -> Self {
        self.router = Some(router);
        self
    }

    pub async fn seed_branch(&self, ext_id: &str, name: &str) -> Uuid {
        seed_branch(&self.pool, ext_id, name).await
    }

    pub async fn seed_dept(
        &self,
        ext_id: &str,
        name: &str,
        parent_branch_id: Option<Uuid>,
    ) -> Uuid {
        seed_dept(&self.pool, ext_id, name, parent_branch_id).await
    }

    pub async fn seed_user(&self, nik: &str, name: &str, email: &str) -> Uuid {
        seed_user(&self.pool, nik, name, email).await
    }

    pub async fn seed_user_in_branch(
        &self,
        nik: &str,
        name: &str,
        email: &str,
        branch_id: Uuid,
    ) -> Uuid {
        seed_user_in_branch(&self.pool, nik, name, email, branch_id).await
    }

    pub async fn seed_role(
        &self,
        user_id: Uuid,
        role_code: &str,
        scope_type: &str,
        target: Option<Uuid>,
    ) {
        seed_role(&self.pool, user_id, role_code, scope_type, target).await;
    }

    pub async fn seed_diary_entry(
        &self,
        owner_id: Uuid,
        entry_date: NaiveDate,
        status: &str,
        content_html: &str,
    ) -> Uuid {
        seed_diary_entry(&self.pool, owner_id, entry_date, status, content_html).await
    }
}

pub async fn seed_branch(pool: &PgPool, ext_id: &str, name: &str) -> Uuid {
    sqlx::query_scalar(
        r#"
        INSERT INTO organizational_units (external_id, name, type)
        VALUES ($1, $2, 'branch')
        ON CONFLICT (type, external_id) DO UPDATE SET name = EXCLUDED.name
        RETURNING id
        "#,
    )
    .bind(ext_id)
    .bind(name)
    .fetch_one(pool)
    .await
    .expect("seed branch")
}

pub async fn seed_dept(
    pool: &PgPool,
    ext_id: &str,
    name: &str,
    parent_branch_id: Option<Uuid>,
) -> Uuid {
    sqlx::query_scalar(
        r#"
        INSERT INTO organizational_units (external_id, name, type, parent_unit_id)
        VALUES ($1, $2, 'department', $3)
        ON CONFLICT (type, external_id) DO UPDATE SET
            name = EXCLUDED.name,
            parent_unit_id = EXCLUDED.parent_unit_id
        RETURNING id
        "#,
    )
    .bind(ext_id)
    .bind(name)
    .bind(parent_branch_id)
    .fetch_one(pool)
    .await
    .expect("seed department")
}

pub async fn seed_user(pool: &PgPool, nik: &str, name: &str, email: &str) -> Uuid {
    sqlx::query_scalar(
        r#"
        INSERT INTO users (nik, full_name, email, status)
        VALUES ($1, $2, $3, 'active')
        RETURNING id
        "#,
    )
    .bind(nik)
    .bind(name)
    .bind(email)
    .fetch_one(pool)
    .await
    .expect("seed user")
}

pub async fn seed_user_in_branch(
    pool: &PgPool,
    nik: &str,
    name: &str,
    email: &str,
    branch_id: Uuid,
) -> Uuid {
    let user_id = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO users (id, nik, full_name, email, status, primary_branch_id)
        VALUES ($1, $2, $3, $4, 'active', $5)
        "#,
    )
    .bind(user_id)
    .bind(nik)
    .bind(name)
    .bind(email)
    .bind(branch_id)
    .execute(pool)
    .await
    .expect("seed user in branch");
    user_id
}

pub async fn seed_role(
    pool: &PgPool,
    user_id: Uuid,
    role_code: &str,
    scope_type: &str,
    target: Option<Uuid>,
) {
    sqlx::query(
        r#"
        INSERT INTO user_roles (id, user_id, role_code, scope_type, scope_target_id, is_active)
        VALUES ($1, $2, $3, $4, $5, TRUE)
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(role_code)
    .bind(scope_type)
    .bind(target)
    .execute(pool)
    .await
    .expect("seed role");
}

pub async fn seed_diary_entry(
    pool: &PgPool,
    owner_id: Uuid,
    entry_date: NaiveDate,
    status: &str,
    content_html: &str,
) -> Uuid {
    let id = Uuid::new_v4();
    let published_at = if status == "published" || status == "locked" {
        Some(chrono::Utc::now())
    } else {
        None
    };
    sqlx::query(
        r#"
        INSERT INTO diary_entries (id, user_id, entry_date, status, content_html, version, published_at)
        VALUES ($1, $2, $3, $4, $5, 1, $6)
        "#,
    )
    .bind(id)
    .bind(owner_id)
    .bind(entry_date)
    .bind(status)
    .bind(content_html)
    .bind(published_at)
    .execute(pool)
    .await
    .expect("seed diary entry");
    id
}

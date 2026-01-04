use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::FromRow;
use std::net::SocketAddr;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Clone)]
struct AppState {
    pool: PgPool,
}

#[derive(Debug, Serialize, Deserialize)]
struct CreateCaseRequest {
    studyID: String,
    patientName: Option<String>,
    dob: Option<String>,
    mrn: Option<String>,
    #[serde(flatten)]
    extra: std::collections::HashMap<String, Value>,
}

#[derive(Debug, Serialize, Deserialize, FromRow)]
struct Case {
    id: i32,
    study_id: String,
    patient_name: Option<String>,
    dob: Option<String>,
    mrn: Option<String>,
    created_at: String,
    full_data: sqlx::types::Json<Value>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "standup2_db=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    // Run migrations
    sqlx::migrate!("./migrations").run(&pool).await?;

    let app_state = AppState { pool };

    let app = Router::new()
        .route("/api/cases", post(create_case).get(list_cases))
        .route("/api/cases/:id", get(get_case).put(update_case))
        .nest_service("/", ServeDir::new("public"))
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .with_state(app_state);

    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let addr = format!("0.0.0.0:{}", port).parse::<SocketAddr>()?;
    println!("listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn create_case(
    State(state): State<AppState>,
    Json(payload): Json<CreateCaseRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    // Reconstruct the full json object to store
    let mut full_map = payload.extra.clone();
    full_map.insert(
        "studyID".to_string(),
        Value::String(payload.studyID.clone()),
    );
    if let Some(ref val) = payload.patientName {
        full_map.insert("patientName".to_string(), Value::String(val.clone()));
    }
    if let Some(ref val) = payload.dob {
        full_map.insert("dob".to_string(), Value::String(val.clone()));
    }
    if let Some(ref val) = payload.mrn {
        full_map.insert("mrn".to_string(), Value::String(val.clone()));
    }

    let full_json = serde_json::to_value(full_map)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let row: (i32,) =
        sqlx::query_as("INSERT INTO cases (study_id, full_data) VALUES ($1, $2) RETURNING id")
            .bind(payload.studyID)
            .bind(sqlx::types::Json(full_json))
            .fetch_one(&state.pool)
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((StatusCode::CREATED, Json(row.0)))
}

async fn list_cases(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let cases = sqlx::query_as::<_, Case>(
        r#"
        SELECT 
            id, 
            study_id, 
            full_data->>'patientName' as patient_name,
            full_data->>'dob' as dob,
            full_data->>'mrn' as mrn,
            to_char(created_at, 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as created_at, 
            full_data
        FROM cases
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(cases))
}

async fn get_case(
    State(state): State<AppState>,
    Path(id): Path<i32>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let case = sqlx::query_as::<_, Case>(
        r#"
        SELECT 
            id, 
            study_id, 
            full_data->>'patientName' as patient_name,
            full_data->>'dob' as dob,
            full_data->>'mrn' as mrn,
            to_char(created_at, 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as created_at, 
            full_data
        FROM cases
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    match case {
        Some(c) => Ok(Json(c)),
        None => Err((StatusCode::NOT_FOUND, "Case not found".to_string())),
    }
}

async fn update_case(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Json(payload): Json<CreateCaseRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut full_map = payload.extra.clone();
    full_map.insert(
        "studyID".to_string(),
        Value::String(payload.studyID.clone()),
    );
    if let Some(ref val) = payload.patientName {
        full_map.insert("patientName".to_string(), Value::String(val.clone()));
    }
    if let Some(ref val) = payload.dob {
        full_map.insert("dob".to_string(), Value::String(val.clone()));
    }
    if let Some(ref val) = payload.mrn {
        full_map.insert("mrn".to_string(), Value::String(val.clone()));
    }

    let full_json = serde_json::to_value(full_map)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let result = sqlx::query(
        r#"
        UPDATE cases 
        SET study_id = $1, full_data = $2
        WHERE id = $3
        "#,
    )
    .bind(payload.studyID)
    .bind(sqlx::types::Json(full_json))
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Case not found".to_string()));
    }

    Ok(StatusCode::OK)
}

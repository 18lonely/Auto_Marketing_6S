mod messenger_test;
mod meta;
mod sessions;

use crate::messenger::dispatch::approval::{Decision, DecisionResult, decide};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{MySqlPool, Row};

pub fn router(pool: MySqlPool) -> Router {
    let dist = std::env::var_os("AUTOMARKETING_FRONTEND_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("frontend/dist"));
    Router::new()
        .route_service(
            "/approvals/{id}",
            tower_http::services::ServeFile::new(dist.join("index.html")),
        )
        .route_service("/messenger/tests", tower_http::services::ServeFile::new(dist.join("index.html")))
        .route("/api/v1/messenger/test-pages", get(messenger_test::pages))
        .route("/api/v1/pages/{id}/messenger/tests", post(messenger_test::run))
        .nest_service(
            "/assets",
            tower_http::services::ServeDir::new(dist.join("assets")),
        )
        .route("/api/v1/sessions", post(sessions::login))
        .route(
            "/api/v1/sessions/current",
            get(sessions::current).delete(sessions::logout),
        )
        .route("/api/v1/approvals/{id}", get(preview))
        .route("/api/v1/approvals/{id}/decisions", post(decision))
        .layer(DefaultBodyLimit::max(16384))
        .route("/webhooks/meta",get(meta::verify).post(meta::receive).layer(DefaultBodyLimit::max(2*1024*1024)))
        .layer(axum::middleware::map_response(
            |axum::extract::OriginalUri(uri): axum::extract::OriginalUri, mut res: Response| async move {
                let cache = if (res.status().is_success() || res.status() == StatusCode::NOT_MODIFIED) && versioned_asset(uri.path()) {
                    "public, max-age=31536000, immutable"
                } else { "no-store" };
                res.headers_mut()
                    .insert(header::CACHE_CONTROL, cache.parse().unwrap());
                res.headers_mut().insert(header::REFERRER_POLICY,"no-referrer".parse().unwrap());
                res.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
                    "default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'".parse().unwrap());
                res
            },
        ))
        .with_state(pool)
}

fn versioned_asset(path: &str) -> bool {
    let Some(file) = path.strip_prefix("/assets/index-") else {
        return false;
    };
    let Some(hash) = file
        .strip_suffix(".js")
        .or_else(|| file.strip_suffix(".css"))
    else {
        return false;
    };
    hash.len() == 8
        && hash
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

struct ApiError(StatusCode, &'static str, &'static str);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(json!({"error":{"code":self.1,"message":self.2}})),
        )
            .into_response()
    }
}
impl From<sqlx::Error> for ApiError {
    fn from(_: sqlx::Error) -> Self {
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "database_error",
            "Database operation failed",
        )
    }
}
impl From<JsonRejection> for ApiError {
    fn from(e: JsonRejection) -> Self {
        Self(e.status(), "invalid_request", "Invalid JSON request")
    }
}

const DENIED: ApiError = ApiError(StatusCode::FORBIDDEN, "forbidden", "Permission denied");
async fn preview(
    State(db): State<MySqlPool>,
    Path(id): Path<u64>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let mut tx = db.begin().await?;
    let session = sessions::authenticate(&mut tx, &headers, false).await?;
    let row=sqlx::query("SELECT a.id,a.revision,a.status,DATE_FORMAT(a.expires_at,'%Y-%m-%dT%H:%i:%s.%fZ') AS expires_at,
        CAST(a.content_snapshot->>'$.text' AS CHAR CHARACTER SET utf8mb4) AS body,p.meta_page_id,c.id AS conversation
        FROM approvals a JOIN run_steps s ON s.id=a.step_id AND s.action='messenger_reply' AND s.revision=a.revision
        JOIN runs r ON r.id=s.run_id JOIN workflows w ON w.id=r.workflow_id AND w.approver_id=a.approver_id
        JOIN pages p ON p.id=w.page_id AND p.meta_page_id=a.content_snapshot->>'$.draft.page'
        JOIN messenger_conversations c ON c.page_id=p.id AND c.id=CAST(a.content_snapshot->>'$.draft.conversation' AS UNSIGNED)
        LEFT JOIN resource_grants g ON g.page_id=p.id AND g.grantee_id=a.approver_id AND g.permission='approve'
        WHERE a.id=? AND a.approver_id=? AND (p.owner_id=a.approver_id OR g.id IS NOT NULL)")
        .bind(id).bind(session.user_id).fetch_optional(tx.as_mut()).await?
        .ok_or(ApiError(StatusCode::NOT_FOUND,"not_found","Approval unavailable"))?;
    let result = json!({"id":id,"revision":row.try_get::<u32,_>("revision")?,"status":row.try_get::<String,_>("status")?,
        "expires_at":row.try_get::<String,_>("expires_at")?,"text":row.try_get::<String,_>("body")?,
        "page":row.try_get::<String,_>("meta_page_id")?,"conversation_id":row.try_get::<u64,_>("conversation")?});
    tx.commit().await?;
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    decision: Decision,
    revision: u32,
    token: String,
}
async fn decision(
    State(db): State<MySqlPool>,
    Path(id): Path<u64>,
    headers: HeaderMap,
    body: Result<Json<Choice>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let mut tx = db.begin().await?;
    let session = sessions::authenticate(&mut tx, &headers, true).await?;
    let Json(choice) = body?;
    let mut secret = [0; 32];
    hex::decode_to_slice(choice.token, &mut secret).map_err(|_| DENIED)?;
    let status = match decide(
        &mut tx,
        id,
        session.user_id,
        &secret,
        Some(choice.revision),
        choice.decision,
    )
    .await?
    {
        DecisionResult::Created => StatusCode::CREATED,
        DecisionResult::Replayed => StatusCode::OK,
        DecisionResult::Denied => return Err(DENIED),
        DecisionResult::Conflict => {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "approval_conflict",
                "Approval or revision is no longer available for this decision",
            ));
        }
    };
    tx.commit().await?;
    Ok((status, Json(json!({"id":id,"revision":choice.revision}))))
}

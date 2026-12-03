use super::*;
use crate::messenger::assessment::{Assessment, prepare};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sample {
    question: String,
    #[serde(default)]
    context: String,
}

pub(super) async fn pages(
    State(db): State<MySqlPool>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let mut tx = db.begin().await?;
    let user = sessions::authenticate(&mut tx, &headers, false)
        .await?
        .user_id;
    let rows = sqlx::query(
        "SELECT p.id,p.name,a.name AS agent FROM pages p
        JOIN messenger_routes rt ON rt.page_id=p.id JOIN agents a ON a.id=rt.agent_id
        LEFT JOIN resource_grants g ON g.page_id=p.id AND g.grantee_id=? AND g.permission='test'
        WHERE p.owner_id=? OR g.id IS NOT NULL ORDER BY p.name,p.id",
    )
    .bind(user)
    .bind(user)
    .fetch_all(tx.as_mut())
    .await?;
    let pages = rows
        .iter()
        .map(|r| {
            Ok(json!({"id":r.try_get::<u64,_>("id")?.to_string(),
        "name":r.try_get::<String,_>("name")?, "agent":r.try_get::<String,_>("agent")?}))
        })
        .collect::<sqlx::Result<Vec<_>>>()?;
    tx.commit().await?;
    Ok(Json(json!(pages)))
}

pub(super) async fn run(
    State(db): State<MySqlPool>,
    Path(page): Path<u64>,
    headers: HeaderMap,
    sample: Result<Json<Sample>, JsonRejection>,
) -> Result<Json<Assessment>, ApiError> {
    let mut tx = authorized(&db, &headers, page).await?;
    let Json(sample) = sample?;
    if sample.question.trim().is_empty() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "empty_question",
            "Question is required",
        ));
    }
    let prepared = prepare(&mut tx, page, None, &sample.question, &sample.context)
        .await?
        .ok_or(ApiError(
            StatusCode::CONFLICT,
            "agent_unavailable",
            "No routed agent revision",
        ))?;
    tx.commit().await?;
    if prepared.inference.is_none() {
        return Ok(Json(prepared.assessment));
    }
    let outcome = prepared.generate(&sample.question, &sample.context).await;
    let mut tx = authorized(&db, &headers, page).await?;
    let latest = prepare(&mut tx, page, None, &sample.question, &sample.context).await?;
    if latest.as_ref() != Some(&prepared) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "assessment_changed",
            "Sources or revision changed during inference",
        ));
    }
    tx.commit().await?;
    Ok(Json(prepared.finish(outcome)))
}

async fn authorized(
    db: &MySqlPool,
    headers: &HeaderMap,
    page: u64,
) -> Result<sqlx::Transaction<'static, sqlx::MySql>, ApiError> {
    let mut tx = db.begin().await?;
    let user = sessions::authenticate(&mut tx, headers, true)
        .await?
        .user_id;
    let allowed = sqlx::query(
        "SELECT p.id FROM pages p LEFT JOIN resource_grants g
        ON g.page_id=p.id AND g.grantee_id=? AND g.permission='test'
        WHERE p.id=? AND (p.owner_id=? OR g.id IS NOT NULL) FOR SHARE",
    )
    .bind(user)
    .bind(page)
    .bind(user)
    .fetch_optional(tx.as_mut())
    .await?;
    if allowed.is_none() {
        return Err(DENIED);
    }
    Ok(tx)
}

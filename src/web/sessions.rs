use super::*;
use argon2::{Argon2, PasswordHash, PasswordVerifier};
use hmac::{Hmac, Mac};
use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};
use sqlx::{MySql, Transaction};
use tokio::sync::Semaphore;

const UNAUTHORIZED: ApiError = ApiError(
    StatusCode::UNAUTHORIZED,
    "unauthorized",
    "Invalid credentials or session",
);
const COOKIE: &str = "__Host-automarketing";
static PASSWORD_JOBS: Semaphore = Semaphore::const_new(4);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Credentials {
    email: String,
    password: String,
}

pub(super) async fn login(
    State(db): State<MySqlPool>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(credentials) = body?;
    let mut tx = db.begin().await?;
    let row = sqlx::query("SELECT id,password_hash FROM users WHERE email=?")
        .bind(&credentials.email)
        .fetch_optional(tx.as_mut())
        .await?;
    let user = row
        .as_ref()
        .map(|r| r.try_get::<u64, _>("id"))
        .transpose()?;
    // Bound the storage used by unknown addresses separately from real accounts.
    let bucket = match user {
        Some(id) => id,
        None => {
            let digest = Sha256::digest(credentials.email.as_bytes());
            u64::from(u16::from_be_bytes([digest[0], digest[1]]))
        }
    };
    sqlx::query("INSERT INTO login_windows(known_account,bucket,window_start,attempts) VALUES(?,?,UTC_TIMESTAMP(),1)
        ON DUPLICATE KEY UPDATE
        attempts=IF(window_start <= UTC_TIMESTAMP()-INTERVAL 1 MINUTE,1,LEAST(attempts+1,11)),
        window_start=IF(window_start <= UTC_TIMESTAMP()-INTERVAL 1 MINUTE,UTC_TIMESTAMP(),window_start)")
        .bind(user.is_some()).bind(bucket).execute(tx.as_mut()).await?;
    let attempts: u8 =
        sqlx::query_scalar("SELECT attempts FROM login_windows WHERE known_account=? AND bucket=?")
            .bind(user.is_some())
            .bind(bucket)
            .fetch_one(tx.as_mut())
            .await?;
    tx.commit().await?;
    if attempts > 10 {
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "login_limit",
            "Try again later",
        ));
    }
    // Run the same password verification for an unregistered email.
    let hash=row.map(|r|r.try_get::<String,_>("password_hash")).transpose()?.unwrap_or_else(||
        "$argon2id$v=19$m=19456,t=2,p=1$YXV0b21hcmtldGluZw$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_owned());
    let permit = PASSWORD_JOBS
        .try_acquire()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "busy", "Try again later"))?;
    let valid = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        PasswordHash::new(&hash).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(credentials.password.as_bytes(), &parsed)
                .is_ok()
        })
    })
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "verification_error",
            "Login unavailable",
        )
    })?;
    let user = user.filter(|_| valid).ok_or(UNAUTHORIZED)?;
    let mut token = [0; 32];
    OsRng.try_fill_bytes(&mut token).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "session_error",
            "Login unavailable",
        )
    })?;
    sqlx::query("INSERT INTO sessions(user_id,token_hash,expires_at) VALUES(?,?,UTC_TIMESTAMP(6)+INTERVAL 8 HOUR)")
        .bind(user).bind(Sha256::digest(token).as_slice()).execute(&db).await?;
    let cookie = format!(
        "{COOKIE}={}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=28800",
        hex::encode(token)
    );
    Ok((
        StatusCode::CREATED,
        [(header::SET_COOKIE, cookie)],
        Json(json!({"user_id":user})),
    )
        .into_response())
}

pub(super) struct Session {
    pub user_id: u64,
    id: u64,
    email: String,
    role: String,
    csrf: String,
}

pub(super) async fn authenticate(
    tx: &mut Transaction<'_, MySql>,
    headers: &HeaderMap,
    write: bool,
) -> Result<Session, ApiError> {
    let mut cookies = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .filter(|(k, _)| *k == COOKIE);
    let (_, value) = cookies.next().ok_or(UNAUTHORIZED)?;
    if cookies.next().is_some() {
        return Err(UNAUTHORIZED);
    }
    let mut token = [0; 32];
    hex::decode_to_slice(value, &mut token).map_err(|_| UNAUTHORIZED)?;
    let row = sqlx::query(
        "SELECT s.id,s.user_id,u.email,u.role FROM sessions s JOIN users u ON u.id=s.user_id
        WHERE s.token_hash=? AND s.revoked_at IS NULL AND s.expires_at>UTC_TIMESTAMP(6) FOR UPDATE",
    )
    .bind(Sha256::digest(token).as_slice())
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(UNAUTHORIZED)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&token).expect("HMAC accepts a 32-byte key");
    mac.update(b"automarketing:csrf:v1");
    if write {
        let mut supplied = [0; 32];
        let value = headers.get("x-csrf-token").ok_or(DENIED)?;
        hex::decode_to_slice(value.as_bytes(), &mut supplied).map_err(|_| DENIED)?;
        mac.clone().verify_slice(&supplied).map_err(|_| DENIED)?;
    }
    Ok(Session {
        user_id: row.try_get("user_id")?,
        id: row.try_get("id")?,
        email: row.try_get("email")?,
        role: row.try_get("role")?,
        csrf: hex::encode(mac.finalize().into_bytes()),
    })
}
pub(super) async fn current(
    State(db): State<MySqlPool>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let mut tx = db.begin().await?;
    let session = authenticate(&mut tx, &headers, false).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"user":{"id":session.user_id,"email":session.email,"role":session.role},"csrf_token":session.csrf}),
    ))
}
pub(super) async fn logout(
    State(db): State<MySqlPool>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let mut tx = db.begin().await?;
    let session = authenticate(&mut tx, &headers, true).await?;
    sqlx::query("UPDATE sessions SET revoked_at=UTC_TIMESTAMP(6) WHERE id=?")
        .bind(session.id)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(
            header::SET_COOKIE,
            format!("{COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=0"),
        )],
    )
        .into_response())
}

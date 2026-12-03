-- AutoMarketing | MySQL 8.0.16+ | Khởi tạo trong database trống đã chọn.
-- Lưu thời gian UTC. Mỗi kết nối ứng dụng cũng đặt time_zone = '+00:00'.
SET time_zone = '+00:00';

CREATE TABLE users (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    email VARCHAR(255) NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    role ENUM('admin','member') NOT NULL,
    zalo_chat_ref VARCHAR(255),
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    UNIQUE (email)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE invitations (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    email VARCHAR(255) NOT NULL,
    invited_by BIGINT UNSIGNED NOT NULL,
    token_hash BINARY(32) NOT NULL,
    expires_at DATETIME(6) NOT NULL,
    status ENUM('pending','used','expired','revoked') NOT NULL,
    activated_user_id BIGINT UNSIGNED,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    pending_email VARCHAR(255) GENERATED ALWAYS AS (CASE WHEN status = 'pending' THEN email END) STORED,
    PRIMARY KEY (id),
    FOREIGN KEY (invited_by) REFERENCES users (id),
    FOREIGN KEY (activated_user_id) REFERENCES users (id),
    UNIQUE (token_hash),
    UNIQUE (pending_email)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE login_windows (
    known_account BOOLEAN NOT NULL,
    bucket BIGINT UNSIGNED NOT NULL,
    window_start DATETIME NOT NULL,
    attempts TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (known_account, bucket)
) ENGINE=InnoDB;

CREATE TABLE sessions (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    user_id BIGINT UNSIGNED NOT NULL,
    token_hash BINARY(32) NOT NULL,
    expires_at DATETIME(6) NOT NULL,
    revoked_at DATETIME(6),
    PRIMARY KEY (id),
    FOREIGN KEY (user_id) REFERENCES users (id),
    UNIQUE (token_hash)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE profiles (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    owner_id BIGINT UNSIGNED NOT NULL,
    name VARCHAR(255) NOT NULL,
    data_dir VARCHAR(255) NOT NULL,
    credentials_ref VARCHAR(255) NOT NULL,
    status ENUM('new','ready','verification_required','error') NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY (owner_id) REFERENCES users (id),
    UNIQUE (data_dir)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE pages (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    owner_id BIGINT UNSIGNED NOT NULL,
    name VARCHAR(255) NOT NULL,
    meta_page_id VARCHAR(255) NOT NULL,
    official_name VARCHAR(255) NOT NULL,
    token_ref VARCHAR(255) NOT NULL,
    source_app_id VARCHAR(255),
    token_state ENUM('valid','invalid','unknown') NOT NULL,
    tested_at DATETIME(6),
    capabilities JSON NOT NULL,
    webhook_state ENUM('unknown','verified','failed') NOT NULL,
    verified_topics JSON,
    PRIMARY KEY (id),
    FOREIGN KEY (owner_id) REFERENCES users (id),
    UNIQUE (meta_page_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE resource_grants (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    grantee_id BIGINT UNSIGNED NOT NULL,
    granted_by BIGINT UNSIGNED NOT NULL,
    page_id BIGINT UNSIGNED,
    profile_id BIGINT UNSIGNED,
    permission ENUM('view','run','configure','approve','share','reply','rate','test') NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY (grantee_id) REFERENCES users (id),
    FOREIGN KEY (granted_by) REFERENCES users (id),
    FOREIGN KEY (page_id) REFERENCES pages (id),
    FOREIGN KEY (profile_id) REFERENCES profiles (id),
    CHECK ((page_id IS NULL) <> (profile_id IS NULL)),
    CHECK (permission NOT IN ('reply','rate','test') OR page_id IS NOT NULL),
    UNIQUE (grantee_id, page_id, permission),
    UNIQUE (grantee_id, profile_id, permission)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE cli_capabilities (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    cli_name VARCHAR(255) NOT NULL,
    version VARCHAR(255) NOT NULL,
    capabilities JSON NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    tested_at DATETIME(6),
    PRIMARY KEY (id),
    UNIQUE (cli_name)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE agents (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    owner_id BIGINT UNSIGNED NOT NULL,
    name VARCHAR(255) NOT NULL,
    root_dir VARCHAR(255) NOT NULL,
    messenger_page_id BIGINT UNSIGNED,
    FOREIGN KEY (messenger_page_id) REFERENCES pages (id),
    UNIQUE (id, messenger_page_id),
    PRIMARY KEY (id),
    FOREIGN KEY (owner_id) REFERENCES users (id),
    UNIQUE (root_dir)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE agent_revisions (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    agent_id BIGINT UNSIGNED NOT NULL,
    revision INT UNSIGNED NOT NULL,
    cli_id BIGINT UNSIGNED NOT NULL,
    model VARCHAR(255) NOT NULL,
    reasoning_level VARCHAR(255),
    manifest JSON NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    FOREIGN KEY (agent_id) REFERENCES agents (id),
    FOREIGN KEY (cli_id) REFERENCES cli_capabilities (id),
    UNIQUE (agent_id, revision),
    UNIQUE (id, agent_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE knowledge_sources (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    agent_id BIGINT UNSIGNED NOT NULL,
    relative_path VARCHAR(255) NOT NULL,
    version_hash BINARY(32) NOT NULL,
    media_type VARCHAR(255) NOT NULL,
    status ENUM('pending','indexing','ready','unavailable','error','superseded') NOT NULL,
    index_ref VARCHAR(255),
    error_summary TEXT,
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    FOREIGN KEY (agent_id) REFERENCES agents (id),
    UNIQUE (agent_id, relative_path, version_hash),
    UNIQUE (id, agent_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE workflows (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    creator_id BIGINT UNSIGNED NOT NULL,
    agent_id BIGINT UNSIGNED NOT NULL,
    name VARCHAR(255) NOT NULL,
    prompt TEXT NOT NULL,
    action ENUM('post','reel','comment_reply','messenger_reply'),
    UNIQUE (id, agent_id, page_id),
    page_id BIGINT UNSIGNED,
    profile_id BIGINT UNSIGNED,
    trigger_kind ENUM('manual','schedule','comment','message') NOT NULL,
    approval_policy JSON NOT NULL,
    approver_id BIGINT UNSIGNED,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    PRIMARY KEY (id),
    FOREIGN KEY (creator_id) REFERENCES users (id),
    FOREIGN KEY (agent_id) REFERENCES agents (id),
    FOREIGN KEY (page_id) REFERENCES pages (id),
    FOREIGN KEY (profile_id) REFERENCES profiles (id),
    FOREIGN KEY (approver_id) REFERENCES users (id),
    CHECK (trigger_kind NOT IN ('comment','message') OR page_id IS NOT NULL)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE schedules (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    workflow_id BIGINT UNSIGNED NOT NULL,
    expression VARCHAR(255) NOT NULL,
    time_zone VARCHAR(255) NOT NULL,
    next_due_at DATETIME(6) NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    PRIMARY KEY (id),
    FOREIGN KEY (workflow_id) REFERENCES workflows (id),
    INDEX (enabled, next_due_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE webhook_events (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    page_id BIGINT UNSIGNED NOT NULL,
    event_key VARBINARY(255) NOT NULL,
    topic ENUM('comment','message','delivery','read','other') NOT NULL,
    payload JSON NOT NULL,
    received_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    status ENUM('pending','processed','ignored','error') NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY (page_id) REFERENCES pages (id),
    UNIQUE (page_id, event_key),
    INDEX (status, received_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE runs (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    workflow_id BIGINT UNSIGNED NOT NULL,
    initiator_id BIGINT UNSIGNED NOT NULL,
    agent_id BIGINT UNSIGNED NOT NULL,
    revision_id BIGINT UNSIGNED NOT NULL,
    cli_version VARCHAR(255) NOT NULL,
    model VARCHAR(255) NOT NULL,
    reasoning_level VARCHAR(255),
    trigger_kind ENUM('manual','schedule','comment','message') NOT NULL,
    request_key BINARY(16),
    schedule_id BIGINT UNSIGNED,
    scheduled_for DATETIME(6),
    webhook_event_id BIGINT UNSIGNED,
    snapshot JSON NOT NULL,
    status ENUM('queued','running','waiting_resource','waiting_approval','succeeded','failed','expired','cancelled','reconcile') NOT NULL,
    tool_call_limit INT UNSIGNED NOT NULL,
    tool_calls_used INT UNSIGNED NOT NULL DEFAULT 0,
    last_seq BIGINT UNSIGNED NOT NULL DEFAULT 0,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    finished_at DATETIME(6),
    PRIMARY KEY (id),
    FOREIGN KEY (workflow_id) REFERENCES workflows (id),
    FOREIGN KEY (initiator_id) REFERENCES users (id),
    FOREIGN KEY (agent_id) REFERENCES agents (id),
    FOREIGN KEY (schedule_id) REFERENCES schedules (id),
    FOREIGN KEY (webhook_event_id) REFERENCES webhook_events (id),
    FOREIGN KEY (revision_id, agent_id) REFERENCES agent_revisions (id, agent_id),
    UNIQUE (initiator_id, request_key),
    UNIQUE (schedule_id, scheduled_for),
    UNIQUE (workflow_id, webhook_event_id),
    CHECK (tool_calls_used <= tool_call_limit),
    INDEX (status, created_at),
    CHECK ((trigger_kind = 'manual' AND request_key IS NOT NULL AND schedule_id IS NULL AND scheduled_for IS NULL AND webhook_event_id IS NULL) OR (trigger_kind = 'schedule' AND request_key IS NULL AND schedule_id IS NOT NULL AND scheduled_for IS NOT NULL AND webhook_event_id IS NULL) OR (trigger_kind IN ('comment','message') AND request_key IS NULL AND schedule_id IS NULL AND scheduled_for IS NULL AND webhook_event_id IS NOT NULL))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE run_steps (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    run_id BIGINT UNSIGNED NOT NULL,
    position INT UNSIGNED NOT NULL,
    action VARCHAR(255) NOT NULL,
    revision INT UNSIGNED NOT NULL DEFAULT 1,
    payload JSON NOT NULL,
    status ENUM('pending','running','waiting','sending','accepted','succeeded','failed','expired','cancelled','reconcile') NOT NULL,
    external_ref VARCHAR(255),
    error_summary TEXT,
    PRIMARY KEY (id),
    FOREIGN KEY (run_id) REFERENCES runs (id),
    UNIQUE (run_id, position),
    UNIQUE (id, run_id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE run_events (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    run_id BIGINT UNSIGNED NOT NULL,
    seq BIGINT UNSIGNED NOT NULL,
    step_id BIGINT UNSIGNED,
    kind VARCHAR(255) NOT NULL,
    payload JSON NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    FOREIGN KEY (run_id) REFERENCES runs (id),
    FOREIGN KEY (step_id, run_id) REFERENCES run_steps (id, run_id),
    UNIQUE (run_id, seq)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE evidence (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    step_id BIGINT UNSIGNED NOT NULL,
    kind VARCHAR(255) NOT NULL,
    external_id VARCHAR(255),
    artifact_ref VARCHAR(255),
    details JSON NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    PRIMARY KEY (id),
    FOREIGN KEY (step_id) REFERENCES run_steps (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE approvals (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    step_id BIGINT UNSIGNED NOT NULL,
    revision INT UNSIGNED NOT NULL,
    approver_id BIGINT UNSIGNED NOT NULL,
    content_snapshot JSON NOT NULL,
    token_hash BINARY(32) NOT NULL,
    expires_at DATETIME(6) NOT NULL,
    status ENUM('pending','approved','rejected','expired','superseded') NOT NULL,
    decided_at DATETIME(6),
    PRIMARY KEY (id),
    FOREIGN KEY (step_id) REFERENCES run_steps (id),
    FOREIGN KEY (approver_id) REFERENCES users (id),
    UNIQUE (step_id, revision),
    UNIQUE (token_hash),
    INDEX (status, expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE settings (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    singleton TINYINT GENERATED ALWAYS AS (1) STORED,
    max_parallel SMALLINT UNSIGNED NOT NULL,
    approval_timeout_minutes INT UNSIGNED NOT NULL DEFAULT 30,
    PRIMARY KEY (id),
    UNIQUE (singleton),
    CHECK (max_parallel > 0 AND approval_timeout_minutes > 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE worker_leases (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    run_id BIGINT UNSIGNED NOT NULL,
    profile_id BIGINT UNSIGNED,
    kind ENUM('slot','profile') NOT NULL,
    holder VARCHAR(255) NOT NULL,
    generation BINARY(16) NOT NULL,
    process_info JSON NOT NULL,
    expires_at DATETIME(6) NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY (run_id) REFERENCES runs (id),
    FOREIGN KEY (profile_id) REFERENCES profiles (id),
    CHECK ((kind = 'profile') = (profile_id IS NOT NULL)),
    UNIQUE (run_id, kind),
    UNIQUE (profile_id),
    INDEX (expires_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE profile_sessions (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    run_id BIGINT UNSIGNED NOT NULL,
    profile_id BIGINT UNSIGNED NOT NULL,
    generation BINARY(16) NOT NULL,
    opened_at DATETIME(6) NOT NULL,
    closed_at DATETIME(6),
    close_reason VARCHAR(255),
    PRIMARY KEY (id),
    FOREIGN KEY (run_id) REFERENCES runs (id),
    FOREIGN KEY (profile_id) REFERENCES profiles (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE messenger_routes (
    page_id BIGINT UNSIGNED PRIMARY KEY,
    agent_id BIGINT UNSIGNED NOT NULL UNIQUE,
    workflow_id BIGINT UNSIGNED NOT NULL UNIQUE,
    version BIGINT UNSIGNED NOT NULL,
    resume_after_seconds INT UNSIGNED,
    zalo_bot_ref VARCHAR(255) NOT NULL UNIQUE,
    zalo_group_ref VARCHAR(255) NOT NULL UNIQUE,
    FOREIGN KEY (agent_id, page_id) REFERENCES agents (id, messenger_page_id),
    FOREIGN KEY (workflow_id, agent_id, page_id) REFERENCES workflows (id, agent_id, page_id),
    CHECK (resume_after_seconds > 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE messenger_conversations (
    id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
    page_id BIGINT UNSIGNED NOT NULL,
    psid VARBINARY(255) NOT NULL,
    mode ENUM('auto','handoff','manual') NOT NULL DEFAULT 'auto',
    version BIGINT UNSIGNED NOT NULL DEFAULT 1,
    active_run_id BIGINT UNSIGNED UNIQUE,
    last_activity_at DATETIME(6),
    resume_at DATETIME(6),
    enabled_since DATETIME(6),
    UNIQUE (page_id, psid),
    FOREIGN KEY (page_id) REFERENCES pages (id),
    FOREIGN KEY (active_run_id) REFERENCES runs (id),
    CHECK (mode = 'handoff' OR resume_at IS NULL),
    INDEX (mode, resume_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE messenger_messages (
    id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
    conversation_id BIGINT UNSIGNED NOT NULL,
    event_id BIGINT UNSIGNED UNIQUE,
    request_key BINARY(16),
    meta_mid VARBINARY(255),
    author ENUM('customer','agent','staff','unknown') NOT NULL,
    user_id BIGINT UNSIGNED,
    run_id BIGINT UNSIGNED,
    occurred_at DATETIME(6) NOT NULL,
    content JSON NOT NULL,
    status ENUM('received','queued','sending','accepted','delivered','read','failed','reconcile') NOT NULL,
    UNIQUE (conversation_id, meta_mid),
    UNIQUE (conversation_id, request_key),
    FOREIGN KEY (conversation_id) REFERENCES messenger_conversations (id),
    FOREIGN KEY (event_id) REFERENCES webhook_events (id),
    FOREIGN KEY (user_id) REFERENCES users (id),
    FOREIGN KEY (run_id) REFERENCES runs (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE messenger_transitions (
    id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
    conversation_id BIGINT UNSIGNED NOT NULL,
    version BIGINT UNSIGNED NOT NULL,
    mode ENUM('auto','handoff','manual') NOT NULL,
    user_id BIGINT UNSIGNED,
    reason TEXT NOT NULL,
    occurred_at DATETIME(6) NOT NULL,
    UNIQUE (conversation_id, version),
    FOREIGN KEY (conversation_id) REFERENCES messenger_conversations (id),
    FOREIGN KEY (user_id) REFERENCES users (id)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE messenger_reviews (
    id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
    message_id BIGINT UNSIGNED NOT NULL,
    revision INT UNSIGNED NOT NULL,
    reviewer_id BIGINT UNSIGNED NOT NULL,
    agent_id BIGINT UNSIGNED NOT NULL,
    agent_revision_id BIGINT UNSIGNED NOT NULL,
    score TINYINT UNSIGNED NOT NULL,
    comment TEXT NOT NULL,
    case_snapshot JSON NOT NULL,
    corrected_answer TEXT,
    staff_message_id BIGINT UNSIGNED,
    approved_answer TEXT,
    approved_by BIGINT UNSIGNED,
    approved_at DATETIME(6),
    source_id BIGINT UNSIGNED UNIQUE,
    UNIQUE (message_id, revision),
    FOREIGN KEY (message_id) REFERENCES messenger_messages (id),
    FOREIGN KEY (staff_message_id) REFERENCES messenger_messages (id),
    FOREIGN KEY (reviewer_id) REFERENCES users (id),
    FOREIGN KEY (agent_revision_id, agent_id) REFERENCES agent_revisions (id, agent_id),
    FOREIGN KEY (approved_by) REFERENCES users (id),
    FOREIGN KEY (source_id, agent_id) REFERENCES knowledge_sources (id, agent_id),
    CHECK (score BETWEEN 1 AND 10),
    CHECK ((approved_by IS NULL) = (approved_at IS NULL) AND
           (approved_by IS NULL) = (approved_answer IS NULL) AND
           (source_id IS NULL OR approved_by IS NOT NULL))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

CREATE TABLE notification_outbox (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
    approval_id BIGINT UNSIGNED,
    transition_id BIGINT UNSIGNED,
    status ENUM('pending','sending','sent','failed') NOT NULL,
    message_ref VARCHAR(255) NOT NULL,
    attempts INT UNSIGNED NOT NULL DEFAULT 0,
    next_attempt_at DATETIME(6) NOT NULL,
    claim_until DATETIME(6),
    remote_id VARCHAR(255),
    last_error TEXT,
    PRIMARY KEY (id),
    FOREIGN KEY (approval_id) REFERENCES approvals (id),
    UNIQUE (approval_id),
    FOREIGN KEY (transition_id) REFERENCES messenger_transitions (id),
    UNIQUE (transition_id),
    CHECK ((approval_id IS NULL) <> (transition_id IS NULL)),
    INDEX (status, next_attempt_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_0900_as_cs;

-- Mức khởi đầu bảo thủ. Admin điều chỉnh sau khi đo tải máy đích.
INSERT INTO settings (max_parallel) VALUES (1);

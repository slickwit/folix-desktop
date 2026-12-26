use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBootstrapState {
    pub device_id: String,
    pub api_base_url: String,
    pub last_synced_at: Option<String>,
    pub active_org_id: Option<String>,
    pub user_profile_json: Option<String>,
    pub pending_outbox_count: i64,
    pub failed_outbox_count: i64,
    pub conflict_outbox_count: i64,
    pub has_session: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthSessionInput {
    pub token: String,
    pub api_base_url: Option<String>,
    pub active_org_id: Option<String>,
    pub user_profile_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxItem {
    pub id: String,
    pub idempotency_key: String,
    pub entity_type: String,
    pub entity_id: String,
    pub action: String,
    pub payload_json: String,
    pub status: String,
    pub retry_count: i64,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueOutboxInput {
    pub idempotency_key: Option<String>,
    pub entity_type: String,
    pub entity_id: String,
    pub action: String,
    pub payload_json: String,
}

use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    pub error_code: Option<String>,
    pub last_error: Option<String>,
    pub conflict_payload_json: Option<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportDiagnostics {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub device_id: String,
    pub schema_version: i64,
    pub db_size_bytes: u64,
    pub api_host: String,
    pub last_synced_at: Option<String>,
    pub pending_outbox_count: i64,
    pub failed_outbox_count: i64,
    pub conflict_outbox_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentMethodBreakdown {
    pub method: String,
    pub count: i64,
    pub total_centavos: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscountBreakdown {
    pub discount_type: String,
    pub count: i64,
    pub total_centavos: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyCloseoutSummary {
    pub date_iso: String,
    pub currency: String,
    pub total_collected_centavos: i64,
    pub payment_count: i64,
    pub by_method: Vec<PaymentMethodBreakdown>,
    pub service_record_count: i64,
    pub total_gross_centavos: i64,
    pub total_vat_exempt_centavos: i64,
    pub total_discount_centavos: i64,
    pub discounts_by_type: Vec<DiscountBreakdown>,
    pub total_net_billed_centavos: i64,
    pub synced_payment_count: i64,
    pub pending_payment_count: i64,
    pub provisional_payment_count: i64,
    pub service_revenue_centavos: i64,
    pub retail_revenue_centavos: i64,
    pub completed_slips_count: i64,
    pub voided_slips_count: i64,
    pub pending_counter_sales_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupResult {
    pub restored_from: String,
    pub safety_backup_path: String,
    pub schema_version: i64,
}

// ---------------------------------------------------------------------------
// Local Query DTOs (camelCase for React UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizationRecord {
    pub id: String,
    pub name: String,
    pub slogan: Option<String>,
    pub address: Option<String>,
    pub contact_email: Option<String>,
    pub phone: Option<String>,
    pub timezone: String,
    pub default_currency: String,
    pub tax_status: String,
    pub terminology_json: String,
    pub enabled_modules_json: String,
    pub payment_methods_json: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRecord {
    pub id: String,
    pub name: String,
    pub role: Option<String>,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceCatalogRecord {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub default_fee_centavos: i64,
    pub default_summary: Option<String>,
    pub default_notes: Option<String>,
    pub default_followup_days: Option<i64>,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub organization: Option<OrganizationRecord>,
    pub providers: Vec<ProviderRecord>,
    pub services: Vec<ServiceCatalogRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientRecord {
    pub id: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub pinned_alert: Option<String>,
    pub metadata_json: String,
    pub sync_state: String,
    pub updated_at: String,
    pub balance_due_centavos: i64,
    pub service_records_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppointmentRecord {
    pub id: String,
    pub client_id: String,
    pub client_name: String,
    pub client_phone: Option<String>,
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub service_id: Option<String>,
    pub service_name: Option<String>,
    pub service_record_id: Option<String>,
    pub title: String,
    pub scheduled_at: String,
    pub scheduled_end_at: Option<String>,
    pub status: String,
    pub appointment_type: String,
    pub notes: Option<String>,
    pub sync_state: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceRecordRow {
    pub id: String,
    pub client_id: String,
    pub client_name: String,
    pub appointment_id: Option<String>,
    pub provider_id: Option<String>,
    pub provider_name: Option<String>,
    pub service_id: Option<String>,
    pub service_name: String,
    pub gross_fee_centavos: i64,
    pub vat_exempt_centavos: i64,
    pub discount_type: String,
    pub discount_value: Option<f64>,
    pub discount_amount_centavos: i64,
    pub net_payable_centavos: i64,
    pub is_vat_exempt_applied: bool,
    pub osca_pwd_id: Option<String>,
    pub discount_reason: Option<String>,
    pub summary: Option<String>,
    pub notes: Option<String>,
    pub dental_data_json: Option<String>,
    pub recorded_at: String,
    pub confirmed_paid_centavos: i64,
    pub remaining_balance_centavos: i64,
    pub sync_state: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRow {
    pub id: String,
    pub service_record_id: String,
    pub counter_sale_id: Option<String>,
    pub counter_sale_slip_number: Option<String>,
    pub client_id: String,
    pub client_name: String,
    pub service_name: Option<String>,
    pub amount_centavos: i64,
    pub currency: String,
    pub method: String,
    pub status: String,
    pub payer_type: String,
    pub payer_name: Option<String>,
    pub provider_reference: Option<String>,
    pub provisional_receipt_no: Option<String>,
    pub official_receipt_no: Option<String>,
    pub paid_at: String,
    pub sync_state: String,
    pub updated_at: String,
    pub gross_fee_centavos: Option<i64>,
    pub vat_exempt_centavos: Option<i64>,
    pub discount_type: Option<String>,
    pub discount_amount_centavos: Option<i64>,
    pub net_payable_centavos: Option<i64>,
    pub osca_pwd_id: Option<String>,
    pub is_vat_exempt_applied: Option<bool>,
    pub remaining_balance_centavos: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientDetail {
    pub client: ClientRecord,
    pub service_records: Vec<ServiceRecordRow>,
    pub payments: Vec<PaymentRow>,
    pub balance_due_centavos: i64,
}

// ---------------------------------------------------------------------------
// Local Query Filter & Mutation Input DTOs (camelCase from React UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppointmentFilterInput {
    pub date_prefix: Option<String>,
    pub search: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateClientInput {
    pub full_name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub pinned_alert: Option<String>,
    pub metadata_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateClientInput {
    pub id: String,
    pub full_name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub pinned_alert: Option<String>,
    pub metadata_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAppointmentInput {
    pub client_id: String,
    pub client_name: Option<String>,
    pub client_phone: Option<String>,
    pub provider_id: Option<String>,
    pub service_id: Option<String>,
    pub title: String,
    pub scheduled_at: String,
    pub scheduled_end_at: Option<String>,
    pub appointment_type: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAppointmentStatusInput {
    pub id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateServiceRecordInput {
    pub client_id: String,
    pub appointment_id: Option<String>,
    pub provider_id: Option<String>,
    pub service_id: Option<String>,
    pub service_name: String,
    pub gross_fee_centavos: i64,
    pub vat_exempt_centavos: i64,
    pub discount_type: String,
    pub discount_value: Option<f64>,
    pub discount_amount_centavos: i64,
    pub net_payable_centavos: i64,
    pub is_vat_exempt_applied: bool,
    pub osca_pwd_id: Option<String>,
    pub discount_reason: Option<String>,
    pub summary: Option<String>,
    pub notes: Option<String>,
    pub dental_data_json: Option<String>,
    pub recorded_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePaymentInput {
    pub client_id: String,
    pub service_record_id: Option<String>,
    pub amount_centavos: i64,
    pub method: String,
    pub payer_type: Option<String>,
    pub payer_name: Option<String>,
    pub provider_reference: Option<String>,
    pub paid_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductRecord {
    pub id: String,
    pub organization_id: String,
    pub name: String,
    pub sku: Option<String>,
    pub barcode: Option<String>,
    pub category: Option<String>,
    pub unit: String,
    pub cost_price_centavos: Option<i64>,
    pub selling_price_centavos: i64,
    pub track_inventory: bool,
    pub stock_on_hand: i64,
    pub low_stock_threshold: i64,
    pub is_active: bool,
    pub notes: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryMovementRecord {
    pub id: String,
    pub server_id: Option<String>,
    pub organization_id: String,
    pub product_id: String,
    pub user_id: Option<String>,
    pub actor_name: Option<String>,
    pub idempotency_key: String,
    pub movement_type: String,
    pub quantity_delta: i64,
    pub balance_after: i64,
    pub unit_cost_centavos: Option<i64>,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
    pub occurred_at: String,
    pub sync_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductDetail {
    pub product: ProductRecord,
    pub movements: Vec<InventoryMovementRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySummary {
    pub active_products_count: i64,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub pending_movements_count: i64,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProductFilterInput {
    pub search: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordInventoryMovementInput {
    pub product_id: String,
    pub movement_type: String,
    pub quantity_delta: i64,
    pub unit_cost_centavos: Option<i64>,
    pub notes: Option<String>,
    pub occurred_at: Option<String>,
    pub actor_name: Option<String>,
    pub user_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Counter Checkout DTOs (camelCase for React UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterSaleItemRecord {
    pub id: String,
    pub counter_sale_id: String,
    pub item_type: String,
    pub product_id: Option<String>,
    pub service_record_id: Option<String>,
    pub description: String,
    pub sku_snapshot: Option<String>,
    pub unit_snapshot: Option<String>,
    pub quantity: i64,
    pub unit_price_centavos: i64,
    pub unit_cost_centavos: i64,
    pub line_total_centavos: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterSalePaymentRecord {
    pub id: String,
    pub counter_sale_id: String,
    pub method: String,
    pub amount_centavos: i64,
    pub tendered_centavos: Option<i64>,
    pub change_centavos: i64,
    pub reference_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterSaleRecord {
    pub id: String,
    pub server_id: Option<String>,
    pub organization_id: String,
    pub client_id: Option<String>,
    pub client_name: Option<String>,
    pub client_phone: Option<String>,
    pub user_id: Option<String>,
    pub cashier_name: Option<String>,
    pub idempotency_key: Option<String>,
    pub slip_number: Option<String>,
    pub provisional_slip_number: Option<String>,
    pub status: String,
    pub retail_gross_centavos: i64,
    pub retail_vat_exempt_centavos: i64,
    pub retail_discount_centavos: i64,
    pub retail_net_centavos: i64,
    pub service_settlement_centavos: i64,
    pub grand_total_centavos: i64,
    pub total_paid_centavos: i64,
    pub change_centavos: i64,
    pub discount_type: String,
    pub discount_value: Option<f64>,
    pub osca_pwd_id: Option<String>,
    pub tax_status_snapshot: String,
    pub notes: Option<String>,
    pub completed_at: String,
    pub voided_at: Option<String>,
    pub voided_by: Option<String>,
    pub void_reason: Option<String>,
    pub sync_status: String,
    pub updated_at: String,
    pub items: Vec<CounterSaleItemRecord>,
    pub payments: Vec<CounterSalePaymentRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCounterSaleItemInput {
    pub item_type: String,
    pub product_id: Option<String>,
    pub service_record_id: Option<String>,
    pub description: Option<String>,
    pub quantity: Option<i64>,
    pub unit_price_centavos: Option<i64>,
    pub settlement_centavos: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCounterSalePaymentInput {
    pub method: String,
    pub amount_centavos: i64,
    pub tendered_centavos: Option<i64>,
    pub reference_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCounterSaleInput {
    pub client_id: Option<String>,
    pub items: Vec<CreateCounterSaleItemInput>,
    pub discount_type: Option<String>,
    pub discount_value: Option<f64>,
    pub osca_pwd_id: Option<String>,
    pub notes: Option<String>,
    pub payments: Vec<CreateCounterSalePaymentInput>,
    pub user_id: Option<String>,
    pub actor_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoidCounterSaleInput {
    pub sale_id: String,
    pub reason: String,
    pub user_id: Option<String>,
    pub actor_name: Option<String>,
}

// ---------------------------------------------------------------------------
// Laravel Desktop Sync API v1 Wire Shapes (snake_case)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeletedIdsPayload {
    #[serde(default)]
    pub providers: Vec<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub clients: Vec<String>,
    #[serde(default)]
    pub appointments: Vec<String>,
    #[serde(default)]
    pub service_records: Vec<String>,
    #[serde(default)]
    pub payments: Vec<String>,
    #[serde(default)]
    pub products: Vec<String>,
    #[serde(default)]
    pub counter_sales: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapPayload {
    pub server_time: String,
    #[serde(default)]
    pub is_delta: bool,
    #[serde(default)]
    pub organization: Option<Value>,
    #[serde(default)]
    pub providers: Vec<Value>,
    #[serde(default)]
    pub services: Vec<Value>,
    #[serde(default)]
    pub clients: Vec<Value>,
    #[serde(default)]
    pub appointments: Vec<Value>,
    #[serde(default)]
    pub service_records: Vec<Value>,
    #[serde(default)]
    pub payments: Vec<Value>,
    #[serde(default)]
    pub products: Vec<Value>,
    #[serde(default)]
    pub counter_sales: Vec<Value>,
    #[serde(default)]
    pub deleted_ids: DeletedIdsPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOperationResult {
    pub idempotency_key: String,
    pub entity_type: String,
    pub local_id: String,
    #[serde(default)]
    pub server_id: Option<String>,
    pub status: String,
    #[serde(default)]
    pub replayed: bool,
    #[serde(default)]
    pub record: Option<Value>,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';

import { DEFAULT_DEVICE_SETTINGS } from '@/types/folix';
import type {
    AppBootstrapState,
    AppointmentFilterInput,
    AppointmentRecord,
    AuthSessionInput,
    BootstrapPayload,
    ClientDetail,
    ClientRecord,
    CounterSaleRecord,
    CreateAppointmentInput,
    CreateClientInput,
    CreateCounterSaleInput,
    CreatePaymentInput,
    CreateServiceRecordInput,
    DailyCloseoutSummary,
    DeviceSettings,
    EnqueueOutboxInput,
    InventoryMovementRecord,
    InventorySummary,
    OutboxItem,
    PaymentRow,
    ProductDetail,
    ProductFilterInput,
    ProductRecord,
    RecordInventoryMovementInput,
    RestoreBackupResult,
    ServiceRecordRow,
    SupportDiagnostics,
    SyncOperationResult,
    UpdateAppointmentStatusInput,
    UpdateClientInput,
    VoidCounterSaleInput,
    WorkspaceSnapshot,
} from '@/types/folix';

const BROWSER_META_KEY = 'folix-desktop-browser-meta';
const BROWSER_TOKEN_KEY = 'folix-desktop-browser-token';
const BROWSER_OUTBOX_KEY = 'folix-desktop-browser-outbox';
const BROWSER_DEVICE_SETTINGS_KEY = 'folix-desktop-device-settings';

export function isTauriRuntime(): boolean {
    return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

type BrowserMetaStore = {
    deviceId: string;
    apiBaseUrl: string;
    lastSyncedAt: string | null;
    activeOrgId: string | null;
    userProfileJson: string | null;
    hasSession: boolean;
};

function createUuid(): string {
    if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
        return crypto.randomUUID();
    }
    return `dev-${Date.now()}-${Math.random().toString(16).slice(2, 10)}`;
}

function defaultApiBaseUrl(): string {
    return import.meta.env.DEV
        ? 'http://localhost:8000'
        : 'https://app.folix.ph';
}

function readBrowserMeta(): BrowserMetaStore {
    const raw = window.localStorage.getItem(BROWSER_META_KEY);
    if (raw) {
        try {
            return JSON.parse(raw) as BrowserMetaStore;
        } catch {
            // Fall through to re-seed corrupted preview state.
        }
    }

    const initial: BrowserMetaStore = {
        deviceId: createUuid(),
        apiBaseUrl: defaultApiBaseUrl(),
        lastSyncedAt: null,
        activeOrgId: null,
        userProfileJson: null,
        hasSession: false,
    };
    window.localStorage.setItem(BROWSER_META_KEY, JSON.stringify(initial));
    return initial;
}

function writeBrowserMeta(meta: BrowserMetaStore): void {
    window.localStorage.setItem(BROWSER_META_KEY, JSON.stringify(meta));
}

function readBrowserOutbox(): OutboxItem[] {
    const raw = window.localStorage.getItem(BROWSER_OUTBOX_KEY);
    if (!raw) {
        return [];
    }
    try {
        return JSON.parse(raw) as OutboxItem[];
    } catch {
        return [];
    }
}

function writeBrowserOutbox(items: OutboxItem[]): void {
    window.localStorage.setItem(BROWSER_OUTBOX_KEY, JSON.stringify(items));
}

function buildBrowserBootstrap(
    meta: BrowserMetaStore,
    items: OutboxItem[],
): AppBootstrapState {
    return {
        deviceId: meta.deviceId,
        apiBaseUrl: meta.apiBaseUrl,
        lastSyncedAt: meta.lastSyncedAt,
        activeOrgId: meta.activeOrgId,
        userProfileJson: meta.userProfileJson,
        pendingOutboxCount: items.filter((item) => item.status === 'pending')
            .length,
        failedOutboxCount: items.filter((item) => item.status === 'failed')
            .length,
        conflictOutboxCount: items.filter((item) => item.status === 'conflict')
            .length,
        hasSession: meta.hasSession,
    };
}

// ---------------------------------------------------------------------------
// Auth & Bootstrap Meta
// ---------------------------------------------------------------------------

export async function getAppBootstrapState(): Promise<AppBootstrapState> {
    if (isTauriRuntime()) {
        return invoke<AppBootstrapState>('get_app_bootstrap_state');
    }

    return buildBrowserBootstrap(readBrowserMeta(), readBrowserOutbox());
}

export async function getAuthToken(): Promise<string | null> {
    if (isTauriRuntime()) {
        return invoke<string | null>('get_auth_token');
    }

    return window.localStorage.getItem(BROWSER_TOKEN_KEY);
}

export async function setApiBaseUrl(url: string): Promise<string> {
    if (isTauriRuntime()) {
        return invoke<string>('set_api_base_url', { url });
    }

    const normalized = url.trim().replace(/\/+$/, '');
    if (!normalized) {
        throw new Error('API base URL cannot be empty.');
    }

    const meta = readBrowserMeta();
    meta.apiBaseUrl = normalized;
    writeBrowserMeta(meta);
    return normalized;
}

export async function saveAuthSession(
    input: AuthSessionInput,
): Promise<AppBootstrapState> {
    if (isTauriRuntime()) {
        return invoke<AppBootstrapState>('save_auth_session', { input });
    }

    const token = input.token.trim();
    if (!token) {
        throw new Error('Auth token cannot be empty.');
    }

    window.localStorage.setItem(BROWSER_TOKEN_KEY, token);
    const meta = readBrowserMeta();
    if (input.apiBaseUrl) {
        meta.apiBaseUrl = input.apiBaseUrl.trim().replace(/\/+$/, '');
    }
    meta.activeOrgId = input.activeOrgId ?? null;
    meta.userProfileJson = input.userProfileJson ?? null;
    meta.hasSession = true;
    writeBrowserMeta(meta);

    return buildBrowserBootstrap(meta, readBrowserOutbox());
}

export async function clearAuthSession(): Promise<AppBootstrapState> {
    if (isTauriRuntime()) {
        return invoke<AppBootstrapState>('clear_auth_session');
    }

    window.localStorage.removeItem(BROWSER_TOKEN_KEY);
    const meta = readBrowserMeta();
    meta.activeOrgId = null;
    meta.userProfileJson = null;
    meta.hasSession = false;
    writeBrowserMeta(meta);

    return buildBrowserBootstrap(meta, readBrowserOutbox());
}

// ---------------------------------------------------------------------------
// Outbox & Sync Reconciliation
// ---------------------------------------------------------------------------

export async function listOutboxItems(
    statusFilter?: string,
): Promise<OutboxItem[]> {
    if (isTauriRuntime()) {
        return invoke<OutboxItem[]>('list_outbox_items', {
            statusFilter: statusFilter ?? null,
        });
    }

    const items = readBrowserOutbox();
    if (!statusFilter || statusFilter === 'all') {
        return items;
    }
    return items.filter((item) => item.status === statusFilter);
}

export async function listPendingOutboxItems(): Promise<OutboxItem[]> {
    if (isTauriRuntime()) {
        return invoke<OutboxItem[]>('list_pending_outbox_items');
    }

    return readBrowserOutbox()
        .filter((item) => item.status === 'pending')
        .reverse();
}

export async function enqueueOutboxItem(
    input: EnqueueOutboxInput,
): Promise<OutboxItem> {
    if (isTauriRuntime()) {
        return invoke<OutboxItem>('enqueue_outbox_item', { input });
    }

    const now = new Date().toISOString();
    const item: OutboxItem = {
        id: createUuid(),
        idempotencyKey: input.idempotencyKey?.trim() || createUuid(),
        entityType: input.entityType.trim(),
        entityId: input.entityId.trim(),
        action: input.action.trim(),
        payloadJson: input.payloadJson.trim(),
        status: 'pending',
        retryCount: 0,
        errorCode: null,
        lastError: null,
        conflictPayloadJson: null,
        createdAt: now,
        updatedAt: now,
    };

    writeBrowserOutbox([item, ...readBrowserOutbox()]);
    return item;
}

export async function applyBootstrapPayload(
    payload: BootstrapPayload,
): Promise<void> {
    if (isTauriRuntime()) {
        return invoke<void>('apply_bootstrap_payload', { payload });
    }

    const meta = readBrowserMeta();
    meta.lastSyncedAt = payload.server_time;
    writeBrowserMeta(meta);
}

export async function applySyncResults(
    results: SyncOperationResult[],
    serverTime?: string | null,
): Promise<void> {
    if (isTauriRuntime()) {
        return invoke<void>('apply_sync_results', {
            results,
            serverTime: serverTime ?? null,
        });
    }

    const items = readBrowserOutbox();
    const byKey = new Map(results.map((r) => [r.idempotency_key, r]));
    const next = items.filter((item) => {
        const res = byKey.get(item.idempotencyKey);
        return !res || res.status !== 'applied';
    });
    writeBrowserOutbox(next);
}

export async function markOutboxItemsFailed(
    idempotencyKeys: string[],
    errorMessage: string,
): Promise<void> {
    if (isTauriRuntime()) {
        return invoke<void>('mark_outbox_items_failed', {
            idempotencyKeys,
            errorMessage,
        });
    }

    const set = new Set(idempotencyKeys);
    const items = readBrowserOutbox().map((item) =>
        set.has(item.idempotencyKey)
            ? {
                  ...item,
                  status: 'failed',
                  retryCount: item.retryCount + 1,
                  errorCode: 'network_error',
                  lastError: errorMessage,
              }
            : item,
    );
    writeBrowserOutbox(items);
}

export async function retryOutboxItem(outboxId: string): Promise<void> {
    if (isTauriRuntime()) {
        return invoke<void>('retry_outbox_item', { outboxId });
    }

    const items = readBrowserOutbox().map((item) =>
        item.id === outboxId
            ? { ...item, status: 'pending', errorCode: null, lastError: null }
            : item,
    );
    writeBrowserOutbox(items);
}

export async function retryAllFailedOutbox(): Promise<number> {
    if (isTauriRuntime()) {
        return invoke<number>('retry_all_failed_outbox');
    }

    let count = 0;
    const items = readBrowserOutbox().map((item) => {
        if (item.status === 'failed') {
            count += 1;
            return {
                ...item,
                status: 'pending',
                errorCode: null,
                lastError: null,
            };
        }
        return item;
    });
    writeBrowserOutbox(items);
    return count;
}

export async function discardConflictItem(outboxId: string): Promise<void> {
    if (isTauriRuntime()) {
        return invoke<void>('discard_conflict_item', { outboxId });
    }

    writeBrowserOutbox(
        readBrowserOutbox().filter((item) => item.id !== outboxId),
    );
}

// ---------------------------------------------------------------------------
// Local Front-Desk Reads & Atomic Mutations
// ---------------------------------------------------------------------------

export async function getWorkspaceSnapshot(): Promise<WorkspaceSnapshot> {
    if (isTauriRuntime()) {
        return invoke<WorkspaceSnapshot>('get_workspace_snapshot');
    }
    return { organization: null, providers: [], services: [] };
}

export async function listAppointments(
    filter?: AppointmentFilterInput,
): Promise<AppointmentRecord[]> {
    if (isTauriRuntime()) {
        return invoke<AppointmentRecord[]>('list_appointments', {
            filter: filter ?? null,
        });
    }
    return [];
}

export async function listClients(search?: string): Promise<ClientRecord[]> {
    if (isTauriRuntime()) {
        return invoke<ClientRecord[]>('list_clients', {
            search: search ?? null,
        });
    }
    return [];
}

export async function getClientDetail(clientId: string): Promise<ClientDetail> {
    if (isTauriRuntime()) {
        return invoke<ClientDetail>('get_client_detail', { clientId });
    }
    throw new Error('Client detail requires the Tauri desktop runtime.');
}

export async function listServiceRecords(
    search?: string,
    clientId?: string,
): Promise<ServiceRecordRow[]> {
    if (isTauriRuntime()) {
        return invoke<ServiceRecordRow[]>('list_service_records', {
            search: search ?? null,
            clientId: clientId ?? null,
        });
    }
    return [];
}

export async function listPayments(
    search?: string,
    clientId?: string,
): Promise<PaymentRow[]> {
    if (isTauriRuntime()) {
        return invoke<PaymentRow[]>('list_payments', {
            search: search ?? null,
            clientId: clientId ?? null,
        });
    }
    return [];
}

export async function listProducts(
    filter?: ProductFilterInput,
): Promise<ProductRecord[]> {
    if (isTauriRuntime()) {
        return invoke<ProductRecord[]>('list_products', {
            filter: filter ?? null,
        });
    }
    return [];
}

export async function getInventorySummary(): Promise<InventorySummary> {
    if (isTauriRuntime()) {
        return invoke<InventorySummary>('get_inventory_summary');
    }
    return {
        activeProductsCount: 0,
        lowStockCount: 0,
        outOfStockCount: 0,
        pendingMovementsCount: 0,
        categories: [],
    };
}

export async function getProductDetail(
    productId: string,
): Promise<ProductDetail> {
    if (isTauriRuntime()) {
        return invoke<ProductDetail>('get_product_detail', { productId });
    }
    throw new Error('Product detail requires the Tauri desktop runtime.');
}

export async function recordLocalInventoryMovement(
    input: RecordInventoryMovementInput,
): Promise<InventoryMovementRecord> {
    if (isTauriRuntime()) {
        return invoke<InventoryMovementRecord>(
            'record_local_inventory_movement',
            { input },
        );
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function createClientLocal(
    input: CreateClientInput,
): Promise<ClientRecord> {
    if (isTauriRuntime()) {
        return invoke<ClientRecord>('create_client_local', { input });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function updateClientLocal(
    input: UpdateClientInput,
): Promise<ClientRecord> {
    if (isTauriRuntime()) {
        return invoke<ClientRecord>('update_client_local', { input });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function createAppointmentLocal(
    input: CreateAppointmentInput,
): Promise<AppointmentRecord> {
    if (isTauriRuntime()) {
        return invoke<AppointmentRecord>('create_appointment_local', { input });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function updateAppointmentStatusLocal(
    input: UpdateAppointmentStatusInput,
): Promise<AppointmentRecord> {
    if (isTauriRuntime()) {
        return invoke<AppointmentRecord>('update_appointment_status_local', {
            input,
        });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function createServiceRecordLocal(
    input: CreateServiceRecordInput,
): Promise<ServiceRecordRow> {
    if (isTauriRuntime()) {
        return invoke<ServiceRecordRow>('create_service_record_local', {
            input,
        });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function createPaymentLocal(
    input: CreatePaymentInput,
): Promise<PaymentRow> {
    if (isTauriRuntime()) {
        return invoke<PaymentRow>('create_payment_local', { input });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function listCounterSales(
    search?: string,
    statusFilter?: string,
): Promise<CounterSaleRecord[]> {
    if (isTauriRuntime()) {
        return invoke<CounterSaleRecord[]>('list_counter_sales', {
            search: search ?? null,
            statusFilter: statusFilter ?? null,
        });
    }
    return [];
}

export async function getClientUnpaidServiceRecords(
    clientId: string,
): Promise<ServiceRecordRow[]> {
    if (isTauriRuntime()) {
        return invoke<ServiceRecordRow[]>('get_client_unpaid_service_records', {
            clientId,
        });
    }
    return [];
}

export async function createLocalCounterSale(
    input: CreateCounterSaleInput,
): Promise<CounterSaleRecord> {
    if (isTauriRuntime()) {
        return invoke<CounterSaleRecord>('create_local_counter_sale', {
            input,
        });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function voidLocalCounterSale(
    input: VoidCounterSaleInput,
): Promise<CounterSaleRecord> {
    if (isTauriRuntime()) {
        return invoke<CounterSaleRecord>('void_local_counter_sale', {
            input,
        });
    }
    throw new Error('Local SQLite writes require the Tauri desktop runtime.');
}

export async function getDeviceSettings(): Promise<DeviceSettings> {
    const raw = isTauriRuntime()
        ? await invoke<string | null>('get_device_settings')
        : window.localStorage.getItem(BROWSER_DEVICE_SETTINGS_KEY);

    if (!raw) {
        return { ...DEFAULT_DEVICE_SETTINGS };
    }

    try {
        const parsed = JSON.parse(raw) as Partial<DeviceSettings>;
        return { ...DEFAULT_DEVICE_SETTINGS, ...parsed };
    } catch {
        return { ...DEFAULT_DEVICE_SETTINGS };
    }
}

export async function saveDeviceSettings(
    settings: DeviceSettings,
): Promise<void> {
    const serialized = JSON.stringify(settings);
    if (isTauriRuntime()) {
        return invoke<void>('save_device_settings', {
            settingsJson: serialized,
        });
    }
    window.localStorage.setItem(BROWSER_DEVICE_SETTINGS_KEY, serialized);
}

export async function exportLocalBackup(destPath: string): Promise<string> {
    if (isTauriRuntime()) {
        return invoke<string>('export_local_backup', { destPath });
    }
    throw new Error('Local database backup requires the desktop app.');
}

export async function restoreLocalBackup(
    sourcePath: string,
): Promise<RestoreBackupResult> {
    if (isTauriRuntime()) {
        return invoke<RestoreBackupResult>('restore_local_backup', {
            sourcePath,
        });
    }
    throw new Error('Local database restore requires the desktop app.');
}

export async function getDailyCloseoutSummary(
    dateIso: string,
): Promise<DailyCloseoutSummary> {
    if (isTauriRuntime()) {
        return invoke<DailyCloseoutSummary>('get_daily_closeout_summary', {
            dateIso,
        });
    }
    return {
        dateIso,
        currency: 'PHP',
        totalCollectedCentavos: 0,
        paymentCount: 0,
        byMethod: [],
        serviceRecordCount: 0,
        totalGrossCentavos: 0,
        totalVatExemptCentavos: 0,
        totalDiscountCentavos: 0,
        discountsByType: [],
        totalNetBilledCentavos: 0,
        syncedPaymentCount: 0,
        pendingPaymentCount: 0,
        provisionalPaymentCount: 0,
        serviceRevenueCentavos: 0,
        retailRevenueCentavos: 0,
        completedSlipsCount: 0,
        voidedSlipsCount: 0,
        pendingCounterSalesCount: 0,
    };
}

export async function getSupportDiagnostics(): Promise<SupportDiagnostics> {
    if (isTauriRuntime()) {
        return invoke<SupportDiagnostics>('get_support_diagnostics');
    }

    const meta = readBrowserMeta();
    const outbox = readBrowserOutbox();
    return {
        appVersion: '0.6.0',
        os: 'browser',
        arch: 'preview',
        deviceId: meta.deviceId,
        schemaVersion: 3,
        dbSizeBytes: 0,
        apiHost: meta.apiBaseUrl,
        lastSyncedAt: meta.lastSyncedAt,
        pendingOutboxCount: outbox.filter((i) => i.status === 'pending').length,
        failedOutboxCount: outbox.filter((i) => i.status === 'failed').length,
        conflictOutboxCount: outbox.filter((i) => i.status === 'conflict')
            .length,
    };
}

export async function openExternalUrl(url: string): Promise<void> {
    if (isTauriRuntime()) {
        await openUrl(url);
        return;
    }

    window.open(url, '_blank', 'noopener,noreferrer');
}

export type ThemeMode = 'light' | 'dark' | 'system';

export type SyncState = 'synced' | 'pending' | 'failed' | 'conflict';

export type OutboxStatus =
    'pending' | 'processing' | 'failed' | 'conflict' | 'synced';

export type AppointmentStatus =
    | 'scheduled'
    | 'checked_in'
    | 'in_progress'
    | 'completed'
    | 'cancelled'
    | 'no_show';

export type TerminologyMap = {
    organization?: string;
    client?: string;
    clients?: string;
    serviceRecord?: string;
    serviceRecords?: string;
    intakeForm?: string;
    intakeSubmission?: string;
    receivables?: string;
    provider?: string;
};

export type CachedUserProfile = {
    id: string;
    name: string;
    email: string;
    role?: string | null;
    organizationName?: string | null;
    organizationSlogan?: string | null;
    permissions?: Record<string, boolean>;
};

export type AppBootstrapState = {
    deviceId: string;
    apiBaseUrl: string;
    lastSyncedAt: string | null;
    activeOrgId: string | null;
    userProfileJson: string | null;
    pendingOutboxCount: number;
    failedOutboxCount: number;
    conflictOutboxCount: number;
    hasSession: boolean;
};

export type AuthSessionInput = {
    token: string;
    apiBaseUrl?: string | null;
    activeOrgId?: string | null;
    userProfileJson?: string | null;
};

export type OutboxItem = {
    id: string;
    idempotencyKey: string;
    entityType: string;
    entityId: string;
    action: string;
    payloadJson: string;
    status: OutboxStatus | string;
    retryCount: number;
    errorCode: string | null;
    lastError: string | null;
    conflictPayloadJson: string | null;
    createdAt: string;
    updatedAt: string;
};

export type EnqueueOutboxInput = {
    idempotencyKey?: string | null;
    entityType: string;
    entityId: string;
    action: string;
    payloadJson: string;
};

// ---------------------------------------------------------------------------
// Local Query DTOs (camelCase from Rust IPC)
// ---------------------------------------------------------------------------

export type OrganizationRecord = {
    id: string;
    name: string;
    slogan: string | null;
    address: string | null;
    contactEmail: string | null;
    phone: string | null;
    timezone: string;
    defaultCurrency: string;
    taxStatus: 'non_vat' | 'vat_registered' | string;
    terminologyJson: string;
    enabledModulesJson: string;
    paymentMethodsJson: string;
    updatedAt: string;
};

export type ProviderRecord = {
    id: string;
    name: string;
    role: string | null;
    isActive: boolean;
    updatedAt: string;
};

export type ServiceCatalogRecord = {
    id: string;
    name: string;
    category: string | null;
    defaultFeeCentavos: number;
    defaultSummary: string | null;
    defaultNotes: string | null;
    defaultFollowupDays: number | null;
    isActive: boolean;
    updatedAt: string;
};

export type WorkspaceSnapshot = {
    organization: OrganizationRecord | null;
    providers: ProviderRecord[];
    services: ServiceCatalogRecord[];
};

export type ClientRecord = {
    id: string;
    fullName: string;
    phone: string | null;
    email: string | null;
    pinnedAlert: string | null;
    metadataJson: string;
    syncState: SyncState | string;
    updatedAt: string;
    balanceDueCentavos: number;
    serviceRecordsCount: number;
};

export type AppointmentRecord = {
    id: string;
    clientId: string;
    clientName: string;
    clientPhone: string | null;
    providerId: string | null;
    providerName: string | null;
    serviceId: string | null;
    serviceName: string | null;
    serviceRecordId: string | null;
    title: string;
    scheduledAt: string;
    scheduledEndAt: string | null;
    status: AppointmentStatus | string;
    appointmentType: 'scheduled' | 'walk_in' | string;
    notes: string | null;
    syncState: SyncState | string;
    updatedAt: string;
};

export type ServiceRecordRow = {
    id: string;
    clientId: string;
    clientName: string;
    appointmentId: string | null;
    providerId: string | null;
    providerName: string | null;
    serviceId: string | null;
    serviceName: string;
    grossFeeCentavos: number;
    vatExemptCentavos: number;
    discountType: string;
    discountValue: number | null;
    discountAmountCentavos: number;
    netPayableCentavos: number;
    isVatExemptApplied: boolean;
    oscaPwdId: string | null;
    discountReason: string | null;
    summary: string | null;
    notes: string | null;
    dentalDataJson: string | null;
    recordedAt: string;
    confirmedPaidCentavos: number;
    remainingBalanceCentavos: number;
    syncState: SyncState | string;
    updatedAt: string;
};

export type PaymentRow = {
    id: string;
    serviceRecordId: string;
    counterSaleId?: string | null;
    counterSaleSlipNumber?: string | null;
    clientId: string;
    clientName: string;
    serviceName: string | null;
    amountCentavos: number;
    currency: string;
    method: string;
    status: string;
    payerType: string;
    payerName: string | null;
    providerReference: string | null;
    provisionalReceiptNo: string | null;
    officialReceiptNo: string | null;
    paidAt: string;
    syncState: SyncState | string;
    updatedAt: string;
    grossFeeCentavos: number | null;
    vatExemptCentavos: number | null;
    discountType: string | null;
    discountAmountCentavos: number | null;
    netPayableCentavos: number | null;
    oscaPwdId: string | null;
    isVatExemptApplied: boolean | null;
    remainingBalanceCentavos: number | null;
};

export type ClientDetail = {
    client: ClientRecord;
    serviceRecords: ServiceRecordRow[];
    payments: PaymentRow[];
    balanceDueCentavos: number;
};

export type InventoryMovementType =
    | 'stock_in'
    | 'adjustment'
    | 'damage_shrinkage'
    | 'return_in'
    | 'sale'
    | 'void_restock';

export type ProductRecord = {
    id: string;
    organizationId: string;
    name: string;
    sku: string | null;
    barcode: string | null;
    category: string | null;
    unit: string;
    costPriceCentavos: number | null;
    sellingPriceCentavos: number;
    trackInventory: boolean;
    stockOnHand: number;
    lowStockThreshold: number;
    isActive: boolean;
    notes: string | null;
    updatedAt: string;
};

export type InventoryMovementRecord = {
    id: string;
    serverId: string | null;
    organizationId: string;
    productId: string;
    userId: string | null;
    actorName: string | null;
    idempotencyKey: string;
    movementType: InventoryMovementType | string;
    quantityDelta: number;
    balanceAfter: number;
    unitCostCentavos: number | null;
    referenceType: string | null;
    referenceId: string | null;
    notes: string | null;
    occurredAt: string;
    syncStatus: 'synced' | 'pending' | 'failed' | 'conflict' | string;
};

export type ProductDetail = {
    product: ProductRecord;
    movements: InventoryMovementRecord[];
};

export type InventorySummary = {
    activeProductsCount: number;
    lowStockCount: number;
    outOfStockCount: number;
    pendingMovementsCount: number;
    categories: string[];
};

export type ProductFilterInput = {
    search?: string | null;
    category?: string | null;
    status?: 'all' | 'low_stock' | 'out_of_stock' | 'untracked' | string | null;
};

export type RecordInventoryMovementInput = {
    productId: string;
    movementType: 'stock_in' | 'adjustment' | 'damage_shrinkage' | 'return_in';
    quantityDelta: number;
    unitCostCentavos?: number | null;
    notes?: string | null;
    occurredAt?: string | null;
    actorName?: string | null;
    userId?: string | null;
};

export type StockWarning = {
    productId: string;
    productName: string;
    sku: string | null;
    stockOnHand: number;
};

// ---------------------------------------------------------------------------
// Counter Checkout DTOs
// ---------------------------------------------------------------------------

export type CounterSaleItemType = 'product' | 'custom' | 'service_record';

export type CounterSaleMethod =
    'cash' | 'gcash' | 'card' | 'bank_transfer' | 'hmo';

export type CounterSaleItemRecord = {
    id: string;
    counterSaleId: string;
    itemType: CounterSaleItemType | string;
    productId: string | null;
    serviceRecordId: string | null;
    description: string;
    skuSnapshot: string | null;
    unitSnapshot: string | null;
    quantity: number;
    unitPriceCentavos: number;
    unitCostCentavos: number;
    lineTotalCentavos: number;
};

export type CounterSalePaymentRecord = {
    id: string;
    counterSaleId: string;
    method: CounterSaleMethod | string;
    amountCentavos: number;
    tenderedCentavos: number | null;
    changeCentavos: number;
    referenceNo: string | null;
};

export type CounterSaleRecord = {
    id: string;
    serverId: string | null;
    organizationId: string;
    clientId: string | null;
    clientName: string | null;
    clientPhone: string | null;
    userId: string | null;
    cashierName: string | null;
    idempotencyKey: string | null;
    slipNumber: string | null;
    provisionalSlipNumber: string | null;
    status: 'completed' | 'voided' | string;
    retailGrossCentavos: number;
    retailVatExemptCentavos: number;
    retailDiscountCentavos: number;
    retailNetCentavos: number;
    serviceSettlementCentavos: number;
    grandTotalCentavos: number;
    totalPaidCentavos: number;
    changeCentavos: number;
    discountType: string;
    discountValue: number | null;
    oscaPwdId: string | null;
    taxStatusSnapshot: 'vat' | 'non_vat' | string;
    notes: string | null;
    completedAt: string;
    voidedAt: string | null;
    voidedBy: string | null;
    voidReason: string | null;
    syncStatus: 'synced' | 'pending' | 'failed' | 'conflict' | string;
    updatedAt: string;
    items: CounterSaleItemRecord[];
    payments: CounterSalePaymentRecord[];
};

export type CreateCounterSaleItemInput = {
    itemType: CounterSaleItemType;
    productId?: string | null;
    serviceRecordId?: string | null;
    description?: string | null;
    quantity?: number | null;
    unitPriceCentavos?: number | null;
    settlementCentavos?: number | null;
};

export type CreateCounterSalePaymentInput = {
    method: CounterSaleMethod;
    amountCentavos: number;
    tenderedCentavos?: number | null;
    referenceNo?: string | null;
};

export type CreateCounterSaleInput = {
    clientId?: string | null;
    items: CreateCounterSaleItemInput[];
    discountType?: string | null;
    discountValue?: number | null;
    oscaPwdId?: string | null;
    notes?: string | null;
    payments: CreateCounterSalePaymentInput[];
    userId?: string | null;
    actorName?: string | null;
};

export type VoidCounterSaleInput = {
    saleId: string;
    reason: string;
    userId?: string | null;
    actorName?: string | null;
};

// ---------------------------------------------------------------------------
// Local Query Filter & Mutation Input DTOs
// ---------------------------------------------------------------------------

export type AppointmentFilterInput = {
    datePrefix?: string | null;
    search?: string | null;
    status?: string | null;
};

export type CreateClientInput = {
    fullName: string;
    phone?: string | null;
    email?: string | null;
    pinnedAlert?: string | null;
    metadataJson?: string | null;
};

export type UpdateClientInput = {
    id: string;
    fullName: string;
    phone?: string | null;
    email?: string | null;
    pinnedAlert?: string | null;
    metadataJson?: string | null;
};

export type CreateAppointmentInput = {
    clientId: string;
    clientName?: string | null;
    clientPhone?: string | null;
    providerId?: string | null;
    serviceId?: string | null;
    title: string;
    scheduledAt: string;
    scheduledEndAt?: string | null;
    appointmentType: 'scheduled' | 'walk_in';
    notes?: string | null;
};

export type UpdateAppointmentStatusInput = {
    id: string;
    status: AppointmentStatus;
};

export type CreateServiceRecordInput = {
    clientId: string;
    appointmentId?: string | null;
    providerId?: string | null;
    serviceId?: string | null;
    serviceName: string;
    grossFeeCentavos: number;
    vatExemptCentavos: number;
    discountType: string;
    discountValue?: number | null;
    discountAmountCentavos: number;
    netPayableCentavos: number;
    isVatExemptApplied: boolean;
    oscaPwdId?: string | null;
    discountReason?: string | null;
    summary?: string | null;
    notes?: string | null;
    dentalDataJson?: string | null;
    recordedAt?: string | null;
};

export type CreatePaymentInput = {
    clientId: string;
    serviceRecordId?: string | null;
    amountCentavos: number;
    method: string;
    payerType?: 'client' | 'third_party';
    payerName?: string | null;
    providerReference?: string | null;
    paidAt?: string | null;
};

// ---------------------------------------------------------------------------
// Laravel Desktop Sync API v1 Wire Shapes (snake_case)
// ---------------------------------------------------------------------------

export type ApiOrganization = {
    id: string;
    name: string;
    slogan?: string | null;
    address?: string | null;
    contact_email?: string | null;
    phone?: string | null;
    slug?: string;
    timezone?: string;
    default_currency?: string;
    tax_status?: string;
    is_vat_registered?: boolean;
    terminology?: TerminologyMap;
    enabled_modules?: string[];
    entitled_modules?: string[];
    payment_methods?: Record<string, string>;
    updated_at?: string | null;
};

export type ApiUser = {
    id: string;
    name: string;
    email: string;
    role?: string | null;
    permissions?: Record<string, boolean>;
};

export type BootstrapPayload = {
    server_time: string;
    is_delta: boolean;
    organization: ApiOrganization | null;
    providers: Record<string, unknown>[];
    services: Record<string, unknown>[];
    clients: Record<string, unknown>[];
    appointments: Record<string, unknown>[];
    service_records: Record<string, unknown>[];
    payments: Record<string, unknown>[];
    products?: Record<string, unknown>[];
    counter_sales?: Record<string, unknown>[];
    deleted_ids: {
        providers: string[];
        services: string[];
        clients: string[];
        appointments: string[];
        service_records: string[];
        payments: string[];
        products?: string[];
        counter_sales?: string[];
    };
};

export type SyncOperationWire = {
    idempotency_key: string;
    entity_type: string;
    entity_id: string;
    action: string;
    payload: Record<string, unknown>;
    client_created_at: string;
};

export type SyncOperationResult = {
    idempotency_key: string;
    entity_type: string;
    local_id: string;
    server_id: string | null;
    status: 'applied' | 'conflict' | 'rejected' | string;
    replayed: boolean;
    record: Record<string, unknown> | null;
    error_code: string | null;
    message: string | null;
};

export type SyncBatchResponse = {
    server_time: string;
    results: SyncOperationResult[];
};

// ---------------------------------------------------------------------------
// Local Device Settings, Thermal Printing & Support Diagnostics
// ---------------------------------------------------------------------------

export type PrintMode = 'system' | 'thermal';
export type ThermalPaperWidth = '58mm' | '80mm';

export type DeviceSettings = {
    printMode: PrintMode;
    printerTarget: string;
    manualNetworkAddress: string;
    useManualNetwork: boolean;
    paperWidth: ThermalPaperWidth;
    autoCut: boolean;
    beepOnPrint: boolean;
    openCashDrawerOnCash: boolean;
};

export const DEFAULT_DEVICE_SETTINGS: DeviceSettings = {
    printMode: 'system',
    printerTarget: '',
    manualNetworkAddress: '',
    useManualNetwork: false,
    paperWidth: '58mm',
    autoCut: true,
    beepOnPrint: false,
    openCashDrawerOnCash: false,
};

export type ThermalPrinterInfo = {
    name: string;
    interface_type: string;
    identifier: string;
    status: string;
};

export type SupportDiagnostics = {
    appVersion: string;
    os: string;
    arch: string;
    deviceId: string;
    schemaVersion: number;
    dbSizeBytes: number;
    apiHost: string;
    lastSyncedAt: string | null;
    pendingOutboxCount: number;
    failedOutboxCount: number;
    conflictOutboxCount: number;
};

export type PaymentMethodBreakdown = {
    method: string;
    count: number;
    totalCentavos: number;
};

export type DiscountBreakdown = {
    discountType: string;
    count: number;
    totalCentavos: number;
};

export type DailyCloseoutSummary = {
    dateIso: string;
    currency: string;
    totalCollectedCentavos: number;
    paymentCount: number;
    byMethod: PaymentMethodBreakdown[];
    serviceRecordCount: number;
    totalGrossCentavos: number;
    totalVatExemptCentavos: number;
    totalDiscountCentavos: number;
    discountsByType: DiscountBreakdown[];
    totalNetBilledCentavos: number;
    syncedPaymentCount: number;
    pendingPaymentCount: number;
    provisionalPaymentCount: number;
    serviceRevenueCentavos: number;
    retailRevenueCentavos: number;
    completedSlipsCount: number;
    voidedSlipsCount: number;
    pendingCounterSalesCount: number;
};

export type RestoreBackupResult = {
    restoredFrom: string;
    safetyBackupPath: string;
    schemaVersion: number;
};

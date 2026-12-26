export type ThemeMode = 'light' | 'dark' | 'system';

export type SyncState = 'synced' | 'pending' | 'failed' | 'conflict';

export type OutboxStatus =
    'pending' | 'processing' | 'failed' | 'conflict' | 'synced';

export type CachedUserProfile = {
    id: string;
    name: string;
    email: string;
    role?: string | null;
    organizationName?: string | null;
    organizationSlogan?: string | null;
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
    lastError: string | null;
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

export type OrganizationCache = {
    id: string;
    name: string;
    slogan: string | null;
    address: string | null;
    contactEmail: string | null;
    taxStatus: 'non_vat' | 'vat_registered' | string;
    terminologyJson: string;
    enabledModulesJson: string;
    updatedAt: string;
};

export type ProviderCache = {
    id: string;
    name: string;
    role: string | null;
    isActive: boolean;
    updatedAt: string;
};

export type ServiceCache = {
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

export type ClientCache = {
    id: string;
    fullName: string;
    phone: string | null;
    email: string | null;
    pinnedAlert: string | null;
    metadataJson: string;
    syncState: SyncState;
    updatedAt: string;
};

export type AppointmentCache = {
    id: string;
    clientId: string;
    providerId: string | null;
    serviceId: string | null;
    scheduledAt: string;
    status: string;
    appointmentType: string;
    notes: string | null;
    syncState: SyncState;
    updatedAt: string;
};

export type ServiceRecordCache = {
    id: string;
    clientId: string;
    appointmentId: string | null;
    providerId: string | null;
    serviceName: string;
    grossFeeCentavos: number;
    vatExemptCentavos: number;
    discountType: string;
    discountAmountCentavos: number;
    netPayableCentavos: number;
    oscaPwdId: string | null;
    summary: string | null;
    notes: string | null;
    dentalDataJson: string | null;
    recordedAt: string;
    syncState: SyncState;
    updatedAt: string;
};

export type PaymentCache = {
    id: string;
    serviceRecordId: string;
    clientId: string;
    amountCentavos: number;
    method: string;
    status: string;
    provisionalReceiptNo: string | null;
    officialReceiptNo: string | null;
    paidAt: string;
    syncState: SyncState;
    updatedAt: string;
};

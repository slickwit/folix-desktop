import type { QueryClient } from '@tanstack/react-query';

import {
    ApiError,
    fetchBootstrap,
    fetchCurrentSession,
    pushSyncBatch,
} from '@/lib/api-client';
import {
    applyBootstrapPayload,
    applySyncResults,
    getAuthToken,
    listPendingOutboxItems,
    markOutboxItemsFailed,
} from '@/lib/tauri-db';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import type { StockWarning, SyncOperationWire } from '@/types/folix';

export const SYNC_QUERY_KEYS = [
    ['workspace-snapshot'],
    ['appointments'],
    ['clients'],
    ['client-detail'],
    ['service-records'],
    ['payments'],
    ['products'],
    ['inventory-summary'],
    ['product-detail'],
    ['counter-sales'],
    ['daily-closeout'],
    ['sync-outbox'],
    ['app-bootstrap'],
] as const;

export type SyncRunOutcome = {
    status: 'synced' | 'skipped' | 'auth_expired' | 'error';
    pushed: number;
    conflicts: number;
    stockWarnings?: StockWarning[];
    message?: string;
};

let activeSync: Promise<SyncRunOutcome> | null = null;
let debouncedTimer: number | null = null;

export async function invalidateWorkspaceQueries(
    queryClient: QueryClient,
): Promise<void> {
    await Promise.all(
        SYNC_QUERY_KEYS.map((queryKey) =>
            queryClient.invalidateQueries({ queryKey }),
        ),
    );
}

/**
 * Single-flight bidirectional sync engine: always Push first, then Pull.
 */
export function runBidirectionalSync(
    queryClient: QueryClient,
    options?: { forceFullBootstrap?: boolean },
): Promise<SyncRunOutcome> {
    if (activeSync) {
        return activeSync;
    }

    activeSync = executeSync(queryClient, options).finally(() => {
        activeSync = null;
    });

    return activeSync;
}

async function executeSync(
    queryClient: QueryClient,
    options?: { forceFullBootstrap?: boolean },
): Promise<SyncRunOutcome> {
    const store = useSyncStore.getState();

    if (!store.isOnline) {
        return { status: 'skipped', pushed: 0, conflicts: 0 };
    }
    if (!store.hasSession || store.authExpired) {
        return { status: 'skipped', pushed: 0, conflicts: 0 };
    }

    const token = await getAuthToken();
    if (!token || token === 'dev-local-token') {
        return { status: 'skipped', pushed: 0, conflicts: 0 };
    }

    store.setSyncing(true);
    store.setLastSyncError(null);

    let pushed = 0;
    let conflicts = 0;
    const stockWarnings: StockWarning[] = [];
    let pendingKeys: string[] = [];

    try {
        // 1. Push pending outbox mutations first (chronological order).
        const pending = await listPendingOutboxItems();
        if (pending.length > 0) {
            pendingKeys = pending.map((item) => item.idempotencyKey);
            const operations: SyncOperationWire[] = pending.map((item) => {
                let parsedPayload: Record<string, unknown>;
                try {
                    parsedPayload = JSON.parse(item.payloadJson) as Record<
                        string,
                        unknown
                    >;
                } catch {
                    parsedPayload = {};
                }
                return {
                    idempotency_key: item.idempotencyKey,
                    entity_type: item.entityType,
                    entity_id: item.entityId,
                    action: item.action,
                    payload: parsedPayload,
                    client_created_at: item.createdAt,
                };
            });

            const pushResponse = await pushSyncBatch({
                apiBaseUrl: store.apiBaseUrl,
                token,
                deviceId: store.deviceId,
                operations,
            });

            pushed = pushResponse.results.length;
            conflicts = pushResponse.results.filter(
                (r) => r.status === 'conflict',
            ).length;

            for (const res of pushResponse.results) {
                if (
                    res.status === 'applied' &&
                    res.entity_type === 'counter_sale' &&
                    res.record &&
                    Array.isArray(res.record.stock_warnings)
                ) {
                    for (const raw of res.record.stock_warnings) {
                        if (
                            raw &&
                            typeof raw === 'object' &&
                            typeof (raw as Record<string, unknown>)
                                .product_id === 'string'
                        ) {
                            const entry = raw as Record<string, unknown>;
                            stockWarnings.push({
                                productId: entry.product_id as string,
                                productName:
                                    typeof entry.product_name === 'string'
                                        ? entry.product_name
                                        : 'Product',
                                sku:
                                    typeof entry.sku === 'string'
                                        ? entry.sku
                                        : null,
                                stockOnHand:
                                    typeof entry.stock_on_hand === 'number'
                                        ? entry.stock_on_hand
                                        : 0,
                            });
                        }
                    }
                }
            }

            await applySyncResults(
                pushResponse.results,
                pushResponse.server_time,
            );
            // Clear pendingKeys once push results are safely persisted.
            pendingKeys = [];
        }

        // 2. Pull delta (or initial) bootstrap from Laravel.
        await useSyncStore.getState().refreshBootstrap();
        const latestSince = options?.forceFullBootstrap
            ? null
            : useSyncStore.getState().lastSyncedAt;

        const bootstrapPayload = await fetchBootstrap({
            apiBaseUrl: store.apiBaseUrl,
            token,
            since: latestSince,
        });

        await applyBootstrapPayload(bootstrapPayload);

        // 3. Refresh store counts and active TanStack Query caches.
        await useSyncStore.getState().refreshBootstrap();
        await invalidateWorkspaceQueries(queryClient);

        if (stockWarnings.length > 0) {
            useSyncStore.getState().setLastStockWarnings(stockWarnings);
            toast.warning(
                `${stockWarnings.length} product${stockWarnings.length === 1 ? '' : 's'} went negative after sync`,
                stockWarnings
                    .map((w) => `${w.productName} (${w.stockOnHand})`)
                    .join(', '),
            );
        }

        const msg =
            conflicts > 0
                ? `Synced with ${conflicts} conflict${conflicts === 1 ? '' : 's'}`
                : pushed > 0
                  ? `Synced ${pushed} change${pushed === 1 ? '' : 's'}`
                  : 'Up to date';

        useSyncStore.getState().setSyncStatusMessage(msg);
        useSyncStore.getState().setAuthExpired(false);

        return {
            status: 'synced',
            pushed,
            conflicts,
            stockWarnings,
            message: msg,
        };
    } catch (err) {
        if (err instanceof ApiError && err.status === 401) {
            useSyncStore.getState().setAuthExpired(true);
            useSyncStore
                .getState()
                .setLastSyncError(
                    'Session expired. Please sign in again to resume syncing.',
                );
            return {
                status: 'auth_expired',
                pushed,
                conflicts,
                message: err.message,
            };
        }

        const errorMessage =
            err instanceof Error ? err.message : 'Sync failed unexpectedly.';

        if (pendingKeys.length > 0) {
            await markOutboxItemsFailed(pendingKeys, errorMessage).catch(
                () => undefined,
            );
        }

        useSyncStore.getState().setLastSyncError(errorMessage);
        await useSyncStore.getState().refreshBootstrap();
        await queryClient.invalidateQueries({ queryKey: ['sync-outbox'] });
        await queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] });

        return {
            status: 'error',
            pushed,
            conflicts,
            message: errorMessage,
        };
    } finally {
        useSyncStore.getState().setSyncing(false);
    }
}

export function scheduleDebouncedSync(
    queryClient: QueryClient,
    delayMs = 1500,
): void {
    if (debouncedTimer !== null) {
        window.clearTimeout(debouncedTimer);
    }

    debouncedTimer = window.setTimeout(() => {
        debouncedTimer = null;
        void runBidirectionalSync(queryClient);
    }, delayMs);
}

/**
 * Silent session validation for offline-relaunch support.
 * Only flags `authExpired = true` on HTTP 401 — never clears outbox or logs out on network errors.
 */
export async function verifySessionSilently(
    queryClient: QueryClient,
): Promise<void> {
    const store = useSyncStore.getState();
    if (!store.isOnline || !store.hasSession) {
        return;
    }

    const token = await getAuthToken();
    if (!token || token === 'dev-local-token') {
        return;
    }

    try {
        const me = await fetchCurrentSession({
            apiBaseUrl: store.apiBaseUrl,
            token,
        });
        useSyncStore.getState().setAuthExpired(false);
        await useSyncStore.getState().saveSession({
            token,
            apiBaseUrl: store.apiBaseUrl,
            activeOrgId: me.organization.id,
            userProfileJson: JSON.stringify({
                id: me.user.id,
                name: me.user.name,
                email: me.user.email,
                role: me.user.role,
                organizationName: me.organization.name,
                organizationSlogan: me.organization.slogan,
                permissions: me.user.permissions,
            }),
        });
        void runBidirectionalSync(queryClient);
    } catch (err) {
        if (err instanceof ApiError && err.status === 401) {
            useSyncStore.getState().setAuthExpired(true);
            useSyncStore
                .getState()
                .setLastSyncError(
                    'Session expired. Please sign in again to resume syncing.',
                );
        }
    }
}

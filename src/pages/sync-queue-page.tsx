import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
    AlertTriangle,
    Check,
    CheckCircle2,
    Copy,
    Database,
    RefreshCw,
    RotateCcw,
    Save,
    Wifi,
    WifiOff,
} from 'lucide-react';
import { useEffect, useState } from 'react';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { formatPhpCentavos } from '@/lib/billing-math';
import {
    invalidateWorkspaceQueries,
    runBidirectionalSync,
} from '@/lib/sync-engine';
import {
    discardConflictItem,
    getAppBootstrapState,
    isTauriRuntime,
    listOutboxItems,
    retryAllFailedOutbox,
    retryOutboxItem,
} from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';
import type { OutboxItem } from '@/types/folix';

type FilterTab = 'all' | 'pending' | 'failed' | 'conflict';

const FILTER_TABS: { value: FilterTab; label: string }[] = [
    { value: 'all', label: 'All' },
    { value: 'pending', label: 'Pending' },
    { value: 'failed', label: 'Failed' },
    { value: 'conflict', label: 'Conflict' },
];

function statusBadgeVariant(status: string) {
    switch (status) {
        case 'synced':
            return 'success' as const;
        case 'pending':
            return 'info' as const;
        case 'failed':
            return 'warning' as const;
        case 'conflict':
            return 'danger' as const;
        default:
            return 'secondary' as const;
    }
}

function formatJsonPreview(raw: string): string {
    try {
        return JSON.stringify(JSON.parse(raw), null, 2);
    } catch {
        return raw;
    }
}

function formatTimestamp(iso: string | null): string {
    if (!iso) {
        return 'Never synced';
    }
    const parsed = new Date(iso);
    if (Number.isNaN(parsed.getTime())) {
        return iso;
    }
    return parsed.toLocaleString();
}

function parseConflictDetails(item: OutboxItem): {
    confirmedPaidCentavos: number | null;
    remainingBalanceCentavos: number | null;
    serverRecordJson: string | null;
} {
    if (!item.conflictPayloadJson) {
        return {
            confirmedPaidCentavos: null,
            remainingBalanceCentavos: null,
            serverRecordJson: null,
        };
    }

    try {
        const parsed = JSON.parse(item.conflictPayloadJson) as Record<
            string,
            unknown
        >;
        return {
            confirmedPaidCentavos:
                typeof parsed.confirmed_paid_centavos === 'number'
                    ? parsed.confirmed_paid_centavos
                    : null,
            remainingBalanceCentavos:
                typeof parsed.remaining_balance_centavos === 'number'
                    ? parsed.remaining_balance_centavos
                    : null,
            serverRecordJson: JSON.stringify(parsed, null, 2),
        };
    } catch {
        return {
            confirmedPaidCentavos: null,
            remainingBalanceCentavos: null,
            serverRecordJson: item.conflictPayloadJson,
        };
    }
}

export function SyncQueuePage() {
    const queryClient = useQueryClient();
    const {
        isOnline,
        isSyncing,
        lastSyncError,
        lastStockWarnings,
        clearStockWarnings,
        hydrateFromBootstrap,
        updateApiBaseUrl,
    } = useSyncStore();

    const [filter, setFilter] = useState<FilterTab>('all');
    const [copied, setCopied] = useState(false);
    const [serverInput, setServerInput] = useState('');
    const [savingUrl, setSavingUrl] = useState(false);
    const [urlSavedNotice, setUrlSavedNotice] = useState<string | null>(null);
    const [busyItemId, setBusyItemId] = useState<string | null>(null);

    const bootstrapQuery = useQuery({
        queryKey: ['app-bootstrap'],
        queryFn: getAppBootstrapState,
    });

    const outboxQuery = useQuery({
        queryKey: ['sync-outbox', filter],
        queryFn: () => listOutboxItems(filter === 'all' ? undefined : filter),
    });

    useEffect(() => {
        if (bootstrapQuery.data) {
            hydrateFromBootstrap(bootstrapQuery.data);
            setServerInput(bootstrapQuery.data.apiBaseUrl);
        }
    }, [bootstrapQuery.data, hydrateFromBootstrap]);

    const bootstrap = bootstrapQuery.data;
    const outboxItems = outboxQuery.data ?? [];

    async function handleCopyDeviceId() {
        if (!bootstrap?.deviceId) {
            return;
        }
        await navigator.clipboard.writeText(bootstrap.deviceId);
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1800);
    }

    async function handleSaveUrl() {
        setSavingUrl(true);
        setUrlSavedNotice(null);
        try {
            const saved = await updateApiBaseUrl(serverInput);
            setServerInput(saved);
            setUrlSavedNotice('Server URL saved to SQLite.');
            await queryClient.invalidateQueries({
                queryKey: ['app-bootstrap'],
            });
            window.setTimeout(() => setUrlSavedNotice(null), 2500);
        } catch (err) {
            setUrlSavedNotice(
                err instanceof Error ? err.message : 'Failed to save URL.',
            );
        } finally {
            setSavingUrl(false);
        }
    }

    async function handleRefresh() {
        await invalidateWorkspaceQueries(queryClient);
    }

    async function handleSyncNow() {
        await runBidirectionalSync(queryClient);
    }

    async function handleRetryItem(id: string) {
        setBusyItemId(id);
        try {
            await retryOutboxItem(id);
            await handleRefresh();
            if (isOnline) {
                await runBidirectionalSync(queryClient);
            }
        } finally {
            setBusyItemId(null);
        }
    }

    async function handleRetryAllFailed() {
        setBusyItemId('__all__');
        try {
            await retryAllFailedOutbox();
            await handleRefresh();
            if (isOnline) {
                await runBidirectionalSync(queryClient);
            }
        } finally {
            setBusyItemId(null);
        }
    }

    async function handleResolveConflict(id: string) {
        setBusyItemId(id);
        try {
            await discardConflictItem(id);
            await useSyncStore.getState().refreshBootstrap();
            await handleRefresh();
        } finally {
            setBusyItemId(null);
        }
    }

    return (
        <div className="space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Sync Queue &amp; Conflict Resolver
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Live outbox in{' '}
                        <span className="font-mono text-xs">
                            folix-desktop.db
                        </span>{' '}
                        {isTauriRuntime() ? (
                            <Badge variant="tagAccent" className="ml-1">
                                SQLite (Rust IPC)
                            </Badge>
                        ) : (
                            <Badge variant="tagWarning" className="ml-1">
                                Browser Preview Fallback
                            </Badge>
                        )}
                    </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                    {(bootstrap?.failedOutboxCount ?? 0) > 0 && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busyItemId === '__all__'}
                            onClick={() => void handleRetryAllFailed()}
                        >
                            <RotateCcw className="size-3.5" />
                            Retry All Failed
                        </Button>
                    )}

                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => void handleRefresh()}
                    >
                        <RefreshCw
                            className={cn(
                                'size-3.5',
                                outboxQuery.isFetching && 'animate-spin',
                            )}
                        />
                        Refresh
                    </Button>

                    <Button
                        type="button"
                        size="sm"
                        disabled={!isOnline || isSyncing}
                        onClick={() => void handleSyncNow()}
                    >
                        <RefreshCw
                            className={cn(
                                'size-3.5',
                                isSyncing && 'animate-spin',
                            )}
                        />
                        {isSyncing ? 'Syncing...' : 'Sync Now'}
                    </Button>
                </div>
            </div>

            {lastSyncError && (
                <div
                    role="alert"
                    className="flex items-start gap-2 rounded-xl border border-red-600/20 bg-status-danger px-4 py-3 text-xs text-status-danger-foreground dark:border-red-400/25"
                >
                    <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                    <span>{lastSyncError}</span>
                </div>
            )}

            {lastStockWarnings.length > 0 && (
                <div
                    role="status"
                    className="flex flex-wrap items-start justify-between gap-3 rounded-xl border border-amber-600/25 bg-status-warning px-4 py-3 text-xs text-status-warning-foreground dark:border-amber-400/30"
                >
                    <div className="space-y-1">
                        <p className="flex items-center gap-2 font-semibold">
                            <AlertTriangle className="size-4 shrink-0" />
                            Offline sale pushed stock below zero
                        </p>
                        <ul className="list-disc space-y-0.5 pl-6">
                            {lastStockWarnings.map((w) => (
                                <li key={`${w.productId}-${w.stockOnHand}`}>
                                    <span className="font-medium">
                                        {w.productName}
                                    </span>
                                    {w.sku ? ` (${w.sku})` : ''} — server stock
                                    is now{' '}
                                    <span className="font-mono font-semibold">
                                        {w.stockOnHand}
                                    </span>
                                    . Reconcile in Inventory.
                                </li>
                            ))}
                        </ul>
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        size="xs"
                        onClick={clearStockWarnings}
                    >
                        Dismiss
                    </Button>
                </div>
            )}

            <div className="grid gap-4 lg:grid-cols-2">
                <Card>
                    <CardHeader className="pb-3">
                        <div className="flex items-center justify-between gap-2">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Database className="size-4 text-primary" />
                                Device &amp; Connection
                            </CardTitle>
                            <Badge variant={isOnline ? 'success' : 'danger'}>
                                {isOnline ? (
                                    <Wifi className="size-3" />
                                ) : (
                                    <WifiOff className="size-3" />
                                )}
                                {isOnline ? 'Online' : 'Offline'}
                            </Badge>
                        </div>
                        <CardDescription>
                            Authoritative sync cursor stored in local
                            `app_meta`.
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="space-y-1">
                            <Label className="text-xs text-muted-foreground">
                                Device UUID
                            </Label>
                            <div className="flex items-center gap-2">
                                <code className="flex-1 truncate rounded-lg border border-border bg-muted/50 px-3 py-1.5 font-mono text-xs">
                                    {bootstrap?.deviceId ?? 'Loading...'}
                                </code>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="icon-sm"
                                    onClick={() => void handleCopyDeviceId()}
                                    aria-label="Copy device ID"
                                >
                                    {copied ? (
                                        <Check className="size-3.5 text-primary" />
                                    ) : (
                                        <Copy className="size-3.5" />
                                    )}
                                </Button>
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label
                                htmlFor="sync-api-base-url"
                                className="text-xs text-muted-foreground"
                            >
                                API Base URL
                            </Label>
                            <div className="flex items-center gap-2">
                                <Input
                                    id="sync-api-base-url"
                                    value={serverInput}
                                    onChange={(e) =>
                                        setServerInput(e.target.value)
                                    }
                                    placeholder="https://app.folix.ph"
                                    className="font-mono text-xs"
                                />
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    disabled={savingUrl || !serverInput.trim()}
                                    onClick={() => void handleSaveUrl()}
                                >
                                    <Save className="size-3.5" />
                                    Save
                                </Button>
                            </div>
                            {urlSavedNotice && (
                                <p className="text-xs text-muted-foreground">
                                    {urlSavedNotice}
                                </p>
                            )}
                        </div>

                        <div className="flex items-center justify-between border-t border-border pt-3 text-xs">
                            <span className="text-muted-foreground">
                                Last Synced
                            </span>
                            <span className="font-medium text-foreground">
                                {formatTimestamp(
                                    bootstrap?.lastSyncedAt ?? null,
                                )}
                            </span>
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader className="pb-3">
                        <CardTitle className="text-base">
                            Outbox Summary
                        </CardTitle>
                        <CardDescription>
                            Live counts aggregated from `sync_outbox`.
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="grid grid-cols-3 gap-3">
                        <div className="rounded-xl border border-sky-600/20 bg-status-info p-4 dark:border-sky-400/25">
                            <p className="text-xs font-medium text-status-info-foreground">
                                Pending
                            </p>
                            <p className="mt-1 font-mono text-2xl font-bold text-status-info-foreground tabular-nums">
                                {bootstrap?.pendingOutboxCount ?? 0}
                            </p>
                        </div>
                        <div className="rounded-xl border border-amber-600/25 bg-status-warning p-4 dark:border-amber-400/25">
                            <p className="text-xs font-medium text-status-warning-foreground">
                                Failed
                            </p>
                            <p className="mt-1 font-mono text-2xl font-bold text-status-warning-foreground tabular-nums">
                                {bootstrap?.failedOutboxCount ?? 0}
                            </p>
                        </div>
                        <div className="rounded-xl border border-red-600/20 bg-status-danger p-4 dark:border-red-400/25">
                            <p className="text-xs font-medium text-status-danger-foreground">
                                Conflicts
                            </p>
                            <p className="mt-1 font-mono text-2xl font-bold text-status-danger-foreground tabular-nums">
                                {bootstrap?.conflictOutboxCount ?? 0}
                            </p>
                        </div>
                    </CardContent>
                </Card>
            </div>

            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                    <div>
                        <CardTitle className="text-base">
                            Queued Mutations (`sync_outbox`)
                        </CardTitle>
                        <CardDescription>
                            Failed items can be retried; conflicts show server
                            state for safe resolution.
                        </CardDescription>
                    </div>
                    <div className="flex items-center gap-1 rounded-lg border border-border bg-muted/50 p-1">
                        {FILTER_TABS.map((tab) => (
                            <Button
                                key={tab.value}
                                type="button"
                                size="xs"
                                variant={
                                    filter === tab.value ? 'default' : 'ghost'
                                }
                                onClick={() => setFilter(tab.value)}
                            >
                                {tab.label}
                            </Button>
                        ))}
                    </div>
                </CardHeader>
                <CardContent>
                    {outboxItems.length === 0 ? (
                        <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                            <CheckCircle2 className="mb-3 size-8 text-primary" />
                            <p className="text-sm font-medium text-foreground">
                                {filter === 'all'
                                    ? 'All changes synced'
                                    : `No ${filter} mutations`}
                            </p>
                            <p className="mt-1 max-w-md text-xs text-muted-foreground">
                                Every offline front-desk mutation queues here
                                with an idempotency key until acknowledged by
                                Laravel.
                            </p>
                        </div>
                    ) : (
                        <div className="space-y-3">
                            {outboxItems.map((item) => {
                                const isConflict = item.status === 'conflict';
                                const isFailed = item.status === 'failed';
                                const conflictInfo = isConflict
                                    ? parseConflictDetails(item)
                                    : null;

                                return (
                                    <div
                                        key={item.id}
                                        className="rounded-xl border border-border bg-background/60 p-4"
                                    >
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <Badge
                                                    variant={statusBadgeVariant(
                                                        item.status,
                                                    )}
                                                >
                                                    {item.status}
                                                </Badge>
                                                <Badge variant="tag">
                                                    {item.entityType}
                                                </Badge>
                                                <Badge variant="tagAccent">
                                                    {item.action}
                                                </Badge>
                                                {item.errorCode && (
                                                    <Badge variant="danger">
                                                        {item.errorCode}
                                                    </Badge>
                                                )}
                                                <span className="font-mono text-xs text-foreground">
                                                    {item.entityId}
                                                </span>
                                            </div>

                                            <div className="flex items-center gap-2">
                                                <span className="text-xs text-muted-foreground">
                                                    {formatTimestamp(
                                                        item.createdAt,
                                                    )}
                                                </span>
                                                {isFailed && (
                                                    <Button
                                                        type="button"
                                                        variant="outline"
                                                        size="xs"
                                                        disabled={
                                                            busyItemId ===
                                                            item.id
                                                        }
                                                        onClick={() =>
                                                            void handleRetryItem(
                                                                item.id,
                                                            )
                                                        }
                                                    >
                                                        <RotateCcw className="size-3" />
                                                        Retry
                                                    </Button>
                                                )}
                                                {isConflict && (
                                                    <Button
                                                        type="button"
                                                        variant="destructive"
                                                        size="xs"
                                                        disabled={
                                                            busyItemId ===
                                                            item.id
                                                        }
                                                        onClick={() =>
                                                            void handleResolveConflict(
                                                                item.id,
                                                            )
                                                        }
                                                    >
                                                        Accept Server State
                                                        &amp; Resolve
                                                    </Button>
                                                )}
                                            </div>
                                        </div>

                                        <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1 font-mono text-[11px] text-muted-foreground">
                                            <span>
                                                Key: {item.idempotencyKey}
                                            </span>
                                            <span>
                                                Retries: {item.retryCount}
                                            </span>
                                        </div>

                                        {item.lastError && (
                                            <div
                                                className={cn(
                                                    'mt-2 space-y-1 rounded-md border px-2.5 py-1.5 text-xs',
                                                    isConflict
                                                        ? 'border-red-600/20 bg-status-danger text-status-danger-foreground dark:border-red-400/25'
                                                        : 'border-amber-600/25 bg-status-warning text-status-warning-foreground dark:border-amber-400/30',
                                                )}
                                            >
                                                <p>{item.lastError}</p>
                                                {item.errorCode ===
                                                    'module_disabled' && (
                                                    <p className="text-[11px] opacity-85">
                                                        Enable this module in
                                                        Web Back-Office →
                                                        Settings → Modules &amp;
                                                        Add-Ons, then click
                                                        Retry.
                                                    </p>
                                                )}
                                                {item.errorCode ===
                                                    'forbidden' && (
                                                    <p className="text-[11px] opacity-85">
                                                        Your role does not have
                                                        permission for this
                                                        action. Ask a workspace
                                                        owner to review access.
                                                    </p>
                                                )}
                                            </div>
                                        )}

                                        {isConflict && conflictInfo ? (
                                            <div className="mt-3 grid gap-3 lg:grid-cols-2">
                                                <div className="space-y-1">
                                                    <p className="text-[11px] font-semibold text-muted-foreground uppercase">
                                                        Local Queued Mutation
                                                    </p>
                                                    <pre className="overflow-x-auto rounded-lg border border-border bg-muted/40 p-2.5 font-mono text-[11px] leading-relaxed text-foreground">
                                                        {formatJsonPreview(
                                                            item.payloadJson,
                                                        )}
                                                    </pre>
                                                </div>
                                                <div className="space-y-1">
                                                    <p className="text-[11px] font-semibold text-muted-foreground uppercase">
                                                        Server Authoritative
                                                        State
                                                    </p>
                                                    {conflictInfo.remainingBalanceCentavos !==
                                                        null && (
                                                        <div className="mb-1.5 flex flex-wrap gap-2 text-xs">
                                                            {conflictInfo.confirmedPaidCentavos !==
                                                                null && (
                                                                <Badge variant="tagAccent">
                                                                    Paid:{' '}
                                                                    {formatPhpCentavos(
                                                                        conflictInfo.confirmedPaidCentavos,
                                                                    )}
                                                                </Badge>
                                                            )}
                                                            <Badge variant="tagWarning">
                                                                Remaining:{' '}
                                                                {formatPhpCentavos(
                                                                    conflictInfo.remainingBalanceCentavos,
                                                                )}
                                                            </Badge>
                                                        </div>
                                                    )}
                                                    <pre className="overflow-x-auto rounded-lg border border-border bg-muted/40 p-2.5 font-mono text-[11px] leading-relaxed text-foreground">
                                                        {conflictInfo.serverRecordJson ??
                                                            'No server snapshot provided.'}
                                                    </pre>
                                                </div>
                                            </div>
                                        ) : (
                                            <pre className="mt-2 overflow-x-auto rounded-lg border border-border bg-muted/40 p-2.5 font-mono text-[11px] leading-relaxed text-foreground">
                                                {formatJsonPreview(
                                                    item.payloadJson,
                                                )}
                                            </pre>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}

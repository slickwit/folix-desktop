import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';

import type {
    AppBootstrapState,
    AuthSessionInput,
    EnqueueOutboxInput,
    OutboxItem,
} from '@/types/folix';

const BROWSER_META_KEY = 'folix-desktop-browser-meta';
const BROWSER_OUTBOX_KEY = 'folix-desktop-browser-outbox';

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

export async function getAppBootstrapState(): Promise<AppBootstrapState> {
    if (isTauriRuntime()) {
        return invoke<AppBootstrapState>('get_app_bootstrap_state');
    }

    return buildBrowserBootstrap(readBrowserMeta(), readBrowserOutbox());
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

    const meta = readBrowserMeta();
    meta.activeOrgId = null;
    meta.userProfileJson = null;
    meta.hasSession = false;
    writeBrowserMeta(meta);

    return buildBrowserBootstrap(meta, readBrowserOutbox());
}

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
        lastError: null,
        createdAt: now,
        updatedAt: now,
    };

    const items = [item, ...readBrowserOutbox()];
    writeBrowserOutbox(items);
    return item;
}

export async function openExternalUrl(url: string): Promise<void> {
    if (isTauriRuntime()) {
        await openUrl(url);
        return;
    }

    window.open(url, '_blank', 'noopener,noreferrer');
}

import { create } from 'zustand';

import { logoutSanctum } from '@/lib/api-client';
import {
    clearAuthSession,
    getAppBootstrapState,
    getAuthToken,
    saveAuthSession,
    setApiBaseUrl,
} from '@/lib/tauri-db';
import type {
    AppBootstrapState,
    AuthSessionInput,
    CachedUserProfile,
    StockWarning,
} from '@/types/folix';

function parseUserProfile(json: string | null): CachedUserProfile | null {
    if (!json) {
        return null;
    }
    try {
        return JSON.parse(json) as CachedUserProfile;
    } catch {
        return null;
    }
}

type SyncStoreState = {
    isOnline: boolean;
    isSyncing: boolean;
    isBlockingSync: boolean;
    authExpired: boolean;
    bootstrapLoaded: boolean;
    bootstrapError: string | null;
    deviceId: string;
    apiBaseUrl: string;
    lastSyncedAt: string | null;
    activeOrgId: string | null;
    userProfile: CachedUserProfile | null;
    hasSession: boolean;
    pendingCount: number;
    failedCount: number;
    conflictCount: number;
    lastSyncError: string | null;
    syncStatusMessage: string | null;
    lastStockWarnings: StockWarning[];

    setOnline: (online: boolean) => void;
    setSyncing: (syncing: boolean) => void;
    setBlockingSync: (blocking: boolean) => void;
    setAuthExpired: (expired: boolean) => void;
    setLastSyncError: (error: string | null) => void;
    setSyncStatusMessage: (message: string | null) => void;
    setLastStockWarnings: (warnings: StockWarning[]) => void;
    clearStockWarnings: () => void;
    hydrateFromBootstrap: (state: AppBootstrapState) => void;
    refreshBootstrap: () => Promise<void>;
    saveSession: (input: AuthSessionInput) => Promise<void>;
    signOut: () => Promise<void>;
    updateApiBaseUrl: (url: string) => Promise<string>;
};

export const useSyncStore = create<SyncStoreState>((set, get) => ({
    isOnline: typeof navigator !== 'undefined' ? navigator.onLine : true,
    isSyncing: false,
    isBlockingSync: false,
    authExpired: false,
    bootstrapLoaded: false,
    bootstrapError: null,
    deviceId: '',
    apiBaseUrl: import.meta.env.DEV
        ? 'http://localhost:8000'
        : 'https://app.folix.ph',
    lastSyncedAt: null,
    activeOrgId: null,
    userProfile: null,
    hasSession: false,
    pendingCount: 0,
    failedCount: 0,
    conflictCount: 0,
    lastSyncError: null,
    syncStatusMessage: null,
    lastStockWarnings: [],

    setOnline: (online) => set({ isOnline: online }),
    setSyncing: (syncing) => set({ isSyncing: syncing }),
    setBlockingSync: (blocking) => set({ isBlockingSync: blocking }),
    setAuthExpired: (expired) => set({ authExpired: expired }),
    setLastSyncError: (error) => set({ lastSyncError: error }),
    setSyncStatusMessage: (message) => set({ syncStatusMessage: message }),
    setLastStockWarnings: (warnings) => set({ lastStockWarnings: warnings }),
    clearStockWarnings: () => set({ lastStockWarnings: [] }),

    hydrateFromBootstrap: (state) =>
        set({
            bootstrapLoaded: true,
            bootstrapError: null,
            deviceId: state.deviceId,
            apiBaseUrl: state.apiBaseUrl,
            lastSyncedAt: state.lastSyncedAt,
            activeOrgId: state.activeOrgId,
            userProfile: parseUserProfile(state.userProfileJson),
            hasSession: state.hasSession,
            pendingCount: state.pendingOutboxCount,
            failedCount: state.failedOutboxCount,
            conflictCount: state.conflictOutboxCount,
        }),

    refreshBootstrap: async () => {
        try {
            const state = await getAppBootstrapState();
            get().hydrateFromBootstrap(state);
        } catch (err) {
            set({
                bootstrapLoaded: true,
                bootstrapError:
                    err instanceof Error
                        ? err.message
                        : 'Failed to load local database state.',
            });
        }
    },

    saveSession: async (input) => {
        const state = await saveAuthSession(input);
        get().hydrateFromBootstrap(state);
        set({ authExpired: false, lastSyncError: null });
    },

    signOut: async () => {
        const { isOnline, apiBaseUrl } = get();
        if (isOnline) {
            try {
                const token = await getAuthToken();
                if (token && token !== 'dev-local-token') {
                    await logoutSanctum({ apiBaseUrl, token });
                }
            } catch {
                // Best-effort remote logout; always clear local session cleanly.
            }
        }

        const state = await clearAuthSession();
        get().hydrateFromBootstrap(state);
        set({
            authExpired: false,
            lastSyncError: null,
            syncStatusMessage: null,
            lastStockWarnings: [],
        });
    },

    updateApiBaseUrl: async (url) => {
        const normalized = await setApiBaseUrl(url);
        set({ apiBaseUrl: normalized });
        return normalized;
    },
}));

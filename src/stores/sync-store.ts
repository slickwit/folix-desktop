import { create } from 'zustand';

import { triggerSyncStub } from '@/lib/api-client';
import {
    clearAuthSession,
    getAppBootstrapState,
    saveAuthSession,
    setApiBaseUrl,
} from '@/lib/tauri-db';
import type {
    AppBootstrapState,
    AuthSessionInput,
    CachedUserProfile,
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
    syncStatusMessage: string | null;

    setOnline: (online: boolean) => void;
    hydrateFromBootstrap: (state: AppBootstrapState) => void;
    refreshBootstrap: () => Promise<void>;
    saveSession: (input: AuthSessionInput) => Promise<void>;
    signOut: () => Promise<void>;
    updateApiBaseUrl: (url: string) => Promise<string>;
    triggerManualSync: () => Promise<void>;
};

export const useSyncStore = create<SyncStoreState>((set, get) => ({
    isOnline: typeof navigator !== 'undefined' ? navigator.onLine : true,
    isSyncing: false,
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
    syncStatusMessage: null,

    setOnline: (online) => set({ isOnline: online }),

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
    },

    signOut: async () => {
        const state = await clearAuthSession();
        get().hydrateFromBootstrap(state);
        set({ syncStatusMessage: null });
    },

    updateApiBaseUrl: async (url) => {
        const normalized = await setApiBaseUrl(url);
        set({ apiBaseUrl: normalized });
        return normalized;
    },

    triggerManualSync: async () => {
        const { isOnline, isSyncing, apiBaseUrl } = get();
        if (!isOnline || isSyncing) {
            return;
        }

        set({ isSyncing: true, syncStatusMessage: null });
        try {
            const result = await triggerSyncStub(apiBaseUrl);
            await get().refreshBootstrap();
            set({ syncStatusMessage: result.message });
        } finally {
            set({ isSyncing: false });
        }
    },
}));

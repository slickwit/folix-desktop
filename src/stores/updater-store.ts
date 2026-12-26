import type { Update } from '@tauri-apps/plugin-updater';
import { create } from 'zustand';

export type UpdaterStatus =
    | 'idle'
    | 'checking'
    | 'up_to_date'
    | 'available'
    | 'downloading'
    | 'installing'
    | 'unavailable'
    | 'error';

type UpdaterStoreState = {
    status: UpdaterStatus;
    availableVersion: string | null;
    releaseNotes: string | null;
    releaseDate: string | null;
    downloadProgress: number;
    message: string | null;
    bannerDismissed: boolean;
    pendingUpdate: Update | null;

    setState: (patch: Partial<UpdaterStoreState>) => void;
    dismissBanner: () => void;
    reset: () => void;
};

export const useUpdaterStore = create<UpdaterStoreState>((set) => ({
    status: 'idle',
    availableVersion: null,
    releaseNotes: null,
    releaseDate: null,
    downloadProgress: 0,
    message: null,
    bannerDismissed: false,
    pendingUpdate: null,

    setState: (patch) => set(patch),
    dismissBanner: () => set({ bannerDismissed: true }),
    reset: () =>
        set({
            status: 'idle',
            availableVersion: null,
            releaseNotes: null,
            releaseDate: null,
            downloadProgress: 0,
            message: null,
            bannerDismissed: false,
            pendingUpdate: null,
        }),
}));

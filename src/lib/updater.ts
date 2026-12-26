import { relaunch } from '@tauri-apps/plugin-process';
import { check } from '@tauri-apps/plugin-updater';

import { isTauriRuntime } from '@/lib/tauri-db';
import { useSyncStore } from '@/stores/sync-store';
import { useUpdaterStore } from '@/stores/updater-store';

function classifyUpdaterError(err: unknown): {
    status: 'unavailable' | 'error';
    message: string;
} {
    const raw = err instanceof Error ? err.message : String(err ?? '');
    const lower = raw.toLowerCase();

    if (
        lower.includes('pubkey') ||
        lower.includes('public key') ||
        lower.includes('signature') ||
        lower.includes('base64') ||
        lower.includes('empty key')
    ) {
        return {
            status: 'unavailable',
            message:
                'Auto-updates are not configured for this build yet (missing release signing key).',
        };
    }

    if (
        lower.includes('404') ||
        lower.includes('not found') ||
        lower.includes('no release')
    ) {
        return {
            status: 'unavailable',
            message:
                'No published update manifest was found yet. Check back after the next release.',
        };
    }

    if (
        lower.includes('network') ||
        lower.includes('dns') ||
        lower.includes('timed out') ||
        lower.includes('failed to fetch') ||
        lower.includes('connect')
    ) {
        return {
            status: 'error',
            message:
                'Could not reach the update server. Check your internet connection and try again.',
        };
    }

    return {
        status: 'error',
        message: raw || 'Unable to check for updates right now.',
    };
}

export async function checkForAppUpdate(): Promise<void> {
    const store = useUpdaterStore.getState();
    const sync = useSyncStore.getState();

    if (sync.isBlockingSync || sync.isSyncing) {
        store.setState({
            status: 'error',
            message: 'Wait for the active sync to finish before checking.',
        });
        return;
    }

    if (!isTauriRuntime()) {
        store.setState({
            status: 'unavailable',
            message:
                'In-app updates are only available in the installed desktop app.',
        });
        return;
    }

    if (!sync.isOnline) {
        store.setState({
            status: 'error',
            message: 'You are offline. Reconnect to check for updates.',
        });
        return;
    }

    store.setState({
        status: 'checking',
        message: 'Checking for updates...',
        downloadProgress: 0,
    });

    try {
        const update = await check();
        if (!update) {
            store.setState({
                status: 'up_to_date',
                availableVersion: null,
                releaseNotes: null,
                releaseDate: null,
                pendingUpdate: null,
                message: 'You are running the latest version.',
            });
            return;
        }

        store.setState({
            status: 'available',
            availableVersion: update.version,
            releaseNotes: update.body ?? null,
            releaseDate: update.date ?? null,
            pendingUpdate: update,
            bannerDismissed: false,
            message: `Version v${update.version} is ready to download.`,
        });
    } catch (err) {
        const classified = classifyUpdaterError(err);
        store.setState({
            status: classified.status,
            pendingUpdate: null,
            message: classified.message,
        });
    }
}

export async function downloadAndInstallUpdate(): Promise<void> {
    const store = useUpdaterStore.getState();
    const sync = useSyncStore.getState();

    if (sync.isBlockingSync || sync.isSyncing) {
        store.setState({
            message:
                'Please wait for the active sync to finish before installing.',
        });
        return;
    }

    const update = store.pendingUpdate;
    if (!update) {
        return;
    }

    let downloaded = 0;
    let total = 0;

    store.setState({
        status: 'downloading',
        downloadProgress: 0,
        message: `Downloading v${update.version}...`,
    });

    try {
        await update.downloadAndInstall((event) => {
            if (event.event === 'Started') {
                total = event.data.contentLength ?? 0;
                downloaded = 0;
                useUpdaterStore.getState().setState({
                    status: 'downloading',
                    downloadProgress: 0,
                });
            } else if (event.event === 'Progress') {
                downloaded += event.data.chunkLength;
                const pct =
                    total > 0
                        ? Math.min(100, Math.round((downloaded / total) * 100))
                        : 0;
                useUpdaterStore.getState().setState({
                    downloadProgress: pct,
                });
            } else if (event.event === 'Finished') {
                useUpdaterStore.getState().setState({
                    status: 'installing',
                    downloadProgress: 100,
                    message: 'Installing update and restarting...',
                });
            }
        });

        await relaunch();
    } catch (err) {
        const classified = classifyUpdaterError(err);
        store.setState({
            status: classified.status,
            message: classified.message,
        });
    }
}

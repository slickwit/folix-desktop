import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Loader2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { HashRouter, Navigate, Route, Routes } from 'react-router-dom';

import { FrontDeskShell } from '@/components/layout/front-desk-shell';
import { ThemeProvider } from '@/components/theme-provider';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Toaster } from '@/components/ui/toaster';
import { runBidirectionalSync, verifySessionSilently } from '@/lib/sync-engine';
import { isTauriRuntime } from '@/lib/tauri-db';
import { ClientsPage } from '@/pages/clients-page';
import { DeviceSettingsPage } from '@/pages/device-settings-page';
import { FrontDeskPage } from '@/pages/front-desk-page';
import { LoginPage } from '@/pages/login-page';
import { PaymentsPage } from '@/pages/payments-page';
import { ServiceRecordsPage } from '@/pages/service-records-page';
import { SyncQueuePage } from '@/pages/sync-queue-page';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import './App.css';

const queryClient = new QueryClient({
    defaultOptions: {
        queries: {
            networkMode: 'always',
            staleTime: 10_000,
            retry: 1,
        },
        mutations: {
            networkMode: 'always',
        },
    },
});

function AppRoutes() {
    const {
        bootstrapLoaded,
        bootstrapError,
        hasSession,
        isOnline,
        authExpired,
        pendingCount,
        failedCount,
        conflictCount,
        refreshBootstrap,
        setOnline,
    } = useSyncStore();

    const [closeConfirmOpen, setCloseConfirmOpen] = useState(false);
    const allowCloseRef = useRef(false);
    const verifiedOnBootRef = useRef(false);

    useEffect(() => {
        void refreshBootstrap();
    }, [refreshBootstrap]);

    useEffect(() => {
        const handleOnline = () => {
            setOnline(true);
            void runBidirectionalSync(queryClient);
        };
        const handleOffline = () => setOnline(false);

        window.addEventListener('online', handleOnline);
        window.addEventListener('offline', handleOffline);

        return () => {
            window.removeEventListener('online', handleOnline);
            window.removeEventListener('offline', handleOffline);
        };
    }, [setOnline]);

    // Window-close guard: block closing mid-sync and confirm when items remain unsynced.
    useEffect(() => {
        if (!isTauriRuntime()) {
            return;
        }

        const appWindow = getCurrentWindow();
        let unlisten: (() => void) | undefined;

        void appWindow
            .onCloseRequested((event) => {
                if (allowCloseRef.current) {
                    return;
                }
                const state = useSyncStore.getState();
                if (state.isSyncing) {
                    event.preventDefault();
                    toast.warning(
                        'Sync in progress',
                        'Please wait a moment before closing Folix Desktop.',
                    );
                    return;
                }
                const totalUnsynced =
                    state.pendingCount +
                    state.failedCount +
                    state.conflictCount;
                if (totalUnsynced > 0) {
                    event.preventDefault();
                    setCloseConfirmOpen(true);
                }
            })
            .then((fn) => {
                unlisten = fn;
            });

        return () => {
            unlisten?.();
        };
    }, []);

    // Silent session validation & initial sync on startup (supports offline relaunch).
    useEffect(() => {
        if (
            !bootstrapLoaded ||
            !hasSession ||
            !isOnline ||
            verifiedOnBootRef.current
        ) {
            return;
        }
        verifiedOnBootRef.current = true;
        void verifySessionSilently(queryClient);
    }, [bootstrapLoaded, hasSession, isOnline]);

    // Gentle 60-second background sync while online & authenticated.
    useEffect(() => {
        if (!bootstrapLoaded || !hasSession || !isOnline || authExpired) {
            return;
        }

        const interval = window.setInterval(() => {
            void runBidirectionalSync(queryClient);
        }, 60_000);

        return () => window.clearInterval(interval);
    }, [bootstrapLoaded, hasSession, isOnline, authExpired]);

    async function handleConfirmClose() {
        allowCloseRef.current = true;
        setCloseConfirmOpen(false);
        await getCurrentWindow().close();
    }

    if (!bootstrapLoaded) {
        return (
            <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 bg-background text-foreground">
                <Loader2 className="size-6 animate-spin text-primary" />
                <p className="text-sm text-muted-foreground">
                    Opening your front-desk workspace...
                </p>
            </div>
        );
    }

    if (bootstrapError) {
        return (
            <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 bg-background p-6 text-center text-foreground">
                <p className="text-base font-semibold text-destructive">
                    Workspace Error
                </p>
                <p className="max-w-md text-sm text-muted-foreground">
                    {bootstrapError}
                </p>
            </div>
        );
    }

    const totalUnsynced = pendingCount + failedCount + conflictCount;

    return (
        <>
            <Routes>
                <Route
                    path="/login"
                    element={
                        hasSession && !authExpired ? (
                            <Navigate to="/" replace />
                        ) : (
                            <LoginPage />
                        )
                    }
                />
                <Route
                    path="/"
                    element={
                        hasSession ? (
                            <FrontDeskShell />
                        ) : (
                            <Navigate to="/login" replace />
                        )
                    }
                >
                    <Route index element={<FrontDeskPage />} />
                    <Route path="clients" element={<ClientsPage />} />
                    <Route path="records" element={<ServiceRecordsPage />} />
                    <Route path="payments" element={<PaymentsPage />} />
                    <Route path="sync" element={<SyncQueuePage />} />
                    <Route path="device" element={<DeviceSettingsPage />} />
                </Route>
                <Route path="*" element={<Navigate to="/" replace />} />
            </Routes>

            <Dialog open={closeConfirmOpen} onOpenChange={setCloseConfirmOpen}>
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Unsynced Changes Remaining</DialogTitle>
                        <DialogDescription>
                            You have {totalUnsynced} item
                            {totalUnsynced === 1 ? '' : 's'} not yet synced to
                            the server ({pendingCount} pending, {failedCount}{' '}
                            failed, {conflictCount} conflict
                            {conflictCount === 1 ? '' : 's'}). Everything stays
                            saved safely on this computer and will sync the next
                            time you open Folix.
                        </DialogDescription>
                    </DialogHeader>
                    <DialogFooter>
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => setCloseConfirmOpen(false)}
                        >
                            Keep Open
                        </Button>
                        <Button
                            type="button"
                            variant="destructive"
                            onClick={() => void handleConfirmClose()}
                        >
                            Close Anyway
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    );
}

export default function App() {
    return (
        <ThemeProvider>
            <QueryClientProvider client={queryClient}>
                <HashRouter>
                    <AppRoutes />
                    <Toaster />
                </HashRouter>
            </QueryClientProvider>
        </ThemeProvider>
    );
}

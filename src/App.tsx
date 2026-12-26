import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Loader2 } from 'lucide-react';
import { useEffect, useRef } from 'react';
import { HashRouter, Navigate, Route, Routes } from 'react-router-dom';

import { FrontDeskShell } from '@/components/layout/front-desk-shell';
import { ThemeProvider } from '@/components/theme-provider';
import { runBidirectionalSync, verifySessionSilently } from '@/lib/sync-engine';
import { ClientsPage } from '@/pages/clients-page';
import { FrontDeskPage } from '@/pages/front-desk-page';
import { LoginPage } from '@/pages/login-page';
import { PaymentsPage } from '@/pages/payments-page';
import { ServiceRecordsPage } from '@/pages/service-records-page';
import { SyncQueuePage } from '@/pages/sync-queue-page';
import { useSyncStore } from '@/stores/sync-store';
import './App.css';

const queryClient = new QueryClient({
    defaultOptions: {
        queries: {
            staleTime: 10_000,
            retry: 1,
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
        refreshBootstrap,
        setOnline,
    } = useSyncStore();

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

    if (!bootstrapLoaded) {
        return (
            <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 bg-background text-foreground">
                <Loader2 className="size-6 animate-spin text-primary" />
                <p className="text-sm text-muted-foreground">
                    Initializing local SQLite workspace...
                </p>
            </div>
        );
    }

    if (bootstrapError) {
        return (
            <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 bg-background p-6 text-center text-foreground">
                <p className="text-base font-semibold text-destructive">
                    Local Database Error
                </p>
                <p className="max-w-md text-sm text-muted-foreground">
                    {bootstrapError}
                </p>
            </div>
        );
    }

    return (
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
            </Route>
            <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
    );
}

export default function App() {
    return (
        <ThemeProvider>
            <QueryClientProvider client={queryClient}>
                <HashRouter>
                    <AppRoutes />
                </HashRouter>
            </QueryClientProvider>
        </ThemeProvider>
    );
}

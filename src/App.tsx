import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Loader2 } from 'lucide-react';
import { useEffect } from 'react';
import { HashRouter, Navigate, Route, Routes } from 'react-router-dom';

import { FrontDeskShell } from '@/components/layout/front-desk-shell';
import { ThemeProvider } from '@/components/theme-provider';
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
        refreshBootstrap,
        setOnline,
    } = useSyncStore();

    useEffect(() => {
        void refreshBootstrap();
    }, [refreshBootstrap]);

    useEffect(() => {
        const handleOnline = () => setOnline(true);
        const handleOffline = () => setOnline(false);

        window.addEventListener('online', handleOnline);
        window.addEventListener('offline', handleOffline);

        return () => {
            window.removeEventListener('online', handleOnline);
            window.removeEventListener('offline', handleOffline);
        };
    }, [setOnline]);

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
                    hasSession ? <Navigate to="/" replace /> : <LoginPage />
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

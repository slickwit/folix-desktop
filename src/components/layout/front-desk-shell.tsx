import { useQueryClient } from '@tanstack/react-query';
import {
    AlertTriangle,
    CalendarClock,
    ChevronLeft,
    ChevronRight,
    ClipboardList,
    CreditCard,
    ExternalLink,
    LogOut,
    Monitor,
    Moon,
    RefreshCw,
    Sun,
    Users,
    Wifi,
    WifiOff,
} from 'lucide-react';
import { useState, type ComponentType } from 'react';
import {
    Link,
    NavLink,
    Outlet,
    useLocation,
    useNavigate,
} from 'react-router-dom';

import { AppLogo } from '@/components/app-logo';
import { useTheme } from '@/components/theme-provider';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Separator } from '@/components/ui/separator';
import { useTerminology } from '@/hooks/use-workspace';
import { runBidirectionalSync } from '@/lib/sync-engine';
import { openExternalUrl } from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';

type NavItem = {
    to: string;
    label: string;
    title: string;
    icon: ComponentType<{ className?: string }>;
    end?: boolean;
};

export function FrontDeskShell() {
    const [collapsed, setCollapsed] = useState(false);
    const [signOutConfirmOpen, setSignOutConfirmOpen] = useState(false);
    const location = useLocation();
    const navigate = useNavigate();
    const queryClient = useQueryClient();
    const { theme, cycleTheme } = useTheme();
    const { organization, labels } = useTerminology();

    const {
        isOnline,
        isSyncing,
        authExpired,
        apiBaseUrl,
        userProfile,
        pendingCount,
        failedCount,
        conflictCount,
        syncStatusMessage,
        signOut,
    } = useSyncStore();

    const navItems: NavItem[] = [
        {
            to: '/',
            label: 'Front Desk',
            title: "Today's Schedule & Walk-In Queue",
            icon: CalendarClock,
            end: true,
        },
        {
            to: '/clients',
            label: labels.clients,
            title: `${labels.client} Directory`,
            icon: Users,
        },
        {
            to: '/records',
            label: labels.serviceRecords,
            title: `${labels.serviceRecords} & Billing`,
            icon: ClipboardList,
        },
        {
            to: '/payments',
            label: 'Payments',
            title: 'Payment Collection & Receipts',
            icon: CreditCard,
        },
        {
            to: '/sync',
            label: 'Sync Queue',
            title: 'Local SQLite & Sync Queue',
            icon: RefreshCw,
        },
    ];

    const pageTitle = (() => {
        const exact = navItems.find((item) => item.to === location.pathname);
        if (exact) {
            return exact.title;
        }
        const prefix = navItems.find(
            (item) => item.to !== '/' && location.pathname.startsWith(item.to),
        );
        return prefix?.title ?? 'Front Desk';
    })();

    const totalQueuedIssues = pendingCount + failedCount + conflictCount;

    const ThemeIcon =
        theme === 'dark' ? Moon : theme === 'light' ? Sun : Monitor;
    const themeLabel =
        theme === 'dark' ? 'Dark' : theme === 'light' ? 'Light' : 'System';

    const syncBadge = (() => {
        if (conflictCount > 0) {
            return {
                variant: 'danger' as const,
                label: `${conflictCount} conflict${conflictCount === 1 ? '' : 's'}`,
            };
        }
        if (failedCount > 0) {
            return {
                variant: 'warning' as const,
                label: `${failedCount} failed`,
            };
        }
        if (pendingCount > 0) {
            return {
                variant: 'info' as const,
                label: `${pendingCount} pending`,
            };
        }
        return {
            variant: 'success' as const,
            label: 'Synced',
        };
    })();

    async function handleOpenWebDashboard() {
        const target = apiBaseUrl || 'https://app.folix.ph';
        await openExternalUrl(target);
    }

    async function performSignOut() {
        setSignOutConfirmOpen(false);
        await signOut();
        navigate('/login', { replace: true });
    }

    function handleSignOutClick() {
        if (totalQueuedIssues > 0) {
            setSignOutConfirmOpen(true);
            return;
        }
        void performSignOut();
    }

    return (
        <div className="flex h-screen w-screen overflow-hidden bg-background text-foreground">
            <aside
                className={cn(
                    'no-print flex h-full shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground transition-[width] duration-200',
                    collapsed ? 'w-[68px]' : 'w-64',
                )}
            >
                <div
                    className={cn(
                        'flex h-14 shrink-0 items-center border-b border-sidebar-border px-3',
                        collapsed ? 'justify-center' : 'justify-between',
                    )}
                >
                    {!collapsed && (
                        <AppLogo
                            title={
                                organization?.name ??
                                userProfile?.organizationName ??
                                'Folix'
                            }
                            subtitle="Front Desk"
                        />
                    )}
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        onClick={() => setCollapsed((prev) => !prev)}
                        aria-label={
                            collapsed ? 'Expand sidebar' : 'Collapse sidebar'
                        }
                        title={
                            collapsed ? 'Expand sidebar' : 'Collapse sidebar'
                        }
                    >
                        {collapsed ? (
                            <ChevronRight className="size-4" />
                        ) : (
                            <ChevronLeft className="size-4" />
                        )}
                    </Button>
                </div>

                <nav
                    className="flex flex-1 flex-col gap-1 overflow-y-auto p-2.5"
                    aria-label="Front-desk navigation"
                >
                    {navItems.map((item) => {
                        const Icon = item.icon;
                        const isSyncItem = item.to === '/sync';

                        return (
                            <NavLink
                                key={item.to}
                                to={item.to}
                                end={item.end}
                                title={collapsed ? item.label : undefined}
                                className={({ isActive }) =>
                                    cn(
                                        'flex h-9 items-center gap-2.5 rounded-lg px-2.5 text-sm font-medium transition-colors',
                                        collapsed && 'justify-center px-0',
                                        isActive
                                            ? 'bg-sidebar-accent text-sidebar-accent-foreground'
                                            : 'text-sidebar-foreground hover:bg-muted/80 hover:text-foreground',
                                    )
                                }
                            >
                                <Icon className="size-4 shrink-0" />
                                {!collapsed && (
                                    <span className="flex-1 truncate">
                                        {item.label}
                                    </span>
                                )}
                                {!collapsed &&
                                    isSyncItem &&
                                    totalQueuedIssues > 0 && (
                                        <Badge
                                            variant={
                                                conflictCount > 0
                                                    ? 'danger'
                                                    : failedCount > 0
                                                      ? 'warning'
                                                      : 'info'
                                            }
                                            className="px-1.5 py-0 text-[10px]"
                                        >
                                            {totalQueuedIssues}
                                        </Badge>
                                    )}
                            </NavLink>
                        );
                    })}
                </nav>

                <Separator className="bg-sidebar-border" />

                <div className="flex flex-col gap-1 p-2.5">
                    <Button
                        type="button"
                        variant="ghost"
                        size={collapsed ? 'icon-sm' : 'sm'}
                        onClick={cycleTheme}
                        className={cn(
                            collapsed
                                ? 'mx-auto'
                                : 'w-full justify-start gap-2.5 px-2.5 text-sidebar-foreground hover:text-foreground',
                        )}
                        title={`Theme: ${themeLabel} (click to cycle)`}
                    >
                        <ThemeIcon className="size-4 shrink-0" />
                        {!collapsed && <span>Theme: {themeLabel}</span>}
                    </Button>

                    <Button
                        type="button"
                        variant="ghost"
                        size={collapsed ? 'icon-sm' : 'sm'}
                        onClick={() => void handleOpenWebDashboard()}
                        className={cn(
                            collapsed
                                ? 'mx-auto'
                                : 'w-full justify-start gap-2.5 px-2.5 text-sidebar-foreground hover:text-foreground',
                        )}
                        title="Open Web Back-Office (QR Studio, Reports, Settings)"
                    >
                        <ExternalLink className="size-4 shrink-0" />
                        {!collapsed && (
                            <span className="truncate">
                                Open Web Back-Office
                            </span>
                        )}
                    </Button>

                    <Separator className="my-1 bg-sidebar-border" />

                    {!collapsed && userProfile && (
                        <div className="px-2.5 py-1">
                            <p className="truncate text-xs font-semibold text-foreground">
                                {userProfile.name}
                            </p>
                            <p className="truncate text-[11px] text-muted-foreground">
                                {userProfile.email}
                            </p>
                        </div>
                    )}

                    <Button
                        type="button"
                        variant="ghost"
                        size={collapsed ? 'icon-sm' : 'sm'}
                        onClick={handleSignOutClick}
                        className={cn(
                            collapsed
                                ? 'mx-auto'
                                : 'w-full justify-start gap-2.5 px-2.5 text-sidebar-foreground hover:text-destructive',
                        )}
                        title="Sign Out"
                    >
                        <LogOut className="size-4 shrink-0" />
                        {!collapsed && <span>Sign Out</span>}
                    </Button>
                </div>
            </aside>

            <div className="flex min-w-0 flex-1 flex-col">
                <header className="no-print flex h-14 shrink-0 items-center justify-between gap-4 border-b border-border bg-card/80 px-5 backdrop-blur-xs">
                    <div className="flex min-w-0 items-center gap-3">
                        <h1 className="truncate text-base font-semibold tracking-tight text-foreground">
                            {pageTitle}
                        </h1>
                        {syncStatusMessage && (
                            <Badge
                                variant="tag"
                                className="hidden max-w-xs truncate lg:inline-flex"
                            >
                                {syncStatusMessage}
                            </Badge>
                        )}
                    </div>

                    <div className="flex shrink-0 items-center gap-2">
                        <Badge
                            variant={isOnline ? 'success' : 'danger'}
                            className="gap-1.5"
                        >
                            {isOnline ? (
                                <Wifi className="size-3" />
                            ) : (
                                <WifiOff className="size-3" />
                            )}
                            {isOnline ? 'Online' : 'Offline'}
                        </Badge>

                        <Link
                            to="/sync"
                            className="inline-flex rounded-full focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                            title="Inspect local Sync Queue"
                        >
                            <Badge variant={syncBadge.variant}>
                                {syncBadge.label}
                            </Badge>
                        </Link>

                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={!isOnline || isSyncing || authExpired}
                            onClick={() =>
                                void runBidirectionalSync(queryClient)
                            }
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
                </header>

                {authExpired && (
                    <div className="no-print flex flex-wrap items-center justify-between gap-3 border-b border-amber-600/25 bg-status-warning px-5 py-2.5 text-xs text-status-warning-foreground dark:border-amber-400/30">
                        <div className="flex items-center gap-2">
                            <AlertTriangle className="size-4 shrink-0" />
                            <span>
                                Session expired — sign in again to resume
                                syncing. Your unsynced local changes are safe.
                            </span>
                        </div>
                        <Button asChild size="xs" variant="outline">
                            <Link to="/login?reauth=1">Re-authenticate</Link>
                        </Button>
                    </div>
                )}

                <main className="flex-1 overflow-y-auto p-6">
                    <div className="mx-auto w-full max-w-6xl">
                        <Outlet />
                    </div>
                </main>
            </div>

            <Dialog
                open={signOutConfirmOpen}
                onOpenChange={setSignOutConfirmOpen}
            >
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Unsynced Local Changes</DialogTitle>
                        <DialogDescription>
                            You have {totalQueuedIssues} queued item
                            {totalQueuedIssues === 1 ? '' : 's'} in the local
                            outbox ({pendingCount} pending, {failedCount}{' '}
                            failed, {conflictCount} conflict
                            {conflictCount === 1 ? '' : 's'}). Your local data
                            will stay in SQLite, but background sync will pause
                            until you sign back in.
                        </DialogDescription>
                    </DialogHeader>
                    <DialogFooter>
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => setSignOutConfirmOpen(false)}
                        >
                            Stay Signed In
                        </Button>
                        <Button
                            type="button"
                            variant="destructive"
                            onClick={() => void performSignOut()}
                        >
                            Sign Out Anyway
                        </Button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </div>
    );
}

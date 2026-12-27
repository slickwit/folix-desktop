import { useQueryClient } from '@tanstack/react-query';
import {
    AlertTriangle,
    ArrowDownCircle,
    CalendarClock,
    ChevronLeft,
    ChevronRight,
    ClipboardList,
    CreditCard,
    ExternalLink,
    Keyboard,
    Loader2,
    LogOut,
    Monitor,
    Moon,
    Package,
    RefreshCw,
    Search,
    Settings2,
    ShoppingBag,
    Sun,
    Users,
    Wifi,
    WifiOff,
    X,
} from 'lucide-react';
import { useCallback, useEffect, useState, type ComponentType } from 'react';
import {
    Link,
    NavLink,
    Outlet,
    useLocation,
    useNavigate,
} from 'react-router-dom';

import { AppLogo } from '@/components/app-logo';
import { CommandPalette } from '@/components/command-palette';
import { ShortcutsDialog } from '@/components/shortcuts-dialog';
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
import { toast } from '@/stores/toast-store';
import { useUpdaterStore } from '@/stores/updater-store';

type NavItem = {
    to: string;
    label: string;
    title: string;
    icon: ComponentType<{ className?: string }>;
    end?: boolean;
};

function isEditableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) {
        return false;
    }
    const tag = target.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') {
        return true;
    }
    return (
        target.isContentEditable ||
        Boolean(target.closest('[contenteditable="true"]'))
    );
}

export function FrontDeskShell() {
    const [collapsed, setCollapsed] = useState(false);
    const [signOutConfirmOpen, setSignOutConfirmOpen] = useState(false);
    const [paletteOpen, setPaletteOpen] = useState(false);
    const [shortcutsOpen, setShortcutsOpen] = useState(false);

    const location = useLocation();
    const navigate = useNavigate();
    const queryClient = useQueryClient();
    const { theme, cycleTheme } = useTheme();
    const { organization, labels, enabledModules } = useTerminology();
    const retailInventoryActive = enabledModules.includes('retail_inventory');
    const counterCheckoutActive = enabledModules.includes('counter_checkout');

    const {
        isOnline,
        isSyncing,
        isBlockingSync: blockingSync,
        authExpired,
        apiBaseUrl,
        userProfile,
        pendingCount,
        failedCount,
        conflictCount,
        syncStatusMessage,
        setBlockingSync,
        signOut,
    } = useSyncStore();

    const {
        status: updaterStatus,
        availableVersion: updateVersion,
        bannerDismissed: updateBannerDismissed,
        dismissBanner: dismissUpdateBanner,
    } = useUpdaterStore();

    const triggerBlockingSync = useCallback(async () => {
        if (!isOnline) {
            toast.warning(
                'You are offline',
                'Changes stay saved on this computer and will sync automatically when online.',
            );
            return;
        }
        if (authExpired) {
            navigate('/login?reauth=1');
            return;
        }
        setBlockingSync(true);
        try {
            const outcome = await runBidirectionalSync(queryClient);
            if (outcome.status === 'synced') {
                toast.success(outcome.message ?? 'Workspace synced');
            } else if (outcome.status === 'error') {
                toast.error('Sync failed', outcome.message);
            }
        } finally {
            setBlockingSync(false);
        }
    }, [isOnline, authExpired, navigate, queryClient, setBlockingSync]);

    // Global Front-Desk keyboard shortcuts (paused in inputs and during blocking sync).
    useEffect(() => {
        const handleKeyDown = (event: KeyboardEvent) => {
            if (blockingSync) {
                return;
            }

            const mod = event.ctrlKey || event.metaKey;

            // Command Palette works even while focused inside non-editable areas (and overrides browser find-in-address-bar).
            if (mod && !event.shiftKey && event.key.toLowerCase() === 'k') {
                event.preventDefault();
                setPaletteOpen((prev) => !prev);
                return;
            }

            if (isEditableTarget(event.target)) {
                return;
            }

            if (event.altKey && !mod) {
                const routes: Record<string, string> = {
                    '1': '/',
                    '2': '/clients',
                    '3': '/records',
                    '4': '/payments',
                    '5': '/sync',
                    ...(retailInventoryActive ? { '6': '/inventory' } : {}),
                    ...(counterCheckoutActive ? { '7': '/checkout' } : {}),
                };
                const targetRoute = routes[event.key];
                if (targetRoute) {
                    event.preventDefault();
                    navigate(targetRoute);
                    return;
                }
            }

            if (mod && event.shiftKey) {
                const key = event.key.toLowerCase();
                if (key === 'n') {
                    event.preventDefault();
                    navigate('/?newAppointment=1');
                    return;
                }
                if (key === 'p') {
                    event.preventDefault();
                    navigate('/payments?newPayment=1');
                    return;
                }
                if (key === 's') {
                    event.preventDefault();
                    void triggerBlockingSync();
                    return;
                }
            }

            if (!mod && !event.altKey && event.key === '?') {
                event.preventDefault();
                setShortcutsOpen((prev) => !prev);
            }
        };

        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, [
        blockingSync,
        navigate,
        triggerBlockingSync,
        retailInventoryActive,
        counterCheckoutActive,
    ]);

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
            title: 'Sync Queue & Offline Status',
            icon: RefreshCw,
        },
    ];

    const retailItems: NavItem[] = [
        ...(retailInventoryActive
            ? [
                  {
                      to: '/inventory',
                      label: 'Inventory',
                      title: 'Inventory & Stock Ledger',
                      icon: Package,
                  },
              ]
            : []),
        ...(counterCheckoutActive
            ? [
                  {
                      to: '/checkout',
                      label: 'Counter Checkout',
                      title: 'Counter Checkout & Order Slips',
                      icon: ShoppingBag,
                  },
              ]
            : []),
    ];

    const allNavItems = [...navItems, ...retailItems];

    const pageTitle = (() => {
        if (location.pathname.startsWith('/device')) {
            return 'Device & Hardware';
        }
        const exact = allNavItems.find((item) => item.to === location.pathname);
        if (exact) {
            return exact.title;
        }
        const prefix = allNavItems.find(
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
        queryClient.clear();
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

                    {retailItems.length > 0 && (
                        <div className="mt-3 space-y-1">
                            {collapsed ? (
                                <Separator className="my-2 bg-sidebar-border" />
                            ) : (
                                <p className="px-2.5 pb-1 text-[10px] font-semibold tracking-wider text-muted-foreground uppercase">
                                    Retail
                                </p>
                            )}
                            {retailItems.map((item) => {
                                const Icon = item.icon;
                                return (
                                    <NavLink
                                        key={item.to}
                                        to={item.to}
                                        title={
                                            collapsed ? item.label : undefined
                                        }
                                        className={({ isActive }) =>
                                            cn(
                                                'flex h-9 items-center gap-2.5 rounded-lg px-2.5 text-sm font-medium transition-colors',
                                                collapsed &&
                                                    'justify-center px-0',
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
                                    </NavLink>
                                );
                            })}
                        </div>
                    )}
                </nav>

                <Separator className="bg-sidebar-border" />

                <div className="flex flex-col gap-1 p-2.5">
                    <NavLink
                        to="/device"
                        title={collapsed ? 'Device & Hardware' : undefined}
                        className={({ isActive }) =>
                            cn(
                                'flex h-8 items-center gap-2.5 rounded-md px-2.5 text-xs font-medium transition-colors',
                                collapsed && 'justify-center px-0',
                                isActive
                                    ? 'bg-sidebar-accent text-sidebar-accent-foreground'
                                    : 'text-sidebar-foreground hover:bg-muted/80 hover:text-foreground',
                            )
                        }
                    >
                        <Settings2 className="size-4 shrink-0" />
                        {!collapsed && (
                            <span className="truncate">
                                Device &amp; Hardware
                            </span>
                        )}
                    </NavLink>

                    <Button
                        type="button"
                        variant="ghost"
                        size={collapsed ? 'icon-sm' : 'sm'}
                        onClick={() => setShortcutsOpen(true)}
                        className={cn(
                            collapsed
                                ? 'mx-auto'
                                : 'w-full justify-start gap-2.5 px-2.5 text-sidebar-foreground hover:text-foreground',
                        )}
                        title="Keyboard Shortcuts (?)"
                    >
                        <Keyboard className="size-4 shrink-0" />
                        {!collapsed && <span>Shortcuts</span>}
                    </Button>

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
                <header className="no-print flex h-14 shrink-0 items-center justify-between gap-2 border-b border-border bg-card/80 px-4 backdrop-blur-xs lg:gap-3 lg:px-5">
                    <div className="flex min-w-0 flex-1 items-center gap-2.5">
                        <h1 className="truncate text-base font-semibold tracking-tight text-foreground">
                            {pageTitle}
                        </h1>
                        {syncStatusMessage && (
                            <Badge
                                variant="tag"
                                className="hidden max-w-[200px] truncate xl:inline-flex"
                            >
                                {syncStatusMessage}
                            </Badge>
                        )}
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5 lg:gap-2">
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="px-2 text-muted-foreground lg:px-2.5"
                            onClick={() => setPaletteOpen(true)}
                            aria-label="Search (Ctrl+K)"
                            title="Search (Ctrl+K)"
                        >
                            <Search className="size-3.5" />
                            <span className="hidden lg:inline">Search...</span>
                            <kbd className="ml-1 hidden rounded border border-border bg-muted px-1 py-0.5 font-mono text-[10px] lg:inline">
                                Ctrl+K
                            </kbd>
                        </Button>

                        <Badge
                            variant={isOnline ? 'success' : 'danger'}
                            className="gap-1 px-2 lg:gap-1.5 lg:px-2.5"
                            title={isOnline ? 'Online' : 'Offline'}
                        >
                            {isOnline ? (
                                <Wifi className="size-3" />
                            ) : (
                                <WifiOff className="size-3" />
                            )}
                            <span className="hidden md:inline">
                                {isOnline ? 'Online' : 'Offline'}
                            </span>
                        </Badge>

                        <Link
                            to="/sync"
                            className="inline-flex rounded-full focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                            title="Inspect Sync Queue"
                        >
                            <Badge variant={syncBadge.variant}>
                                {syncBadge.label}
                            </Badge>
                        </Link>

                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="shrink-0"
                            disabled={!isOnline || isSyncing || authExpired}
                            onClick={() => void triggerBlockingSync()}
                        >
                            <RefreshCw
                                className={cn(
                                    'size-3.5',
                                    isSyncing && 'animate-spin',
                                )}
                            />
                            <span>{isSyncing ? 'Syncing...' : 'Sync Now'}</span>
                        </Button>
                    </div>
                </header>

                {authExpired && (
                    <div className="no-print flex flex-wrap items-center justify-between gap-3 border-b border-amber-600/25 bg-status-warning px-5 py-2.5 text-xs text-status-warning-foreground dark:border-amber-400/30">
                        <div className="flex items-center gap-2">
                            <AlertTriangle className="size-4 shrink-0" />
                            <span>
                                Session expired — sign in again to resume
                                syncing. Your unsynced changes are safe.
                            </span>
                        </div>
                        <Button asChild size="xs" variant="outline">
                            <Link to="/login?reauth=1">Re-authenticate</Link>
                        </Button>
                    </div>
                )}

                {updaterStatus === 'available' &&
                    updateVersion &&
                    !updateBannerDismissed &&
                    !location.pathname.startsWith('/device') && (
                        <div className="no-print flex flex-wrap items-center justify-between gap-3 border-b border-emerald-600/25 bg-status-success px-5 py-2 text-xs text-status-success-foreground dark:border-emerald-400/30">
                            <div className="flex items-center gap-2">
                                <ArrowDownCircle className="size-4 shrink-0" />
                                <span>
                                    Folix Desktop{' '}
                                    <span className="font-mono font-semibold">
                                        v{updateVersion}
                                    </span>{' '}
                                    is available.
                                </span>
                            </div>
                            <div className="flex items-center gap-1.5">
                                <Button asChild size="xs" variant="outline">
                                    <Link to="/device">View Update</Link>
                                </Button>
                                <Button
                                    type="button"
                                    size="icon-sm"
                                    variant="ghost"
                                    onClick={dismissUpdateBanner}
                                    aria-label="Dismiss update banner"
                                >
                                    <X className="size-3.5" />
                                </Button>
                            </div>
                        </div>
                    )}

                <main className="flex-1 overflow-y-auto p-6">
                    <div className="mx-auto w-full max-w-6xl">
                        <Outlet />
                    </div>
                </main>
            </div>

            <CommandPalette
                open={paletteOpen}
                onOpenChange={setPaletteOpen}
                onOpenShortcuts={() => setShortcutsOpen(true)}
                onTriggerBlockingSync={() => void triggerBlockingSync()}
            />

            <ShortcutsDialog
                open={shortcutsOpen}
                onOpenChange={setShortcutsOpen}
            />

            <Dialog open={blockingSync}>
                <DialogContent
                    showCloseButton={false}
                    className="sm:max-w-sm"
                    onEscapeKeyDown={(e) => e.preventDefault()}
                    onInteractOutside={(e) => e.preventDefault()}
                >
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-2.5">
                            <Loader2 className="size-5 animate-spin text-primary" />
                            Syncing Workspace...
                        </DialogTitle>
                        <DialogDescription>
                            Sending pending changes and fetching the latest
                            updates. Please wait a moment.
                        </DialogDescription>
                    </DialogHeader>
                </DialogContent>
            </Dialog>

            <Dialog
                open={signOutConfirmOpen}
                onOpenChange={setSignOutConfirmOpen}
            >
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Unsynced Changes</DialogTitle>
                        <DialogDescription>
                            You have {totalQueuedIssues} queued item
                            {totalQueuedIssues === 1 ? '' : 's'} waiting to sync
                            ({pendingCount} pending, {failedCount} failed,{' '}
                            {conflictCount} conflict
                            {conflictCount === 1 ? '' : 's'}). Your local data
                            stays saved on this computer, but background sync
                            will pause until you sign back in.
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

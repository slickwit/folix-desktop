import { useQueryClient } from '@tanstack/react-query';
import {
    Calculator,
    CalendarClock,
    ClipboardList,
    CreditCard,
    Keyboard,
    Package,
    Plus,
    RefreshCw,
    Search,
    Settings2,
    ShoppingBag,
    SunMoon,
    User,
} from 'lucide-react';
import {
    useEffect,
    useMemo,
    useRef,
    useState,
    type ComponentType,
} from 'react';
import { useNavigate } from 'react-router-dom';

import { useTheme } from '@/components/theme-provider';
import { Badge } from '@/components/ui/badge';
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog';
import { useTerminology } from '@/hooks/use-workspace';
import { runBidirectionalSync } from '@/lib/sync-engine';
import { listAppointments, listClients, listProducts } from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import type {
    AppointmentRecord,
    ClientRecord,
    ProductRecord,
} from '@/types/folix';

type PaletteItem = {
    id: string;
    group: string;
    label: string;
    subtitle?: string;
    badge?: string;
    icon: ComponentType<{ className?: string }>;
    action: () => void;
};

type CommandPaletteProps = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onOpenShortcuts: () => void;
    onTriggerBlockingSync: () => void;
};

function todayDateString(): string {
    const now = new Date();
    const y = now.getFullYear();
    const m = String(now.getMonth() + 1).padStart(2, '0');
    const d = String(now.getDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

export function CommandPalette({
    open,
    onOpenChange,
    onOpenShortcuts,
    onTriggerBlockingSync,
}: CommandPaletteProps) {
    const navigate = useNavigate();
    const queryClient = useQueryClient();
    const { cycleTheme } = useTheme();
    const { labels, enabledModules } = useTerminology();
    const retailInventoryActive = enabledModules.includes('retail_inventory');
    const counterCheckoutActive = enabledModules.includes('counter_checkout');
    const { isOnline } = useSyncStore();

    const [query, setQuery] = useState('');
    const [clients, setClients] = useState<ClientRecord[]>([]);
    const [appointments, setAppointments] = useState<AppointmentRecord[]>([]);
    const [products, setProducts] = useState<ProductRecord[]>([]);
    const [activeIndex, setActiveIndex] = useState(0);
    const inputRef = useRef<HTMLInputElement>(null);

    useEffect(() => {
        if (!open) {
            return;
        }
        setQuery('');
        setActiveIndex(0);
        window.setTimeout(() => inputRef.current?.focus(), 20);
    }, [open]);

    useEffect(() => {
        if (!open) {
            return;
        }
        let cancelled = false;
        const timer = window.setTimeout(() => {
            const term = query.trim() || undefined;
            void Promise.all([
                listClients(term).catch(() => []),
                listAppointments({
                    datePrefix: todayDateString(),
                    search: term,
                }).catch(() => []),
                retailInventoryActive
                    ? listProducts({ search: term }).catch(() => [])
                    : Promise.resolve([]),
            ]).then(([c, a, p]) => {
                if (cancelled) {
                    return;
                }
                setClients(c.slice(0, 6));
                setAppointments(a.slice(0, 6));
                setProducts(p.slice(0, 6));
                setActiveIndex(0);
            });
        }, 150);

        return () => {
            cancelled = true;
            window.clearTimeout(timer);
        };
    }, [open, query, retailInventoryActive]);

    const items = useMemo<PaletteItem[]>(() => {
        const lower = query.trim().toLowerCase();

        const quickActions: PaletteItem[] = [
            {
                id: 'act-new-appt',
                group: 'Quick Actions',
                label: 'New Appointment / Walk-In',
                badge: 'Ctrl+Shift+N',
                icon: Plus,
                action: () => navigate('/?newAppointment=1'),
            },
            {
                id: 'act-log-service',
                group: 'Quick Actions',
                label: `Log ${labels.serviceRecord}`,
                icon: ClipboardList,
                action: () => navigate('/records'),
            },
            {
                id: 'act-collect-pay',
                group: 'Quick Actions',
                label: 'Collect Payment',
                badge: 'Ctrl+Shift+P',
                icon: CreditCard,
                action: () => navigate('/payments?newPayment=1'),
            },
            {
                id: 'act-closeout',
                group: 'Quick Actions',
                label: 'Daily Counter Closeout (X-Read)',
                icon: Calculator,
                action: () => navigate('/payments?closeout=1'),
            },
            {
                id: 'act-sync',
                group: 'Quick Actions',
                label: 'Sync Now',
                badge: 'Ctrl+Shift+S',
                icon: RefreshCw,
                action: () => {
                    if (!isOnline) {
                        toast.warning(
                            'You are offline',
                            'Changes are saved locally and will sync when back online.',
                        );
                        return;
                    }
                    onTriggerBlockingSync();
                    void runBidirectionalSync(queryClient);
                },
            },
            ...(retailInventoryActive
                ? [
                      {
                          id: 'act-inventory',
                          group: 'Quick Actions',
                          label: 'Open Retail Inventory',
                          badge: 'Alt+6',
                          icon: Package,
                          action: () => navigate('/inventory'),
                      },
                  ]
                : []),
            ...(counterCheckoutActive
                ? [
                      {
                          id: 'act-checkout',
                          group: 'Quick Actions',
                          label: 'Open Counter Checkout',
                          badge: 'Alt+7',
                          icon: ShoppingBag,
                          action: () => navigate('/checkout'),
                      },
                  ]
                : []),
            {
                id: 'act-device',
                group: 'Quick Actions',
                label: 'Open Device & Hardware Settings',
                icon: Settings2,
                action: () => navigate('/device'),
            },
            {
                id: 'act-theme',
                group: 'Quick Actions',
                label: 'Toggle Theme (Light / Dark / System)',
                icon: SunMoon,
                action: () => cycleTheme(),
            },
            {
                id: 'act-shortcuts',
                group: 'Quick Actions',
                label: 'Keyboard Shortcuts',
                badge: '?',
                icon: Keyboard,
                action: () => onOpenShortcuts(),
            },
        ].filter((item) =>
            lower ? item.label.toLowerCase().includes(lower) : true,
        );

        const clientItems: PaletteItem[] = clients.map((c) => ({
            id: `client-${c.id}`,
            group: labels.clients,
            label: c.fullName,
            subtitle: c.phone ?? c.email ?? undefined,
            badge: c.pinnedAlert ? 'Alert' : undefined,
            icon: User,
            action: () =>
                navigate(`/clients?clientId=${encodeURIComponent(c.id)}`),
        }));

        const apptItems: PaletteItem[] = appointments.map((a) => ({
            id: `appt-${a.id}`,
            group: "Today's Appointments",
            label: `${a.clientName || labels.client} — ${a.title}`,
            subtitle: new Date(a.scheduledAt).toLocaleTimeString([], {
                hour: 'numeric',
                minute: '2-digit',
            }),
            badge: a.status.replace('_', ' '),
            icon: CalendarClock,
            action: () => navigate('/'),
        }));

        const productItems: PaletteItem[] = retailInventoryActive
            ? products.map((p) => ({
                  id: `product-${p.id}`,
                  group: 'Products',
                  label: p.name,
                  subtitle:
                      [
                          p.sku ? `SKU: ${p.sku}` : null,
                          p.barcode ? `Barcode: ${p.barcode}` : null,
                      ]
                          .filter(Boolean)
                          .join(' · ') ||
                      p.category ||
                      undefined,
                  badge: p.trackInventory
                      ? `${p.stockOnHand} ${p.unit}`
                      : 'Untracked',
                  icon: Package,
                  action: () =>
                      navigate(
                          `/inventory?productId=${encodeURIComponent(p.id)}`,
                      ),
              }))
            : [];

        return [...quickActions, ...clientItems, ...productItems, ...apptItems];
    }, [
        query,
        clients,
        appointments,
        products,
        retailInventoryActive,
        counterCheckoutActive,
        labels,
        isOnline,
        navigate,
        queryClient,
        cycleTheme,
        onOpenShortcuts,
        onTriggerBlockingSync,
    ]);

    function runItem(item: PaletteItem | undefined) {
        if (!item) {
            return;
        }
        onOpenChange(false);
        item.action();
    }

    function handleKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
        if (event.key === 'ArrowDown') {
            event.preventDefault();
            setActiveIndex((prev) =>
                items.length === 0 ? 0 : (prev + 1) % items.length,
            );
        } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            setActiveIndex((prev) =>
                items.length === 0
                    ? 0
                    : (prev - 1 + items.length) % items.length,
            );
        } else if (event.key === 'Enter') {
            event.preventDefault();
            runItem(items[activeIndex]);
        } else if (event.key === 'Escape') {
            event.preventDefault();
            onOpenChange(false);
        }
    }

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                showCloseButton={false}
                className="overflow-hidden p-0 sm:max-w-lg"
                onKeyDown={handleKeyDown}
            >
                <DialogTitle className="sr-only">Command Palette</DialogTitle>
                <div className="flex items-center gap-2 border-b border-border px-3.5 py-2.5">
                    <Search className="size-4 shrink-0 text-muted-foreground" />
                    <input
                        ref={inputRef}
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={`Search ${labels.clients.toLowerCase()}, today's visits, or actions...`}
                        className="w-full bg-transparent text-sm text-foreground outline-none placeholder:text-muted-foreground"
                    />
                    <Badge variant="tag" className="text-[10px]">
                        Esc
                    </Badge>
                </div>

                <div className="max-h-80 overflow-y-auto p-2">
                    {items.length === 0 ? (
                        <p className="py-8 text-center text-xs text-muted-foreground">
                            No matches found.
                        </p>
                    ) : (
                        <div className="space-y-1">
                            {items.map((item, idx) => {
                                const Icon = item.icon;
                                const showHeader =
                                    idx === 0 ||
                                    items[idx - 1].group !== item.group;
                                const isActive = idx === activeIndex;

                                return (
                                    <div key={item.id}>
                                        {showHeader && (
                                            <p className="px-2 pt-2 pb-1 text-[10px] font-semibold tracking-wider text-muted-foreground uppercase">
                                                {item.group}
                                            </p>
                                        )}
                                        <button
                                            type="button"
                                            onMouseEnter={() =>
                                                setActiveIndex(idx)
                                            }
                                            onClick={() => runItem(item)}
                                            className={cn(
                                                'flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs transition-colors',
                                                isActive
                                                    ? 'bg-accent text-accent-foreground'
                                                    : 'text-foreground hover:bg-muted/60',
                                            )}
                                        >
                                            <Icon className="size-4 shrink-0 opacity-80" />
                                            <div className="min-w-0 flex-1">
                                                <p className="truncate font-medium">
                                                    {item.label}
                                                </p>
                                                {item.subtitle && (
                                                    <p className="truncate text-[11px] opacity-75">
                                                        {item.subtitle}
                                                    </p>
                                                )}
                                            </div>
                                            {item.badge && (
                                                <Badge
                                                    variant="tag"
                                                    className="shrink-0 text-[10px]"
                                                >
                                                    {item.badge}
                                                </Badge>
                                            )}
                                        </button>
                                    </div>
                                );
                            })}
                        </div>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}

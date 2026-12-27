import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
    AlertTriangle,
    Ban,
    CheckCircle2,
    Clock,
    Minus,
    Package,
    Plus,
    Printer,
    Receipt,
    ScanBarcode,
    Search,
    ShoppingBag,
    Trash2,
    User,
    X,
} from 'lucide-react';
import {
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    type FormEvent,
    type KeyboardEvent,
} from 'react';
import { useSearchParams } from 'react-router-dom';

import { OrderSlipDialog } from '@/components/checkout/order-slip-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTerminology } from '@/hooks/use-workspace';
import {
    calculateDiscount,
    DISCOUNT_OPTIONS,
    formatPhpCentavos,
    getDiscountValidationError,
    parseMajorToMinorHalfUp,
    type DiscountType,
} from '@/lib/billing-math';
import {
    formatSlipMethodLabel,
    ORDER_SLIP_EOPT_NOTICE,
} from '@/lib/receipt-builder';
import { scheduleDebouncedSync } from '@/lib/sync-engine';
import {
    createLocalCounterSale,
    getClientUnpaidServiceRecords,
    getDeviceSettings,
    listClients,
    listCounterSales,
    listProducts,
    voidLocalCounterSale,
} from '@/lib/tauri-db';
import { printCounterOrderSlipWithFallback } from '@/lib/thermal-printer';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import {
    DEFAULT_DEVICE_SETTINGS,
    type ClientRecord,
    type CounterSaleMethod,
    type CounterSaleRecord,
    type ProductRecord,
    type ServiceRecordRow,
} from '@/types/folix';

type CartItem =
    | {
          key: string;
          itemType: 'product';
          productId: string;
          name: string;
          sku: string | null;
          unit: string;
          unitPriceCentavos: number;
          quantity: number;
          trackInventory: boolean;
          stockOnHand: number;
      }
    | {
          key: string;
          itemType: 'custom';
          description: string;
          unitPriceCentavos: number;
          quantity: number;
      }
    | {
          key: string;
          itemType: 'service_record';
          serviceRecordId: string;
          description: string;
          maxBalanceCentavos: number;
          settlementMajor: string;
      };

type PaymentRowDraft = {
    key: string;
    method: CounterSaleMethod;
    amountMajor: string;
    tenderedMajor: string;
    referenceNo: string;
};

const SELECT_CLASS =
    'flex h-9 w-full rounded-lg border border-input bg-card px-2.5 text-xs text-foreground shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30';

let draftKeySeq = 1;
function nextDraftKey(prefix: string): string {
    draftKeySeq += 1;
    return `${prefix}-${draftKeySeq}`;
}

export function CounterCheckoutPage() {
    const queryClient = useQueryClient();
    const [searchParams, setSearchParams] = useSearchParams();
    const {
        organization,
        labels,
        paymentMethods,
        isVatRegistered,
        acceptsThirdPartyPayers,
        currency,
    } = useTerminology();
    const { userProfile } = useSyncStore();

    const canVoid =
        userProfile?.permissions?.void_payments === true ||
        (!userProfile?.permissions &&
            userProfile?.role?.toLowerCase() === 'owner');

    const initialTab =
        searchParams.get('tab') === 'slips' ? 'slips' : 'register';
    const highlightSlipId = searchParams.get('slipId');

    const [activeTab, setActiveTab] = useState<'register' | 'slips'>(
        initialTab,
    );

    useEffect(() => {
        if (searchParams.get('tab') === 'slips') {
            setActiveTab('slips');
        }
    }, [searchParams]);

    // -----------------------------------------------------------------------
    // Register State
    // -----------------------------------------------------------------------
    const scanInputRef = useRef<HTMLInputElement>(null);
    const [productSearch, setProductSearch] = useState('');
    const [selectedCategory, setSelectedCategory] = useState('all');
    const [scanFlash, setScanFlash] = useState<string | null>(null);

    const [showCustomForm, setShowCustomForm] = useState(false);
    const [customDesc, setCustomDesc] = useState('');
    const [customPriceMajor, setCustomPriceMajor] = useState('');
    const [customQty, setCustomQty] = useState('1');

    const [clientPickerOpen, setClientPickerOpen] = useState(false);
    const [clientQuery, setClientQuery] = useState('');
    const [selectedClient, setSelectedClient] = useState<ClientRecord | null>(
        null,
    );

    const [cart, setCart] = useState<CartItem[]>([]);
    const [discountType, setDiscountType] = useState<DiscountType>('none');
    const [discountValueRaw, setDiscountValueRaw] = useState('');
    const [oscaPwdId, setOscaPwdId] = useState('');
    const [notes, setNotes] = useState('');

    const [payments, setPayments] = useState<PaymentRowDraft[]>(() => [
        {
            key: nextDraftKey('pay'),
            method: 'cash',
            amountMajor: '0.00',
            tenderedMajor: '',
            referenceNo: '',
        },
    ]);
    const [checkoutError, setCheckoutError] = useState<string | null>(null);
    const [submitting, setSubmitting] = useState(false);

    // Slip preview & void state
    const [previewSale, setPreviewSale] = useState<CounterSaleRecord | null>(
        null,
    );
    const [slipSearch, setSlipSearch] = useState('');
    const [slipStatusFilter, setSlipStatusFilter] = useState<
        'all' | 'completed' | 'voided'
    >('all');
    const [voidTarget, setVoidTarget] = useState<CounterSaleRecord | null>(
        null,
    );
    const [voidReason, setVoidReason] = useState('');
    const [voidError, setVoidError] = useState<string | null>(null);
    const [voiding, setVoiding] = useState(false);

    // -----------------------------------------------------------------------
    // Queries
    // -----------------------------------------------------------------------
    const deviceSettingsQuery = useQuery({
        queryKey: ['device-settings'],
        queryFn: getDeviceSettings,
    });
    const deviceSettings = deviceSettingsQuery.data ?? DEFAULT_DEVICE_SETTINGS;

    const productsQuery = useQuery({
        queryKey: ['products', 'checkout-catalog'],
        queryFn: () => listProducts(),
    });
    const allProducts = useMemo(
        () => productsQuery.data ?? [],
        [productsQuery.data],
    );

    const categories = useMemo(() => {
        const set = new Set<string>();
        for (const p of allProducts) {
            if (p.category?.trim()) {
                set.add(p.category.trim());
            }
        }
        return Array.from(set).sort((a, b) => a.localeCompare(b));
    }, [allProducts]);

    const filteredProducts = useMemo(() => {
        const q = productSearch.trim().toLowerCase();
        return allProducts.filter((p) => {
            if (selectedCategory !== 'all' && p.category !== selectedCategory) {
                return false;
            }
            if (!q) {
                return true;
            }
            return (
                p.name.toLowerCase().includes(q) ||
                (p.sku?.toLowerCase().includes(q) ?? false) ||
                (p.barcode?.toLowerCase().includes(q) ?? false) ||
                (p.category?.toLowerCase().includes(q) ?? false)
            );
        });
    }, [allProducts, selectedCategory, productSearch]);

    const clientsQuery = useQuery({
        queryKey: ['clients', 'checkout-picker', clientQuery],
        queryFn: () => listClients(clientQuery || undefined),
        enabled: clientPickerOpen,
    });

    const unpaidVisitsQuery = useQuery({
        queryKey: ['client-unpaid-visits', selectedClient?.id ?? ''],
        queryFn: () => getClientUnpaidServiceRecords(selectedClient!.id),
        enabled: Boolean(selectedClient?.id),
    });
    const unpaidVisits = unpaidVisitsQuery.data ?? [];

    const slipsQuery = useQuery({
        queryKey: ['counter-sales', slipSearch, slipStatusFilter],
        queryFn: () =>
            listCounterSales(slipSearch || undefined, slipStatusFilter),
    });
    const slips = slipsQuery.data ?? [];

    const allowedMethods = useMemo<CounterSaleMethod[]>(() => {
        const base: CounterSaleMethod[] = [
            'cash',
            'gcash',
            'card',
            'bank_transfer',
        ];
        return acceptsThirdPartyPayers ? [...base, 'hmo'] : base;
    }, [acceptsThirdPartyPayers]);

    useEffect(() => {
        if (activeTab === 'register') {
            window.setTimeout(() => scanInputRef.current?.focus(), 40);
        }
    }, [activeTab]);

    // -----------------------------------------------------------------------
    // Pricing Calculations (exact PH SC/PWD + VAT parity with Rust/Laravel)
    // -----------------------------------------------------------------------
    const retailGrossCentavos = useMemo(
        () =>
            cart.reduce((sum, item) => {
                if (item.itemType === 'product' || item.itemType === 'custom') {
                    return sum + item.unitPriceCentavos * item.quantity;
                }
                return sum;
            }, 0),
        [cart],
    );

    const serviceSettlementCentavos = useMemo(
        () =>
            cart.reduce((sum, item) => {
                if (item.itemType === 'service_record') {
                    return sum + parseMajorToMinorHalfUp(item.settlementMajor);
                }
                return sum;
            }, 0),
        [cart],
    );

    const discountValidationError = useMemo(
        () =>
            getDiscountValidationError({
                grossAmountMinor: retailGrossCentavos,
                discountType,
                rawDiscountValue: discountValueRaw,
            }),
        [retailGrossCentavos, discountType, discountValueRaw],
    );

    const discountCalc = useMemo(() => {
        const numericVal =
            discountType === 'fixed' || discountType === 'percentage'
                ? Number.parseFloat(discountValueRaw)
                : null;
        return calculateDiscount({
            grossAmountMinor: retailGrossCentavos,
            discountType,
            discountValue:
                numericVal !== null && Number.isFinite(numericVal)
                    ? numericVal
                    : 0,
            isVatRegistered,
        });
    }, [retailGrossCentavos, discountType, discountValueRaw, isVatRegistered]);

    const grandTotalCentavos =
        discountCalc.netAmountMinor + serviceSettlementCentavos;

    // Keep single payment row automatically synced to Grand Total.
    useEffect(() => {
        if (payments.length === 1) {
            const expected = (grandTotalCentavos / 100).toFixed(2);
            if (payments[0].amountMajor !== expected) {
                setPayments((prev) =>
                    prev.length === 1
                        ? [{ ...prev[0], amountMajor: expected }]
                        : prev,
                );
            }
        }
    }, [grandTotalCentavos, payments]);

    const paymentSummary = useMemo(() => {
        let totalApplied = 0;
        let totalChange = 0;
        let cashShort = false;

        for (const p of payments) {
            const applied = parseMajorToMinorHalfUp(p.amountMajor);
            totalApplied += applied;
            if (p.method === 'cash') {
                const tenderedRaw = p.tenderedMajor.trim();
                const tendered =
                    tenderedRaw === ''
                        ? applied
                        : parseMajorToMinorHalfUp(tenderedRaw);
                if (tendered < applied) {
                    cashShort = true;
                } else {
                    totalChange += tendered - applied;
                }
            }
        }

        return {
            totalApplied,
            remainingDue: grandTotalCentavos - totalApplied,
            totalChange,
            cashShort,
        };
    }, [payments, grandTotalCentavos]);

    // -----------------------------------------------------------------------
    // Cart Actions
    // -----------------------------------------------------------------------
    const addProductToCart = useCallback((product: ProductRecord): boolean => {
        let added = false;
        setCart((prev) => {
            const existing = prev.find(
                (i) => i.itemType === 'product' && i.productId === product.id,
            );
            if (existing && existing.itemType === 'product') {
                if (
                    product.trackInventory &&
                    existing.quantity + 1 > product.stockOnHand
                ) {
                    toast.warning(
                        'Stock limit reached',
                        `Only ${product.stockOnHand} ${product.unit} of ${product.name} left.`,
                    );
                    return prev;
                }
                added = true;
                return prev.map((i) =>
                    i.key === existing.key && i.itemType === 'product'
                        ? { ...i, quantity: i.quantity + 1 }
                        : i,
                );
            }

            if (product.trackInventory && product.stockOnHand <= 0) {
                toast.warning(
                    'Out of stock',
                    `${product.name} has 0 stock on hand.`,
                );
                return prev;
            }
            added = true;
            return [
                ...prev,
                {
                    key: nextDraftKey('prod'),
                    itemType: 'product',
                    productId: product.id,
                    name: product.name,
                    sku: product.sku,
                    unit: product.unit,
                    unitPriceCentavos: product.sellingPriceCentavos,
                    quantity: 1,
                    trackInventory: product.trackInventory,
                    stockOnHand: product.stockOnHand,
                },
            ];
        });
        return added;
    }, []);

    function handleScanKeyDown(event: KeyboardEvent<HTMLInputElement>) {
        if (event.key !== 'Enter') {
            return;
        }
        const term = productSearch.trim().toLowerCase();
        if (!term) {
            return;
        }
        event.preventDefault();

        const exact = allProducts.find(
            (p) =>
                (p.barcode && p.barcode.toLowerCase() === term) ||
                (p.sku && p.sku.toLowerCase() === term),
        );
        if (exact) {
            if (addProductToCart(exact)) {
                setScanFlash(`Added ${exact.name}`);
                window.setTimeout(() => setScanFlash(null), 1500);
            }
            setProductSearch('');
            scanInputRef.current?.focus();
            return;
        }

        if (filteredProducts.length === 1) {
            if (addProductToCart(filteredProducts[0])) {
                setScanFlash(`Added ${filteredProducts[0].name}`);
                window.setTimeout(() => setScanFlash(null), 1500);
            }
            setProductSearch('');
            scanInputRef.current?.focus();
        }
    }

    function handleAddCustomItem(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const desc = customDesc.trim();
        const priceCentavos = parseMajorToMinorHalfUp(customPriceMajor);
        const qty = Math.max(1, Number.parseInt(customQty, 10) || 1);
        if (!desc) {
            toast.warning('Description required', 'Enter a custom item name.');
            return;
        }
        setCart((prev) => [
            ...prev,
            {
                key: nextDraftKey('cust'),
                itemType: 'custom',
                description: desc,
                unitPriceCentavos: priceCentavos,
                quantity: qty,
            },
        ]);
        setCustomDesc('');
        setCustomPriceMajor('');
        setCustomQty('1');
        setShowCustomForm(false);
    }

    function addVisitToCart(visit: ServiceRecordRow) {
        if (
            cart.some(
                (i) =>
                    i.itemType === 'service_record' &&
                    i.serviceRecordId === visit.id,
            )
        ) {
            toast.info('Already in cart', visit.serviceName);
            return;
        }
        setCart((prev) => [
            ...prev,
            {
                key: nextDraftKey('sr'),
                itemType: 'service_record',
                serviceRecordId: visit.id,
                description: visit.serviceName,
                maxBalanceCentavos: visit.remainingBalanceCentavos,
                settlementMajor: (visit.remainingBalanceCentavos / 100).toFixed(
                    2,
                ),
            },
        ]);
    }

    function handleSelectClient(client: ClientRecord | null) {
        // Drop any service records from a previously selected client.
        if (client?.id !== selectedClient?.id) {
            setCart((prev) =>
                prev.filter((i) => i.itemType !== 'service_record'),
            );
        }
        setSelectedClient(client);
        setClientPickerOpen(false);
        setClientQuery('');
    }

    function updateQty(key: string, delta: number) {
        setCart((prev) =>
            prev
                .map((item) => {
                    if (
                        item.key !== key ||
                        item.itemType === 'service_record'
                    ) {
                        return item;
                    }
                    const nextQty = item.quantity + delta;
                    if (nextQty <= 0) {
                        return null;
                    }
                    if (
                        item.itemType === 'product' &&
                        item.trackInventory &&
                        nextQty > item.stockOnHand
                    ) {
                        toast.warning(
                            'Stock limit reached',
                            `Only ${item.stockOnHand} ${item.unit} available.`,
                        );
                        return item;
                    }
                    return { ...item, quantity: nextQty };
                })
                .filter((i): i is CartItem => i !== null),
        );
    }

    function handleAddSplitPayment() {
        const remaining = Math.max(0, paymentSummary.remainingDue);
        const nextMethod: CounterSaleMethod =
            allowedMethods.find((m) => !payments.some((p) => p.method === m)) ??
            'gcash';
        setPayments((prev) => [
            ...prev,
            {
                key: nextDraftKey('pay'),
                method: nextMethod,
                amountMajor: (remaining / 100).toFixed(2),
                tenderedMajor: '',
                referenceNo: '',
            },
        ]);
    }

    function resetRegister() {
        setCart([]);
        setSelectedClient(null);
        setDiscountType('none');
        setDiscountValueRaw('');
        setOscaPwdId('');
        setNotes('');
        setCheckoutError(null);
        setPayments([
            {
                key: nextDraftKey('pay'),
                method: 'cash',
                amountMajor: '0.00',
                tenderedMajor: '',
                referenceNo: '',
            },
        ]);
        window.setTimeout(() => scanInputRef.current?.focus(), 40);
    }

    async function handleCompleteCheckout() {
        setCheckoutError(null);
        if (cart.length === 0) {
            setCheckoutError('Add at least one item to the cart.');
            return;
        }
        if (discountValidationError) {
            setCheckoutError(discountValidationError);
            return;
        }
        for (const item of cart) {
            if (item.itemType === 'service_record') {
                const amt = parseMajorToMinorHalfUp(item.settlementMajor);
                if (amt <= 0 || amt > item.maxBalanceCentavos) {
                    setCheckoutError(
                        `Check settlement amount for "${item.description}".`,
                    );
                    return;
                }
            }
        }
        if (paymentSummary.cashShort) {
            setCheckoutError(
                'Cash tendered cannot be less than the applied cash amount.',
            );
            return;
        }
        if (paymentSummary.remainingDue !== 0) {
            setCheckoutError(
                `Split payments must match the Grand Total (${formatPhpCentavos(grandTotalCentavos, currency)}).`,
            );
            return;
        }

        setSubmitting(true);
        try {
            const discountValueParam =
                discountType === 'fixed' || discountType === 'percentage'
                    ? Number.parseFloat(discountValueRaw) || 0
                    : null;

            const created = await createLocalCounterSale({
                clientId: selectedClient?.id ?? null,
                items: cart.map((item) => {
                    if (item.itemType === 'product') {
                        return {
                            itemType: 'product',
                            productId: item.productId,
                            quantity: item.quantity,
                        };
                    }
                    if (item.itemType === 'custom') {
                        return {
                            itemType: 'custom',
                            description: item.description,
                            quantity: item.quantity,
                            unitPriceCentavos: item.unitPriceCentavos,
                        };
                    }
                    return {
                        itemType: 'service_record',
                        serviceRecordId: item.serviceRecordId,
                        settlementCentavos: parseMajorToMinorHalfUp(
                            item.settlementMajor,
                        ),
                    };
                }),
                discountType,
                discountValue: discountValueParam,
                oscaPwdId: oscaPwdId.trim() || null,
                notes: notes.trim() || null,
                payments: payments.map((p) => {
                    const amountCentavos = parseMajorToMinorHalfUp(
                        p.amountMajor,
                    );
                    const tenderedCentavos =
                        p.method === 'cash' && p.tenderedMajor.trim() !== ''
                            ? parseMajorToMinorHalfUp(p.tenderedMajor)
                            : amountCentavos;
                    return {
                        method: p.method,
                        amountCentavos,
                        tenderedCentavos,
                        referenceNo: p.referenceNo.trim() || null,
                    };
                }),
                userId: userProfile?.id ?? null,
                actorName: userProfile?.name ?? null,
            });

            await Promise.all([
                queryClient.invalidateQueries({ queryKey: ['products'] }),
                queryClient.invalidateQueries({
                    queryKey: ['inventory-summary'],
                }),
                queryClient.invalidateQueries({ queryKey: ['product-detail'] }),
                queryClient.invalidateQueries({ queryKey: ['counter-sales'] }),
                queryClient.invalidateQueries({ queryKey: ['payments'] }),
                queryClient.invalidateQueries({
                    queryKey: ['service-records'],
                }),
                queryClient.invalidateQueries({ queryKey: ['clients'] }),
                queryClient.invalidateQueries({ queryKey: ['client-detail'] }),
                queryClient.invalidateQueries({
                    queryKey: ['client-unpaid-visits'],
                }),
                queryClient.invalidateQueries({ queryKey: ['daily-closeout'] }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);

            scheduleDebouncedSync(queryClient);
            resetRegister();
            toast.success(
                'Checkout complete',
                created.provisionalSlipNumber ?? 'Order slip saved offline.',
            );

            void printCounterOrderSlipWithFallback({
                sale: created,
                organization,
                paymentMethods,
                settings: deviceSettings,
                onFallbackOpen: (fallbackSale) => setPreviewSale(fallbackSale),
            });
        } catch (err) {
            setCheckoutError(
                err instanceof Error ? err.message : 'Checkout failed.',
            );
        } finally {
            setSubmitting(false);
        }
    }

    async function handleConfirmVoid(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!voidTarget) {
            return;
        }
        const trimmed = voidReason.trim();
        if (!trimmed) {
            setVoidError('Enter a reason for voiding this slip.');
            return;
        }

        setVoiding(true);
        setVoidError(null);
        try {
            const voided = await voidLocalCounterSale({
                saleId: voidTarget.id,
                reason: trimmed,
                userId: userProfile?.id ?? null,
                actorName: userProfile?.name ?? null,
            });
            await Promise.all([
                queryClient.invalidateQueries({ queryKey: ['counter-sales'] }),
                queryClient.invalidateQueries({ queryKey: ['products'] }),
                queryClient.invalidateQueries({
                    queryKey: ['inventory-summary'],
                }),
                queryClient.invalidateQueries({ queryKey: ['product-detail'] }),
                queryClient.invalidateQueries({ queryKey: ['payments'] }),
                queryClient.invalidateQueries({
                    queryKey: ['service-records'],
                }),
                queryClient.invalidateQueries({ queryKey: ['clients'] }),
                queryClient.invalidateQueries({ queryKey: ['daily-closeout'] }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);
            scheduleDebouncedSync(queryClient);
            toast.success(
                'Slip voided',
                `${voided.slipNumber ?? voided.provisionalSlipNumber ?? 'Slip'} restocked and queued to sync.`,
            );
            setVoidTarget(null);
            setVoidReason('');
        } catch (err) {
            setVoidError(
                err instanceof Error ? err.message : 'Failed to void slip.',
            );
        } finally {
            setVoiding(false);
        }
    }

    function switchTab(next: 'register' | 'slips') {
        setActiveTab(next);
        if (next === 'register') {
            setSearchParams({}, { replace: true });
        } else {
            setSearchParams({ tab: 'slips' }, { replace: true });
        }
    }

    return (
        <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Counter Checkout
                    </h2>
                    <p className="text-xs text-muted-foreground">
                        Ring up retail items, custom charges, and unpaid{' '}
                        {labels.serviceRecords.toLowerCase()} offline with
                        instant order slips.
                    </p>
                </div>

                <div className="inline-flex rounded-lg border border-border bg-muted/40 p-0.5">
                    <button
                        type="button"
                        onClick={() => switchTab('register')}
                        className={cn(
                            'flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors',
                            activeTab === 'register'
                                ? 'bg-background text-foreground shadow-2xs'
                                : 'text-muted-foreground hover:text-foreground',
                        )}
                    >
                        <ShoppingBag className="size-3.5" />
                        Register
                    </button>
                    <button
                        type="button"
                        onClick={() => switchTab('slips')}
                        className={cn(
                            'flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors',
                            activeTab === 'slips'
                                ? 'bg-background text-foreground shadow-2xs'
                                : 'text-muted-foreground hover:text-foreground',
                        )}
                    >
                        <Receipt className="size-3.5" />
                        Recent Slips
                    </button>
                </div>
            </div>

            {activeTab === 'register' ? (
                <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
                    {/* Left Column: Catalog & Barcode Scan */}
                    <div className="space-y-3 lg:col-span-7">
                        <Card>
                            <CardHeader className="space-y-3 pb-3">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div className="relative flex-1">
                                        <ScanBarcode className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-primary" />
                                        <Input
                                            ref={scanInputRef}
                                            value={productSearch}
                                            onChange={(e) =>
                                                setProductSearch(e.target.value)
                                            }
                                            onKeyDown={handleScanKeyDown}
                                            placeholder="Search product or scan barcode / SKU and press Enter..."
                                            className="h-10 pl-9 text-sm"
                                        />
                                    </div>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={() =>
                                            setShowCustomForm((prev) => !prev)
                                        }
                                    >
                                        <Plus className="size-4" />
                                        Custom Item
                                    </Button>
                                </div>

                                {scanFlash && (
                                    <div className="flex items-center gap-1.5 rounded-md border border-emerald-500/30 bg-status-success px-2.5 py-1 text-xs font-medium text-status-success-foreground">
                                        <CheckCircle2 className="size-3.5" />
                                        {scanFlash}
                                    </div>
                                )}

                                {showCustomForm && (
                                    <form
                                        onSubmit={handleAddCustomItem}
                                        className="grid grid-cols-1 gap-2 rounded-lg border border-border bg-muted/30 p-3 sm:grid-cols-12"
                                    >
                                        <div className="sm:col-span-5">
                                            <Label
                                                htmlFor="custom-item-desc"
                                                className="text-[11px]"
                                            >
                                                Description
                                            </Label>
                                            <Input
                                                id="custom-item-desc"
                                                value={customDesc}
                                                onChange={(e) =>
                                                    setCustomDesc(
                                                        e.target.value,
                                                    )
                                                }
                                                placeholder="e.g. Rush Packaging Fee"
                                                className="mt-1 h-8 text-xs"
                                            />
                                        </div>
                                        <div className="sm:col-span-3">
                                            <Label
                                                htmlFor="custom-item-price"
                                                className="text-[11px]"
                                            >
                                                Unit Price (₱)
                                            </Label>
                                            <Input
                                                id="custom-item-price"
                                                type="number"
                                                step="0.01"
                                                min="0"
                                                value={customPriceMajor}
                                                onChange={(e) =>
                                                    setCustomPriceMajor(
                                                        e.target.value,
                                                    )
                                                }
                                                placeholder="0.00"
                                                className="mt-1 h-8 font-mono text-xs"
                                            />
                                        </div>
                                        <div className="sm:col-span-2">
                                            <Label
                                                htmlFor="custom-item-qty"
                                                className="text-[11px]"
                                            >
                                                Qty
                                            </Label>
                                            <Input
                                                id="custom-item-qty"
                                                type="number"
                                                min="1"
                                                value={customQty}
                                                onChange={(e) =>
                                                    setCustomQty(e.target.value)
                                                }
                                                className="mt-1 h-8 font-mono text-xs"
                                            />
                                        </div>
                                        <div className="flex items-end gap-1 sm:col-span-2">
                                            <Button
                                                type="submit"
                                                size="sm"
                                                className="h-8 w-full"
                                            >
                                                Add
                                            </Button>
                                        </div>
                                    </form>
                                )}

                                {categories.length > 0 && (
                                    <div className="flex flex-wrap gap-1.5">
                                        <button
                                            type="button"
                                            onClick={() =>
                                                setSelectedCategory('all')
                                            }
                                            className={cn(
                                                'rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition-colors',
                                                selectedCategory === 'all'
                                                    ? 'border-primary bg-primary/15 text-primary'
                                                    : 'border-border text-muted-foreground hover:text-foreground',
                                            )}
                                        >
                                            All ({allProducts.length})
                                        </button>
                                        {categories.map((cat) => (
                                            <button
                                                key={cat}
                                                type="button"
                                                onClick={() =>
                                                    setSelectedCategory(cat)
                                                }
                                                className={cn(
                                                    'rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition-colors',
                                                    selectedCategory === cat
                                                        ? 'border-primary bg-primary/15 text-primary'
                                                        : 'border-border text-muted-foreground hover:text-foreground',
                                                )}
                                            >
                                                {cat}
                                            </button>
                                        ))}
                                    </div>
                                )}
                            </CardHeader>

                            <CardContent>
                                {filteredProducts.length === 0 ? (
                                    <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                                        <Package className="mb-2 size-8 text-muted-foreground" />
                                        <p className="text-sm font-medium">
                                            No matching products
                                        </p>
                                        <p className="mt-1 text-xs text-muted-foreground">
                                            Sync your catalog or add a custom
                                            item above.
                                        </p>
                                    </div>
                                ) : (
                                    <div className="grid max-h-[calc(100vh-300px)] grid-cols-1 gap-2 overflow-y-auto pr-1 sm:grid-cols-2">
                                        {filteredProducts.map((product) => {
                                            const outOfStock =
                                                product.trackInventory &&
                                                product.stockOnHand <= 0;
                                            const lowStock =
                                                product.trackInventory &&
                                                product.stockOnHand > 0 &&
                                                product.stockOnHand <=
                                                    product.lowStockThreshold;
                                            return (
                                                <button
                                                    key={product.id}
                                                    type="button"
                                                    disabled={outOfStock}
                                                    onClick={() =>
                                                        addProductToCart(
                                                            product,
                                                        )
                                                    }
                                                    className={cn(
                                                        'flex flex-col justify-between gap-2 rounded-xl border border-border bg-card p-3 text-left transition-colors',
                                                        outOfStock
                                                            ? 'cursor-not-allowed opacity-55'
                                                            : 'hover:border-primary/60 hover:bg-muted/35',
                                                    )}
                                                >
                                                    <div className="space-y-1">
                                                        <div className="flex items-start justify-between gap-2">
                                                            <p className="line-clamp-2 text-xs font-semibold text-foreground">
                                                                {product.name}
                                                            </p>
                                                            <span className="shrink-0 font-mono text-xs font-bold text-primary tabular-nums">
                                                                {formatPhpCentavos(
                                                                    product.sellingPriceCentavos,
                                                                    currency,
                                                                )}
                                                            </span>
                                                        </div>
                                                        <div className="flex flex-wrap items-center gap-1.5 text-[10px] text-muted-foreground">
                                                            {product.sku && (
                                                                <span className="font-mono">
                                                                    {
                                                                        product.sku
                                                                    }
                                                                </span>
                                                            )}
                                                            {product.category && (
                                                                <Badge
                                                                    variant="tag"
                                                                    className="px-1.5 py-0 text-[10px]"
                                                                >
                                                                    {
                                                                        product.category
                                                                    }
                                                                </Badge>
                                                            )}
                                                        </div>
                                                    </div>
                                                    <div className="flex items-center justify-between">
                                                        {product.trackInventory ? (
                                                            <Badge
                                                                variant={
                                                                    outOfStock
                                                                        ? 'danger'
                                                                        : lowStock
                                                                          ? 'warning'
                                                                          : 'tag'
                                                                }
                                                                className="px-1.5 py-0 text-[10px]"
                                                            >
                                                                {outOfStock
                                                                    ? 'Out of Stock'
                                                                    : `${product.stockOnHand} left`}
                                                            </Badge>
                                                        ) : (
                                                            <Badge
                                                                variant="tag"
                                                                className="px-1.5 py-0 text-[10px]"
                                                            >
                                                                Untracked
                                                            </Badge>
                                                        )}
                                                        {!outOfStock && (
                                                            <span className="text-[10px] font-medium text-muted-foreground">
                                                                + Add
                                                            </span>
                                                        )}
                                                    </div>
                                                </button>
                                            );
                                        })}
                                    </div>
                                )}
                            </CardContent>
                        </Card>
                    </div>

                    {/* Right Column: Cart & Split Payments */}
                    <div className="space-y-3 lg:col-span-5">
                        <Card>
                            <CardHeader className="space-y-2.5 pb-3">
                                <div className="flex items-center justify-between gap-2">
                                    <CardTitle className="text-sm">
                                        Current Cart ({cart.length})
                                    </CardTitle>
                                    {cart.length > 0 && (
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            onClick={resetRegister}
                                        >
                                            Clear
                                        </Button>
                                    )}
                                </div>

                                {/* Optional Client Selector */}
                                <div className="flex items-center justify-between gap-2 rounded-lg border border-border bg-muted/30 px-2.5 py-1.5">
                                    <div className="flex min-w-0 items-center gap-2 text-xs">
                                        <User className="size-3.5 shrink-0 text-muted-foreground" />
                                        <span className="truncate font-medium">
                                            {selectedClient
                                                ? selectedClient.fullName
                                                : 'Walk-In Customer'}
                                        </span>
                                    </div>
                                    <div className="flex shrink-0 items-center gap-1">
                                        {selectedClient && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon-sm"
                                                className="size-6"
                                                onClick={() =>
                                                    handleSelectClient(null)
                                                }
                                                aria-label="Clear client"
                                            >
                                                <X className="size-3" />
                                            </Button>
                                        )}
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="xs"
                                            onClick={() =>
                                                setClientPickerOpen(true)
                                            }
                                        >
                                            {selectedClient
                                                ? 'Change'
                                                : `Attach ${labels.client}`}
                                        </Button>
                                    </div>
                                </div>

                                {/* Inline Unpaid Visits Strip */}
                                {selectedClient && unpaidVisits.length > 0 && (
                                    <div className="space-y-1.5 rounded-lg border border-amber-500/30 bg-status-warning/50 p-2.5">
                                        <p className="text-[11px] font-semibold text-status-warning-foreground">
                                            {unpaidVisits.length} unpaid{' '}
                                            {unpaidVisits.length === 1
                                                ? 'visit'
                                                : 'visits'}
                                        </p>
                                        <div className="max-h-28 space-y-1 overflow-y-auto">
                                            {unpaidVisits.map((visit) => {
                                                const alreadyAdded = cart.some(
                                                    (i) =>
                                                        i.itemType ===
                                                            'service_record' &&
                                                        i.serviceRecordId ===
                                                            visit.id,
                                                );
                                                return (
                                                    <div
                                                        key={visit.id}
                                                        className="flex items-center justify-between gap-2 rounded-md bg-card px-2 py-1 text-[11px]"
                                                    >
                                                        <div className="min-w-0">
                                                            <p className="truncate font-medium text-foreground">
                                                                {
                                                                    visit.serviceName
                                                                }
                                                            </p>
                                                            <p className="font-mono text-[10px] text-muted-foreground tabular-nums">
                                                                Due:{' '}
                                                                {formatPhpCentavos(
                                                                    visit.remainingBalanceCentavos,
                                                                    currency,
                                                                )}
                                                            </p>
                                                        </div>
                                                        <Button
                                                            type="button"
                                                            size="xs"
                                                            variant="outline"
                                                            disabled={
                                                                alreadyAdded
                                                            }
                                                            onClick={() =>
                                                                addVisitToCart(
                                                                    visit,
                                                                )
                                                            }
                                                        >
                                                            {alreadyAdded
                                                                ? 'Added'
                                                                : '+ Add'}
                                                        </Button>
                                                    </div>
                                                );
                                            })}
                                        </div>
                                    </div>
                                )}
                            </CardHeader>

                            <CardContent className="space-y-4">
                                {/* Cart Items */}
                                {cart.length === 0 ? (
                                    <div className="rounded-lg border border-dashed border-border py-6 text-center text-xs text-muted-foreground">
                                        Scan a barcode or click a product to
                                        begin.
                                    </div>
                                ) : (
                                    <div className="max-h-56 divide-y divide-border overflow-y-auto rounded-lg border border-border">
                                        {cart.map((item) => (
                                            <div
                                                key={item.key}
                                                className="space-y-1.5 p-2.5 text-xs"
                                            >
                                                <div className="flex items-start justify-between gap-2">
                                                    <div className="min-w-0">
                                                        <div className="flex flex-wrap items-center gap-1.5">
                                                            <span className="font-semibold text-foreground">
                                                                {item.itemType ===
                                                                'product'
                                                                    ? item.name
                                                                    : item.description}
                                                            </span>
                                                            <Badge
                                                                variant={
                                                                    item.itemType ===
                                                                    'service_record'
                                                                        ? 'tagAccent'
                                                                        : 'tag'
                                                                }
                                                                className="px-1.5 py-0 text-[9px] uppercase"
                                                            >
                                                                {item.itemType ===
                                                                'service_record'
                                                                    ? 'Visit'
                                                                    : item.itemType ===
                                                                        'custom'
                                                                      ? 'Custom'
                                                                      : 'Product'}
                                                            </Badge>
                                                        </div>
                                                        {item.itemType ===
                                                        'service_record' ? (
                                                            <p className="text-[10px] text-muted-foreground">
                                                                Pre-discounted ·
                                                                Max{' '}
                                                                {formatPhpCentavos(
                                                                    item.maxBalanceCentavos,
                                                                    currency,
                                                                )}
                                                            </p>
                                                        ) : (
                                                            <p className="font-mono text-[10px] text-muted-foreground tabular-nums">
                                                                {formatPhpCentavos(
                                                                    item.unitPriceCentavos,
                                                                    currency,
                                                                )}{' '}
                                                                each
                                                            </p>
                                                        )}
                                                    </div>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-sm"
                                                        className="size-6 shrink-0 text-muted-foreground hover:text-destructive"
                                                        onClick={() =>
                                                            setCart((prev) =>
                                                                prev.filter(
                                                                    (i) =>
                                                                        i.key !==
                                                                        item.key,
                                                                ),
                                                            )
                                                        }
                                                        aria-label="Remove item"
                                                    >
                                                        <Trash2 className="size-3.5" />
                                                    </Button>
                                                </div>

                                                <div className="flex items-center justify-between gap-2">
                                                    {item.itemType ===
                                                    'service_record' ? (
                                                        <Input
                                                            type="number"
                                                            step="0.01"
                                                            min="0.01"
                                                            max={(
                                                                item.maxBalanceCentavos /
                                                                100
                                                            ).toFixed(2)}
                                                            value={
                                                                item.settlementMajor
                                                            }
                                                            onChange={(e) =>
                                                                setCart(
                                                                    (prev) =>
                                                                        prev.map(
                                                                            (
                                                                                c,
                                                                            ) =>
                                                                                c.key ===
                                                                                    item.key &&
                                                                                c.itemType ===
                                                                                    'service_record'
                                                                                    ? {
                                                                                          ...c,
                                                                                          settlementMajor:
                                                                                              e
                                                                                                  .target
                                                                                                  .value,
                                                                                      }
                                                                                    : c,
                                                                        ),
                                                                )
                                                            }
                                                            className="h-7 w-28 font-mono text-xs"
                                                        />
                                                    ) : (
                                                        <div className="inline-flex items-center gap-1 rounded-md border border-border p-0.5">
                                                            <Button
                                                                type="button"
                                                                variant="ghost"
                                                                size="icon-sm"
                                                                className="size-6"
                                                                onClick={() =>
                                                                    updateQty(
                                                                        item.key,
                                                                        -1,
                                                                    )
                                                                }
                                                            >
                                                                <Minus className="size-3" />
                                                            </Button>
                                                            <span className="w-7 text-center font-mono text-xs font-semibold tabular-nums">
                                                                {item.quantity}
                                                            </span>
                                                            <Button
                                                                type="button"
                                                                variant="ghost"
                                                                size="icon-sm"
                                                                className="size-6"
                                                                onClick={() =>
                                                                    updateQty(
                                                                        item.key,
                                                                        1,
                                                                    )
                                                                }
                                                            >
                                                                <Plus className="size-3" />
                                                            </Button>
                                                        </div>
                                                    )}

                                                    <span className="font-mono text-xs font-bold tabular-nums">
                                                        {formatPhpCentavos(
                                                            item.itemType ===
                                                                'service_record'
                                                                ? parseMajorToMinorHalfUp(
                                                                      item.settlementMajor,
                                                                  )
                                                                : item.unitPriceCentavos *
                                                                      item.quantity,
                                                            currency,
                                                        )}
                                                    </span>
                                                </div>
                                            </div>
                                        ))}
                                    </div>
                                )}

                                {/* Retail Discount Controls */}
                                {retailGrossCentavos > 0 && (
                                    <div className="space-y-2 rounded-lg border border-border bg-muted/20 p-2.5">
                                        <div className="flex items-center justify-between text-[11px]">
                                            <span className="font-semibold text-foreground">
                                                Retail Discount
                                            </span>
                                            <span className="text-[10px] text-muted-foreground">
                                                {isVatRegistered
                                                    ? 'VAT-Registered (12% exempt on SC/PWD)'
                                                    : 'Non-VAT'}
                                            </span>
                                        </div>
                                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                                            <select
                                                className={SELECT_CLASS}
                                                value={discountType}
                                                onChange={(e) => {
                                                    setDiscountType(
                                                        e.target
                                                            .value as DiscountType,
                                                    );
                                                    setDiscountValueRaw('');
                                                }}
                                            >
                                                {DISCOUNT_OPTIONS.map((opt) => (
                                                    <option
                                                        key={opt.value}
                                                        value={opt.value}
                                                    >
                                                        {opt.label}
                                                    </option>
                                                ))}
                                            </select>

                                            {(discountType === 'fixed' ||
                                                discountType ===
                                                    'percentage') && (
                                                <Input
                                                    type="number"
                                                    step="0.01"
                                                    min="0"
                                                    value={discountValueRaw}
                                                    onChange={(e) =>
                                                        setDiscountValueRaw(
                                                            e.target.value,
                                                        )
                                                    }
                                                    placeholder={
                                                        discountType === 'fixed'
                                                            ? 'Amount (₱)'
                                                            : 'Percent (%)'
                                                    }
                                                    className="h-9 font-mono text-xs"
                                                />
                                            )}

                                            {(discountType ===
                                                'senior_citizen' ||
                                                discountType === 'pwd') && (
                                                <Input
                                                    value={oscaPwdId}
                                                    onChange={(e) =>
                                                        setOscaPwdId(
                                                            e.target.value,
                                                        )
                                                    }
                                                    placeholder="OSCA / PWD ID #"
                                                    className="h-9 font-mono text-xs"
                                                />
                                            )}
                                        </div>
                                        {discountValidationError && (
                                            <p className="text-[11px] text-destructive">
                                                {discountValidationError}
                                            </p>
                                        )}
                                    </div>
                                )}

                                {/* Totals Summary */}
                                <div className="space-y-1 rounded-lg border border-border bg-muted/30 p-3 text-xs tabular-nums">
                                    {retailGrossCentavos > 0 && (
                                        <div className="flex justify-between text-muted-foreground">
                                            <span>Retail Subtotal</span>
                                            <span className="font-mono">
                                                {formatPhpCentavos(
                                                    retailGrossCentavos,
                                                    currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                    {discountCalc.vatExemptAmountMinor > 0 && (
                                        <div className="flex justify-between text-muted-foreground">
                                            <span>Less 12% VAT Exempt</span>
                                            <span className="font-mono">
                                                -
                                                {formatPhpCentavos(
                                                    discountCalc.vatExemptAmountMinor,
                                                    currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                    {discountCalc.discountAmountMinor > 0 && (
                                        <div className="flex justify-between text-muted-foreground">
                                            <span>Retail Discount</span>
                                            <span className="font-mono">
                                                -
                                                {formatPhpCentavos(
                                                    discountCalc.discountAmountMinor,
                                                    currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                    {serviceSettlementCentavos > 0 && (
                                        <div className="flex justify-between text-muted-foreground">
                                            <span>Visits Settled</span>
                                            <span className="font-mono">
                                                {formatPhpCentavos(
                                                    serviceSettlementCentavos,
                                                    currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                    <div className="flex justify-between border-t border-border pt-2 text-base font-bold text-foreground">
                                        <span>Grand Total</span>
                                        <span className="font-mono text-primary">
                                            {formatPhpCentavos(
                                                grandTotalCentavos,
                                                currency,
                                            )}
                                        </span>
                                    </div>
                                </div>

                                {/* Split Payment Panel */}
                                <div className="space-y-2">
                                    <div className="flex items-center justify-between">
                                        <Label className="text-xs font-semibold">
                                            Payments
                                        </Label>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            onClick={handleAddSplitPayment}
                                        >
                                            <Plus className="size-3.5" />
                                            Split Payment
                                        </Button>
                                    </div>

                                    {payments.map((pay, idx) => (
                                        <div
                                            key={pay.key}
                                            className="space-y-2 rounded-lg border border-border p-2.5"
                                        >
                                            <div className="flex items-center gap-2">
                                                <select
                                                    className={cn(
                                                        SELECT_CLASS,
                                                        'w-32 shrink-0',
                                                    )}
                                                    value={pay.method}
                                                    onChange={(e) => {
                                                        const nextMethod = e
                                                            .target
                                                            .value as CounterSaleMethod;
                                                        setPayments((prev) =>
                                                            prev.map((p) =>
                                                                p.key ===
                                                                pay.key
                                                                    ? {
                                                                          ...p,
                                                                          method: nextMethod,
                                                                          tenderedMajor:
                                                                              nextMethod ===
                                                                              'cash'
                                                                                  ? p.tenderedMajor
                                                                                  : '',
                                                                      }
                                                                    : p,
                                                            ),
                                                        );
                                                    }}
                                                >
                                                    {allowedMethods.map((m) => (
                                                        <option
                                                            key={m}
                                                            value={m}
                                                        >
                                                            {formatSlipMethodLabel(
                                                                m,
                                                                paymentMethods,
                                                            )}
                                                        </option>
                                                    ))}
                                                </select>
                                                <Input
                                                    type="number"
                                                    step="0.01"
                                                    min="0"
                                                    value={pay.amountMajor}
                                                    onChange={(e) =>
                                                        setPayments((prev) =>
                                                            prev.map((p) =>
                                                                p.key ===
                                                                pay.key
                                                                    ? {
                                                                          ...p,
                                                                          amountMajor:
                                                                              e
                                                                                  .target
                                                                                  .value,
                                                                      }
                                                                    : p,
                                                            ),
                                                        )
                                                    }
                                                    aria-label={`Payment ${idx + 1} amount`}
                                                    className="h-9 flex-1 font-mono text-xs"
                                                />
                                                {payments.length > 1 && (
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-sm"
                                                        onClick={() =>
                                                            setPayments(
                                                                (prev) =>
                                                                    prev.filter(
                                                                        (p) =>
                                                                            p.key !==
                                                                            pay.key,
                                                                    ),
                                                            )
                                                        }
                                                    >
                                                        <Trash2 className="size-3.5 text-muted-foreground" />
                                                    </Button>
                                                )}
                                            </div>

                                            {pay.method === 'cash' ? (
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    <Input
                                                        type="number"
                                                        step="0.01"
                                                        min="0"
                                                        value={
                                                            pay.tenderedMajor
                                                        }
                                                        onChange={(e) =>
                                                            setPayments(
                                                                (prev) =>
                                                                    prev.map(
                                                                        (p) =>
                                                                            p.key ===
                                                                            pay.key
                                                                                ? {
                                                                                      ...p,
                                                                                      tenderedMajor:
                                                                                          e
                                                                                              .target
                                                                                              .value,
                                                                                  }
                                                                                : p,
                                                                    ),
                                                            )
                                                        }
                                                        placeholder="Cash tendered"
                                                        className="h-8 flex-1 font-mono text-xs"
                                                    />
                                                    {[
                                                        {
                                                            label: 'Exact',
                                                            val: pay.amountMajor,
                                                        },
                                                        {
                                                            label: '₱500',
                                                            val: '500.00',
                                                        },
                                                        {
                                                            label: '₱1,000',
                                                            val: '1000.00',
                                                        },
                                                    ].map((preset) => (
                                                        <Button
                                                            key={preset.label}
                                                            type="button"
                                                            variant="outline"
                                                            size="xs"
                                                            onClick={() =>
                                                                setPayments(
                                                                    (prev) =>
                                                                        prev.map(
                                                                            (
                                                                                p,
                                                                            ) =>
                                                                                p.key ===
                                                                                pay.key
                                                                                    ? {
                                                                                          ...p,
                                                                                          tenderedMajor:
                                                                                              preset.val,
                                                                                      }
                                                                                    : p,
                                                                        ),
                                                                )
                                                            }
                                                        >
                                                            {preset.label}
                                                        </Button>
                                                    ))}
                                                </div>
                                            ) : (
                                                <Input
                                                    value={pay.referenceNo}
                                                    onChange={(e) =>
                                                        setPayments((prev) =>
                                                            prev.map((p) =>
                                                                p.key ===
                                                                pay.key
                                                                    ? {
                                                                          ...p,
                                                                          referenceNo:
                                                                              e
                                                                                  .target
                                                                                  .value,
                                                                      }
                                                                    : p,
                                                            ),
                                                        )
                                                    }
                                                    placeholder="Reference # (optional)"
                                                    className="h-8 font-mono text-xs"
                                                />
                                            )}
                                        </div>
                                    ))}

                                    <div className="flex items-center justify-between text-xs tabular-nums">
                                        {paymentSummary.remainingDue !== 0 ? (
                                            <span className="font-medium text-amber-600 dark:text-amber-400">
                                                Remaining due:{' '}
                                                {formatPhpCentavos(
                                                    paymentSummary.remainingDue,
                                                    currency,
                                                )}
                                            </span>
                                        ) : (
                                            <span className="text-muted-foreground">
                                                Payments balanced
                                            </span>
                                        )}
                                        {paymentSummary.totalChange > 0 && (
                                            <span className="font-mono font-bold text-primary">
                                                Change:{' '}
                                                {formatPhpCentavos(
                                                    paymentSummary.totalChange,
                                                    currency,
                                                )}
                                            </span>
                                        )}
                                    </div>
                                </div>

                                <Input
                                    value={notes}
                                    onChange={(e) => setNotes(e.target.value)}
                                    placeholder="Slip notes (optional)"
                                    className="h-8 text-xs"
                                />

                                {checkoutError && (
                                    <div className="flex items-start gap-2 rounded-lg border border-red-600/20 bg-status-danger p-2.5 text-xs text-status-danger-foreground">
                                        <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                                        <span>{checkoutError}</span>
                                    </div>
                                )}

                                <Button
                                    type="button"
                                    disabled={
                                        submitting ||
                                        cart.length === 0 ||
                                        Boolean(discountValidationError) ||
                                        paymentSummary.remainingDue !== 0 ||
                                        paymentSummary.cashShort
                                    }
                                    onClick={() =>
                                        void handleCompleteCheckout()
                                    }
                                    className="h-11 w-full text-sm font-semibold"
                                >
                                    {submitting
                                        ? 'Completing...'
                                        : `Complete Checkout · ${formatPhpCentavos(grandTotalCentavos, currency)}`}
                                </Button>

                                <p className="text-center text-[10px] text-muted-foreground">
                                    Issues a supplementary Order /
                                    Acknowledgment Slip —{' '}
                                    {ORDER_SLIP_EOPT_NOTICE}
                                </p>
                            </CardContent>
                        </Card>
                    </div>
                </div>
            ) : (
                <Card>
                    <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                        <div>
                            <CardTitle className="text-base">
                                Recent Slips ({slips.length})
                            </CardTitle>
                            <CardDescription>
                                Reprint thermal/A5 order slips or void mistakes
                                with automatic restocking.
                            </CardDescription>
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <div className="inline-flex rounded-lg border border-border bg-muted/40 p-0.5">
                                {(['all', 'completed', 'voided'] as const).map(
                                    (status) => (
                                        <button
                                            key={status}
                                            type="button"
                                            onClick={() =>
                                                setSlipStatusFilter(status)
                                            }
                                            className={cn(
                                                'rounded-md px-2.5 py-1 text-[11px] font-medium capitalize transition-colors',
                                                slipStatusFilter === status
                                                    ? 'bg-background text-foreground shadow-2xs'
                                                    : 'text-muted-foreground hover:text-foreground',
                                            )}
                                        >
                                            {status}
                                        </button>
                                    ),
                                )}
                            </div>
                            <div className="relative w-full sm:w-56">
                                <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                                <Input
                                    value={slipSearch}
                                    onChange={(e) =>
                                        setSlipSearch(e.target.value)
                                    }
                                    placeholder="Search slip # or client..."
                                    className="h-8 pl-8 text-xs"
                                />
                            </div>
                        </div>
                    </CardHeader>

                    <CardContent>
                        {slips.length === 0 ? (
                            <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                                <Receipt className="mb-3 size-8 text-muted-foreground" />
                                <p className="text-sm font-medium">
                                    No counter slips yet
                                </p>
                                <p className="mt-1 text-xs text-muted-foreground">
                                    Complete a checkout in the Register tab to
                                    generate an order slip.
                                </p>
                            </div>
                        ) : (
                            <div className="divide-y divide-border rounded-xl border border-border">
                                {slips.map((sale) => {
                                    const slipNo =
                                        sale.slipNumber?.trim() ||
                                        sale.provisionalSlipNumber ||
                                        'PENDING';
                                    const isHighlighted =
                                        Boolean(highlightSlipId) &&
                                        sale.id === highlightSlipId;
                                    return (
                                        <div
                                            key={sale.id}
                                            className={cn(
                                                'flex flex-col gap-3 p-4 transition-colors hover:bg-muted/30 sm:flex-row sm:items-center sm:justify-between',
                                                isHighlighted &&
                                                    'bg-primary/5 ring-1 ring-primary/40 ring-inset',
                                            )}
                                        >
                                            <div className="min-w-0 space-y-1">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <Badge
                                                        variant={
                                                            sale.slipNumber
                                                                ? 'tagAccent'
                                                                : 'tagWarning'
                                                        }
                                                        className="font-mono"
                                                    >
                                                        {slipNo}
                                                    </Badge>
                                                    <span className="font-semibold text-foreground">
                                                        {sale.clientName ??
                                                            'Walk-In Customer'}
                                                    </span>
                                                    <Badge
                                                        variant={
                                                            sale.status ===
                                                            'completed'
                                                                ? 'success'
                                                                : 'danger'
                                                        }
                                                    >
                                                        {sale.status}
                                                    </Badge>
                                                    {sale.syncStatus ===
                                                        'pending' && (
                                                        <Badge variant="tag">
                                                            <Clock className="size-3" />
                                                            Pending Sync
                                                        </Badge>
                                                    )}
                                                </div>
                                                <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                                                    <span>
                                                        {sale.items.length}{' '}
                                                        {sale.items.length === 1
                                                            ? 'item'
                                                            : 'items'}
                                                    </span>
                                                    <span>
                                                        {sale.payments
                                                            .map((p) =>
                                                                formatSlipMethodLabel(
                                                                    p.method,
                                                                    paymentMethods,
                                                                ),
                                                            )
                                                            .join(' + ')}
                                                    </span>
                                                    <span>
                                                        {new Date(
                                                            sale.completedAt,
                                                        ).toLocaleString()}
                                                    </span>
                                                    {sale.voidReason && (
                                                        <span className="text-destructive">
                                                            Void:{' '}
                                                            {sale.voidReason}
                                                        </span>
                                                    )}
                                                </div>
                                            </div>

                                            <div className="flex shrink-0 flex-wrap items-center gap-2">
                                                <span className="mr-1 font-mono text-sm font-bold tabular-nums">
                                                    {formatPhpCentavos(
                                                        sale.grandTotalCentavos,
                                                        currency,
                                                    )}
                                                </span>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="xs"
                                                    onClick={() =>
                                                        void printCounterOrderSlipWithFallback(
                                                            {
                                                                sale,
                                                                organization,
                                                                paymentMethods,
                                                                settings:
                                                                    deviceSettings,
                                                                onFallbackOpen:
                                                                    (s) =>
                                                                        setPreviewSale(
                                                                            s,
                                                                        ),
                                                            },
                                                        )
                                                    }
                                                >
                                                    <Printer className="size-3.5" />
                                                    Reprint Slip
                                                </Button>
                                                {canVoid &&
                                                    sale.status ===
                                                        'completed' && (
                                                        <Button
                                                            type="button"
                                                            variant="outline"
                                                            size="xs"
                                                            className="text-destructive hover:bg-destructive/10"
                                                            onClick={() => {
                                                                setVoidTarget(
                                                                    sale,
                                                                );
                                                                setVoidReason(
                                                                    '',
                                                                );
                                                                setVoidError(
                                                                    null,
                                                                );
                                                            }}
                                                        >
                                                            <Ban className="size-3.5" />
                                                            Void Slip
                                                        </Button>
                                                    )}
                                            </div>
                                        </div>
                                    );
                                })}
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            {/* Client Picker Dialog */}
            <Dialog open={clientPickerOpen} onOpenChange={setClientPickerOpen}>
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Attach {labels.client}</DialogTitle>
                        <DialogDescription>
                            Link this slip to a {labels.client.toLowerCase()} to
                            settle unpaid visits alongside retail items.
                        </DialogDescription>
                    </DialogHeader>
                    <Input
                        autoFocus
                        value={clientQuery}
                        onChange={(e) => setClientQuery(e.target.value)}
                        placeholder={`Search ${labels.clients.toLowerCase()}...`}
                    />
                    <div className="max-h-64 divide-y divide-border overflow-y-auto rounded-lg border border-border">
                        <button
                            type="button"
                            onClick={() => handleSelectClient(null)}
                            className="flex w-full items-center justify-between px-3 py-2 text-left text-xs hover:bg-muted/40"
                        >
                            <span className="font-medium">
                                Walk-In Customer
                            </span>
                            <Badge variant="tag">No client</Badge>
                        </button>
                        {(clientsQuery.data ?? []).map((client) => (
                            <button
                                key={client.id}
                                type="button"
                                onClick={() => handleSelectClient(client)}
                                className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-xs hover:bg-muted/40"
                            >
                                <div className="min-w-0">
                                    <p className="truncate font-medium text-foreground">
                                        {client.fullName}
                                    </p>
                                    {client.phone && (
                                        <p className="truncate text-[11px] text-muted-foreground">
                                            {client.phone}
                                        </p>
                                    )}
                                </div>
                                {client.balanceDueCentavos > 0 && (
                                    <Badge
                                        variant="tagWarning"
                                        className="shrink-0 font-mono text-[10px]"
                                    >
                                        Due{' '}
                                        {formatPhpCentavos(
                                            client.balanceDueCentavos,
                                            currency,
                                        )}
                                    </Badge>
                                )}
                            </button>
                        ))}
                    </div>
                </DialogContent>
            </Dialog>

            {/* Void Slip Confirmation Dialog */}
            <Dialog
                open={Boolean(voidTarget)}
                onOpenChange={(open) => {
                    if (!open) {
                        setVoidTarget(null);
                    }
                }}
            >
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Void Counter Slip</DialogTitle>
                        <DialogDescription>
                            Restocks tracked items and voids any linked visit
                            payments for{' '}
                            <span className="font-mono font-semibold text-foreground">
                                {voidTarget?.slipNumber ??
                                    voidTarget?.provisionalSlipNumber}
                            </span>
                            .
                        </DialogDescription>
                    </DialogHeader>
                    <form className="space-y-3" onSubmit={handleConfirmVoid}>
                        <div className="space-y-1.5">
                            <Label htmlFor="void-slip-reason">
                                Reason (required)
                            </Label>
                            <Input
                                id="void-slip-reason"
                                value={voidReason}
                                onChange={(e) => setVoidReason(e.target.value)}
                                placeholder="e.g. Duplicate ring-up or customer returned item"
                                autoFocus
                            />
                        </div>
                        {voidError && (
                            <p className="text-xs text-destructive">
                                {voidError}
                            </p>
                        )}
                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => setVoidTarget(null)}
                                disabled={voiding}
                            >
                                Cancel
                            </Button>
                            <Button
                                type="submit"
                                variant="destructive"
                                disabled={voiding}
                            >
                                {voiding ? 'Voiding...' : 'Confirm Void'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Light-Mode Order Slip Dialog */}
            <OrderSlipDialog
                sale={previewSale}
                open={Boolean(previewSale)}
                onOpenChange={(open) => {
                    if (!open) {
                        setPreviewSale(null);
                    }
                }}
            />
        </div>
    );
}

import { useQuery } from '@tanstack/react-query';
import {
    AlertTriangle,
    Clock,
    ExternalLink,
    Package,
    PackagePlus,
    PackageX,
    ScanBarcode,
    SlidersHorizontal,
    X,
} from 'lucide-react';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'react-router-dom';

import { ProductDetailSheet } from '@/components/retail/product-detail-sheet';
import { getStockBadgeMeta } from '@/components/retail/stock-helpers';
import { StockMovementSheet } from '@/components/retail/stock-movement-sheet';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTerminology } from '@/hooks/use-workspace';
import { formatPhpCentavos } from '@/lib/billing-math';
import {
    getInventorySummary,
    listProducts,
    openExternalUrl,
} from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import type { ProductRecord } from '@/types/folix';

type StatusFilter = 'all' | 'low_stock' | 'out_of_stock' | 'untracked';

const STATUS_TABS: { key: StatusFilter; label: string }[] = [
    { key: 'all', label: 'All' },
    { key: 'low_stock', label: 'Low Stock' },
    { key: 'out_of_stock', label: 'Out / Negative' },
    { key: 'untracked', label: 'Untracked' },
];

export function InventoryPage() {
    const [searchParams, setSearchParams] = useSearchParams();
    const { enabledModules } = useTerminology();
    const apiBaseUrl = useSyncStore((s) => s.apiBaseUrl);
    const retailInventoryActive = enabledModules.includes('retail_inventory');

    const [search, setSearch] = useState('');
    const [category, setCategory] = useState('all');
    const [status, setStatus] = useState<StatusFilter>('all');
    const scanInputRef = useRef<HTMLInputElement>(null);

    // Clean sibling drawer handoff (never nest Radix Sheet focus traps)
    const [selectedProductId, setSelectedProductId] = useState<string | null>(
        null,
    );
    const [detailOpen, setDetailOpen] = useState(false);
    const [movementOpen, setMovementOpen] = useState(false);
    const [movementProduct, setMovementProduct] =
        useState<ProductRecord | null>(null);
    const [movementMode, setMovementMode] = useState<'stock_in' | 'adjust'>(
        'stock_in',
    );
    const [reopenDetailAfterMovement, setReopenDetailAfterMovement] =
        useState(false);

    // Auto-open product drawer from Command Palette (?productId=...)
    useEffect(() => {
        const paramId = searchParams.get('productId');
        if (!paramId) {
            return;
        }
        setSelectedProductId(paramId);
        setDetailOpen(true);
        const next = new URLSearchParams(searchParams);
        next.delete('productId');
        setSearchParams(next, { replace: true });
    }, [searchParams, setSearchParams]);

    const summaryQuery = useQuery({
        queryKey: ['inventory-summary'],
        queryFn: getInventorySummary,
        enabled: retailInventoryActive,
    });

    const productsQuery = useQuery({
        queryKey: ['products', search.trim(), category, status],
        queryFn: () =>
            listProducts({
                search: search.trim() || null,
                category: category === 'all' ? null : category,
                status: status === 'all' ? null : status,
            }),
        enabled: retailInventoryActive,
    });

    const summary = summaryQuery.data ?? {
        activeProductsCount: 0,
        lowStockCount: 0,
        outOfStockCount: 0,
        pendingMovementsCount: 0,
        categories: [],
    };
    const products = productsQuery.data ?? [];

    function handleOpenDetail(productId: string) {
        setSelectedProductId(productId);
        setDetailOpen(true);
    }

    function handleRequestMovementFromList(
        product: ProductRecord,
        mode: 'stock_in' | 'adjust',
    ) {
        setReopenDetailAfterMovement(false);
        setMovementProduct(product);
        setMovementMode(mode);
        setMovementOpen(true);
    }

    function handleRequestMovementFromDetail(
        product: ProductRecord,
        mode: 'stock_in' | 'adjust',
    ) {
        setReopenDetailAfterMovement(true);
        setDetailOpen(false);
        setMovementProduct(product);
        setMovementMode(mode);
        setMovementOpen(true);
    }

    function handleMovementOpenChange(nextOpen: boolean) {
        setMovementOpen(nextOpen);
        if (!nextOpen && reopenDetailAfterMovement && movementProduct) {
            setReopenDetailAfterMovement(false);
            setSelectedProductId(movementProduct.id);
            setDetailOpen(true);
        }
    }

    async function handleScanSubmit(event: FormEvent) {
        event.preventDefault();
        const needle = search.trim().toLowerCase();
        if (!needle) {
            return;
        }
        const match = products.find(
            (p) =>
                p.barcode?.toLowerCase() === needle ||
                p.sku?.toLowerCase() === needle,
        );
        if (match) {
            handleOpenDetail(match.id);
            return;
        }
        // Fallback: query unfiltered catalog in case active filters hid the scanned item.
        const allMatches = await listProducts({ search: needle }).catch(
            () => [],
        );
        const exact = allMatches.find(
            (p) =>
                p.barcode?.toLowerCase() === needle ||
                p.sku?.toLowerCase() === needle,
        );
        if (exact) {
            handleOpenDetail(exact.id);
        } else {
            toast.warning(
                'No exact barcode/SKU match',
                `Scanned value: "${search.trim()}"`,
            );
        }
    }

    async function handleOpenWebCatalog() {
        const base = (apiBaseUrl || 'https://app.folix.ph').replace(/\/+$/, '');
        await openExternalUrl(`${base}/workspace/inventory`);
    }

    if (!retailInventoryActive) {
        return (
            <Card className="border-dashed">
                <CardContent className="flex flex-col items-center justify-center gap-3 py-14 text-center">
                    <div className="flex size-12 items-center justify-center rounded-xl bg-muted text-muted-foreground">
                        <Package className="size-6" />
                    </div>
                    <div className="space-y-1">
                        <h2 className="text-base font-semibold text-foreground">
                            Retail Inventory is not enabled
                        </h2>
                        <p className="max-w-md text-xs text-muted-foreground">
                            Enable the Retail Inventory add-on in Web
                            Back-Office → Settings → Modules &amp; Add-Ons, then
                            sync this terminal.
                        </p>
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="cursor-pointer gap-1.5"
                        onClick={() =>
                            void openExternalUrl(
                                `${(apiBaseUrl || 'https://app.folix.ph').replace(/\/+$/, '')}/settings/modules`,
                            )
                        }
                    >
                        <ExternalLink className="size-3.5" />
                        <span>Open Modules in Web</span>
                    </Button>
                </CardContent>
            </Card>
        );
    }

    return (
        <div className="space-y-5">
            {/* Header */}
            <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight text-foreground">
                        Inventory
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Browse cached retail products, scan barcodes, and queue
                        Stock In or Adjustments offline.
                    </p>
                </div>

                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="cursor-pointer gap-1.5"
                    onClick={() => void handleOpenWebCatalog()}
                >
                    <ExternalLink className="size-3.5" />
                    <span>Manage Catalog in Web</span>
                </Button>
            </div>

            {/* KPI Strip */}
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
                <Card className="border-border/80 py-0">
                    <CardContent className="flex items-start justify-between gap-2 p-4">
                        <div className="space-y-1">
                            <p className="text-xs font-medium text-muted-foreground">
                                Active Products
                            </p>
                            <p className="text-2xl font-semibold text-foreground tabular-nums">
                                {summary.activeProductsCount}
                            </p>
                        </div>
                        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
                            <Package className="size-4" />
                        </span>
                    </CardContent>
                </Card>

                <Card
                    onClick={() => setStatus('low_stock')}
                    className="cursor-pointer border-border/80 py-0 transition-colors hover:border-amber-500/40"
                >
                    <CardContent className="flex items-start justify-between gap-2 p-4">
                        <div className="space-y-1">
                            <p className="text-xs font-medium text-muted-foreground">
                                Low Stock
                            </p>
                            <p
                                className={cn(
                                    'text-2xl font-semibold tabular-nums',
                                    summary.lowStockCount > 0
                                        ? 'text-amber-600 dark:text-amber-400'
                                        : 'text-foreground',
                                )}
                            >
                                {summary.lowStockCount}
                            </p>
                        </div>
                        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-amber-500/12 text-amber-600 dark:text-amber-400">
                            <AlertTriangle className="size-4" />
                        </span>
                    </CardContent>
                </Card>

                <Card
                    onClick={() => setStatus('out_of_stock')}
                    className="cursor-pointer border-border/80 py-0 transition-colors hover:border-rose-500/40"
                >
                    <CardContent className="flex items-start justify-between gap-2 p-4">
                        <div className="space-y-1">
                            <p className="text-xs font-medium text-muted-foreground">
                                Out / Negative
                            </p>
                            <p
                                className={cn(
                                    'text-2xl font-semibold tabular-nums',
                                    summary.outOfStockCount > 0
                                        ? 'text-rose-600 dark:text-rose-400'
                                        : 'text-foreground',
                                )}
                            >
                                {summary.outOfStockCount}
                            </p>
                        </div>
                        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-rose-500/12 text-rose-600 dark:text-rose-400">
                            <PackageX className="size-4" />
                        </span>
                    </CardContent>
                </Card>

                <Card className="border-border/80 py-0">
                    <CardContent className="flex items-start justify-between gap-2 p-4">
                        <div className="space-y-1">
                            <p className="text-xs font-medium text-muted-foreground">
                                Pending Movements
                            </p>
                            <p
                                className={cn(
                                    'text-2xl font-semibold tabular-nums',
                                    summary.pendingMovementsCount > 0
                                        ? 'text-sky-600 dark:text-sky-400'
                                        : 'text-foreground',
                                )}
                            >
                                {summary.pendingMovementsCount}
                            </p>
                        </div>
                        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-sky-500/12 text-sky-600 dark:text-sky-400">
                            <Clock className="size-4" />
                        </span>
                    </CardContent>
                </Card>
            </div>

            {/* Filter Toolbar + Product List */}
            <Card className="overflow-hidden border-border/80 py-0">
                <div className="space-y-3 border-b border-border/70 p-4">
                    <form
                        onSubmit={(e) => void handleScanSubmit(e)}
                        className="flex flex-wrap items-center gap-2.5"
                    >
                        <div className="relative min-w-[240px] flex-1">
                            <ScanBarcode
                                aria-hidden="true"
                                className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
                            />
                            <Input
                                ref={scanInputRef}
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder="Search product, SKU, or scan barcode + Enter..."
                                aria-label="Search or scan barcode"
                                className="h-9 pr-8 pl-9 font-mono text-xs"
                            />
                            {search && (
                                <button
                                    type="button"
                                    onClick={() => {
                                        setSearch('');
                                        scanInputRef.current?.focus();
                                    }}
                                    aria-label="Clear search"
                                    className="absolute top-1/2 right-2.5 -translate-y-1/2 cursor-pointer text-muted-foreground hover:text-foreground"
                                >
                                    <X className="size-3.5" />
                                </button>
                            )}
                        </div>

                        {summary.categories.length > 0 && (
                            <select
                                value={category}
                                onChange={(e) => setCategory(e.target.value)}
                                aria-label="Filter by category"
                                className="flex h-9 rounded-lg border border-input bg-card px-3 text-xs text-foreground outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
                            >
                                <option value="all">All categories</option>
                                {summary.categories.map((cat) => (
                                    <option key={cat} value={cat}>
                                        {cat}
                                    </option>
                                ))}
                            </select>
                        )}
                    </form>

                    <div className="flex flex-wrap items-center gap-1.5">
                        {STATUS_TABS.map((tab) => {
                            const active = status === tab.key;
                            return (
                                <button
                                    key={tab.key}
                                    type="button"
                                    onClick={() => setStatus(tab.key)}
                                    className={cn(
                                        'cursor-pointer rounded-full border px-3 py-1 text-xs font-medium transition-colors',
                                        active
                                            ? 'border-primary bg-primary text-primary-foreground'
                                            : 'border-border bg-card text-muted-foreground hover:bg-muted/60 hover:text-foreground',
                                    )}
                                >
                                    {tab.label}
                                </button>
                            );
                        })}
                    </div>
                </div>

                {products.length === 0 ? (
                    <div className="flex flex-col items-center justify-center gap-2 py-14 text-center">
                        <Package className="size-8 text-muted-foreground/60" />
                        <p className="text-sm font-medium text-foreground">
                            {search.trim() ||
                            category !== 'all' ||
                            status !== 'all'
                                ? 'No matching products'
                                : 'No cached products yet'}
                        </p>
                        <p className="max-w-sm text-xs text-muted-foreground">
                            {search.trim() ||
                            category !== 'all' ||
                            status !== 'all'
                                ? 'Try clearing your search or status filter.'
                                : 'Add products in Web Back-Office, then press Sync Now to cache them offline.'}
                        </p>
                    </div>
                ) : (
                    <div className="overflow-x-auto">
                        <table className="w-full text-sm">
                            <thead>
                                <tr className="border-b border-border/70 bg-muted/30 text-left text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">
                                    <th className="px-4 py-2.5">Product</th>
                                    <th className="px-4 py-2.5">Stock</th>
                                    <th className="px-4 py-2.5 text-right">
                                        Price
                                    </th>
                                    <th className="px-4 py-2.5 text-right">
                                        Actions
                                    </th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-dashed divide-border/80">
                                {products.map((product) => {
                                    const badgeMeta =
                                        getStockBadgeMeta(product);
                                    return (
                                        <tr
                                            key={product.id}
                                            onClick={(e) => {
                                                if (
                                                    (
                                                        e.target as HTMLElement
                                                    ).closest('button')
                                                ) {
                                                    return;
                                                }
                                                handleOpenDetail(product.id);
                                            }}
                                            className="cursor-pointer transition-colors hover:bg-muted/35"
                                        >
                                            <td className="px-4 py-3">
                                                <div className="min-w-0 space-y-1">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <span className="font-medium text-foreground">
                                                            {product.name}
                                                        </span>
                                                        {product.category && (
                                                            <Badge
                                                                variant="tag"
                                                                className="text-[10px]"
                                                            >
                                                                {
                                                                    product.category
                                                                }
                                                            </Badge>
                                                        )}
                                                    </div>
                                                    {(product.sku ||
                                                        product.barcode) && (
                                                        <div className="flex flex-wrap gap-1.5">
                                                            {product.sku && (
                                                                <span className="rounded border border-border/70 bg-muted/40 px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                                                                    SKU:{' '}
                                                                    {
                                                                        product.sku
                                                                    }
                                                                </span>
                                                            )}
                                                            {product.barcode && (
                                                                <span className="rounded border border-border/70 bg-muted/40 px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                                                                    {
                                                                        product.barcode
                                                                    }
                                                                </span>
                                                            )}
                                                        </div>
                                                    )}
                                                </div>
                                            </td>
                                            <td className="px-4 py-3 whitespace-nowrap">
                                                <Badge
                                                    variant={badgeMeta.variant}
                                                >
                                                    {badgeMeta.label}
                                                </Badge>
                                            </td>
                                            <td className="px-4 py-3 text-right font-medium whitespace-nowrap text-foreground tabular-nums">
                                                {formatPhpCentavos(
                                                    product.sellingPriceCentavos,
                                                )}
                                            </td>
                                            <td className="px-4 py-3 text-right whitespace-nowrap">
                                                {product.trackInventory ? (
                                                    <div className="inline-flex items-center gap-1.5">
                                                        <Button
                                                            type="button"
                                                            size="xs"
                                                            variant="outline"
                                                            className="cursor-pointer gap-1"
                                                            onClick={() =>
                                                                handleRequestMovementFromList(
                                                                    product,
                                                                    'stock_in',
                                                                )
                                                            }
                                                        >
                                                            <PackagePlus className="size-3.5" />
                                                            <span>
                                                                Stock In
                                                            </span>
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="xs"
                                                            variant="ghost"
                                                            className="cursor-pointer gap-1"
                                                            onClick={() =>
                                                                handleRequestMovementFromList(
                                                                    product,
                                                                    'adjust',
                                                                )
                                                            }
                                                        >
                                                            <SlidersHorizontal className="size-3.5" />
                                                            <span>Adjust</span>
                                                        </Button>
                                                    </div>
                                                ) : (
                                                    <span className="text-[11px] text-muted-foreground">
                                                        —
                                                    </span>
                                                )}
                                            </td>
                                        </tr>
                                    );
                                })}
                            </tbody>
                        </table>
                    </div>
                )}
            </Card>

            <ProductDetailSheet
                productId={selectedProductId}
                open={detailOpen}
                onOpenChange={setDetailOpen}
                onRequestMovement={handleRequestMovementFromDetail}
            />

            <StockMovementSheet
                open={movementOpen}
                onOpenChange={handleMovementOpenChange}
                product={movementProduct}
                initialMode={movementMode}
            />
        </div>
    );
}

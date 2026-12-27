import { useQuery } from '@tanstack/react-query';
import {
    AlertCircle,
    Check,
    Copy,
    History,
    Loader2,
    PackagePlus,
    SlidersHorizontal,
} from 'lucide-react';
import { useState } from 'react';

import {
    getMovementTypeMeta,
    getStockBadgeMeta,
    getSyncStatusBadge,
} from '@/components/retail/stock-helpers';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import {
    Sheet,
    SheetContent,
    SheetDescription,
    SheetHeader,
    SheetTitle,
} from '@/components/ui/sheet';
import { formatPhpCentavos } from '@/lib/billing-math';
import { getProductDetail } from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import type { ProductRecord } from '@/types/folix';

type ProductDetailSheetProps = {
    productId: string | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onRequestMovement: (
        product: ProductRecord,
        mode: 'stock_in' | 'adjust',
    ) => void;
};

function formatDateTime(iso: string): string {
    const parsed = new Date(iso);
    if (Number.isNaN(parsed.getTime())) {
        return iso;
    }
    return parsed.toLocaleString(undefined, {
        month: 'short',
        day: 'numeric',
        hour: 'numeric',
        minute: '2-digit',
    });
}

export function ProductDetailSheet({
    productId,
    open,
    onOpenChange,
    onRequestMovement,
}: ProductDetailSheetProps) {
    const userProfile = useSyncStore((s) => s.userProfile);
    const isOwner = userProfile?.role === 'owner';
    const [copiedKey, setCopiedKey] = useState<string | null>(null);

    const detailQuery = useQuery({
        queryKey: ['product-detail', productId],
        queryFn: () => getProductDetail(productId!),
        enabled: open && Boolean(productId),
    });

    const product = detailQuery.data?.product ?? null;
    const movements = detailQuery.data?.movements ?? [];
    const stockMeta = product ? getStockBadgeMeta(product) : null;

    async function handleCopy(label: string, value: string) {
        try {
            await navigator.clipboard.writeText(value);
            setCopiedKey(label);
            toast.success(`${label} copied`, value);
            window.setTimeout(() => setCopiedKey(null), 1500);
        } catch {
            toast.error('Copy failed');
        }
    }

    const marginPercent = (() => {
        if (
            !isOwner ||
            !product ||
            product.costPriceCentavos === null ||
            product.sellingPriceCentavos <= 0
        ) {
            return null;
        }
        return (
            ((product.sellingPriceCentavos - product.costPriceCentavos) /
                product.sellingPriceCentavos) *
            100
        );
    })();

    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent side="right" className="sm:max-w-lg">
                <SheetHeader>
                    <div className="flex flex-wrap items-center gap-2">
                        <SheetTitle className="truncate">
                            {product?.name ?? 'Product Details'}
                        </SheetTitle>
                        {stockMeta && (
                            <Badge variant={stockMeta.variant}>
                                {stockMeta.label}
                            </Badge>
                        )}
                    </div>
                    <SheetDescription>
                        {product?.category
                            ? `${product.category} · Unit: ${product.unit}`
                            : product
                              ? `Unit: ${product.unit}`
                              : 'Offline product catalog & stock movement history.'}
                    </SheetDescription>
                </SheetHeader>

                <div className="min-h-0 flex-1 space-y-5 overflow-x-hidden overflow-y-auto px-5 py-4">
                    {detailQuery.isLoading ? (
                        <div className="flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground">
                            <Loader2 className="size-4 animate-spin text-primary" />
                            <span>Loading product...</span>
                        </div>
                    ) : detailQuery.isError || !product ? (
                        <div className="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-border py-10 text-center">
                            <AlertCircle className="size-6 text-destructive" />
                            <p className="text-sm font-medium text-foreground">
                                Could not load product
                            </p>
                            <p className="text-xs text-muted-foreground">
                                {detailQuery.error instanceof Error
                                    ? detailQuery.error.message
                                    : 'Product not found in local cache.'}
                            </p>
                        </div>
                    ) : (
                        <>
                            {/* Identifiers */}
                            {(product.sku || product.barcode) && (
                                <div className="flex flex-wrap gap-2">
                                    {product.sku && (
                                        <button
                                            type="button"
                                            onClick={() =>
                                                void handleCopy(
                                                    'SKU',
                                                    product.sku!,
                                                )
                                            }
                                            className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-border bg-muted/50 px-2.5 py-1 font-mono text-xs text-foreground transition-colors hover:bg-muted"
                                        >
                                            <span className="text-muted-foreground">
                                                SKU:
                                            </span>
                                            <span>{product.sku}</span>
                                            {copiedKey === 'SKU' ? (
                                                <Check className="size-3 text-primary" />
                                            ) : (
                                                <Copy className="size-3 text-muted-foreground" />
                                            )}
                                        </button>
                                    )}
                                    {product.barcode && (
                                        <button
                                            type="button"
                                            onClick={() =>
                                                void handleCopy(
                                                    'Barcode',
                                                    product.barcode!,
                                                )
                                            }
                                            className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-border bg-muted/50 px-2.5 py-1 font-mono text-xs text-foreground transition-colors hover:bg-muted"
                                        >
                                            <span className="text-muted-foreground">
                                                Barcode:
                                            </span>
                                            <span>{product.barcode}</span>
                                            {copiedKey === 'Barcode' ? (
                                                <Check className="size-3 text-primary" />
                                            ) : (
                                                <Copy className="size-3 text-muted-foreground" />
                                            )}
                                        </button>
                                    )}
                                </div>
                            )}

                            {/* Pricing & Stock */}
                            <div className="grid grid-cols-2 gap-3 rounded-xl border border-border bg-muted/25 p-3.5">
                                <div>
                                    <p className="text-[11px] font-medium text-muted-foreground">
                                        Selling Price
                                    </p>
                                    <p className="mt-0.5 text-lg font-semibold text-foreground tabular-nums">
                                        {formatPhpCentavos(
                                            product.sellingPriceCentavos,
                                        )}
                                    </p>
                                </div>
                                <div>
                                    <p className="text-[11px] font-medium text-muted-foreground">
                                        Stock on Hand
                                    </p>
                                    <p
                                        className={cn(
                                            'mt-0.5 text-lg font-semibold tabular-nums',
                                            !product.trackInventory
                                                ? 'text-muted-foreground'
                                                : product.stockOnHand <= 0
                                                  ? 'text-destructive'
                                                  : product.stockOnHand <=
                                                      product.lowStockThreshold
                                                    ? 'text-amber-600 dark:text-amber-400'
                                                    : 'text-foreground',
                                        )}
                                    >
                                        {product.trackInventory
                                            ? `${product.stockOnHand} ${product.unit}`
                                            : 'Untracked'}
                                    </p>
                                </div>

                                {isOwner &&
                                    product.costPriceCentavos !== null && (
                                        <>
                                            <div>
                                                <p className="text-[11px] font-medium text-muted-foreground">
                                                    Cost Price
                                                </p>
                                                <p className="mt-0.5 text-sm font-medium text-foreground tabular-nums">
                                                    {formatPhpCentavos(
                                                        product.costPriceCentavos,
                                                    )}
                                                </p>
                                            </div>
                                            <div>
                                                <p className="text-[11px] font-medium text-muted-foreground">
                                                    Est. Margin
                                                </p>
                                                <p className="mt-0.5 text-sm font-medium text-primary tabular-nums">
                                                    {marginPercent !== null
                                                        ? `${marginPercent.toFixed(1)}%`
                                                        : '—'}
                                                </p>
                                            </div>
                                        </>
                                    )}

                                {product.trackInventory && (
                                    <div className="col-span-2 border-t border-border/60 pt-2 text-[11px] text-muted-foreground">
                                        Low-stock alert threshold:{' '}
                                        <span className="font-semibold text-foreground tabular-nums">
                                            {product.lowStockThreshold}{' '}
                                            {product.unit}
                                        </span>
                                    </div>
                                )}
                            </div>

                            {product.notes && (
                                <div className="space-y-1">
                                    <p className="text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">
                                        Catalog Notes
                                    </p>
                                    <p className="rounded-lg border border-border/70 bg-background/60 p-3 text-xs leading-relaxed text-foreground">
                                        {product.notes}
                                    </p>
                                </div>
                            )}

                            {product.trackInventory && (
                                <div className="flex flex-wrap gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="flex-1 cursor-pointer gap-1.5"
                                        onClick={() =>
                                            onRequestMovement(
                                                product,
                                                'stock_in',
                                            )
                                        }
                                    >
                                        <PackagePlus className="size-4" />
                                        <span>Stock In</span>
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        className="flex-1 cursor-pointer gap-1.5"
                                        onClick={() =>
                                            onRequestMovement(product, 'adjust')
                                        }
                                    >
                                        <SlidersHorizontal className="size-4" />
                                        <span>Adjust / Damage</span>
                                    </Button>
                                </div>
                            )}

                            <Separator />

                            {/* Stock Movement History */}
                            <div className="space-y-2.5">
                                <div className="flex items-center justify-between gap-2">
                                    <h3 className="flex items-center gap-1.5 text-xs font-semibold tracking-wider text-muted-foreground uppercase">
                                        <History className="size-3.5" />
                                        <span>Local Movement History</span>
                                    </h3>
                                    <span className="text-[11px] text-muted-foreground tabular-nums">
                                        {movements.length} recorded
                                    </span>
                                </div>

                                {movements.length === 0 ? (
                                    <p className="rounded-xl border border-dashed border-border px-4 py-6 text-center text-xs text-muted-foreground">
                                        No stock movements cached on this device
                                        yet. Record a Stock In or Adjustment
                                        above.
                                    </p>
                                ) : (
                                    <div className="divide-y divide-dashed divide-border/80 rounded-xl border border-border">
                                        {movements.map((mov) => {
                                            const typeMeta =
                                                getMovementTypeMeta(
                                                    mov.movementType,
                                                );
                                            const syncMeta = getSyncStatusBadge(
                                                mov.syncStatus,
                                            );
                                            const isPositive =
                                                mov.quantityDelta > 0;

                                            return (
                                                <div
                                                    key={mov.id}
                                                    className="space-y-1.5 px-3.5 py-2.5 text-xs"
                                                >
                                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                                        <div className="flex flex-wrap items-center gap-1.5">
                                                            <Badge
                                                                variant={
                                                                    typeMeta.variant
                                                                }
                                                            >
                                                                {typeMeta.label}
                                                            </Badge>
                                                            <Badge
                                                                variant={
                                                                    syncMeta.variant
                                                                }
                                                                className="text-[10px]"
                                                            >
                                                                {syncMeta.label}
                                                            </Badge>
                                                        </div>
                                                        <span
                                                            className={cn(
                                                                'font-mono text-sm font-semibold tabular-nums',
                                                                isPositive
                                                                    ? 'text-emerald-600 dark:text-emerald-400'
                                                                    : 'text-rose-600 dark:text-rose-400',
                                                            )}
                                                        >
                                                            {isPositive
                                                                ? `+${mov.quantityDelta}`
                                                                : mov.quantityDelta}
                                                        </span>
                                                    </div>

                                                    <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted-foreground">
                                                        <span>
                                                            Balance:{' '}
                                                            <span className="font-semibold text-foreground tabular-nums">
                                                                {
                                                                    mov.balanceAfter
                                                                }
                                                            </span>
                                                            {mov.actorName
                                                                ? ` · ${mov.actorName}`
                                                                : ''}
                                                        </span>
                                                        <span>
                                                            {formatDateTime(
                                                                mov.occurredAt,
                                                            )}
                                                        </span>
                                                    </div>

                                                    {mov.notes && (
                                                        <p className="text-[11px] text-foreground/85">
                                                            {mov.notes}
                                                        </p>
                                                    )}
                                                </div>
                                            );
                                        })}
                                    </div>
                                )}
                            </div>
                        </>
                    )}
                </div>
            </SheetContent>
        </Sheet>
    );
}

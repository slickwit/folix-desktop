import { useQueryClient } from '@tanstack/react-query';
import {
    AlertTriangle,
    ArrowRight,
    Loader2,
    Minus,
    PackagePlus,
    Plus,
    SlidersHorizontal,
} from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';

import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
} from '@/components/ui/sheet';
import { Textarea } from '@/components/ui/textarea';
import { scheduleDebouncedSync } from '@/lib/sync-engine';
import { recordLocalInventoryMovement } from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import { useSyncStore } from '@/stores/sync-store';
import { toast } from '@/stores/toast-store';
import type { ProductRecord } from '@/types/folix';

type AdjustType = 'adjustment' | 'damage_shrinkage' | 'return_in';

type StockMovementSheetProps = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    product: ProductRecord | null;
    initialMode: 'stock_in' | 'adjust';
    onSaved?: () => void;
};

function parseMajorToCentavos(raw: string): number | null {
    const trimmed = raw.trim();
    if (!trimmed) {
        return null;
    }
    const parsed = Number.parseFloat(trimmed);
    if (!Number.isFinite(parsed) || parsed < 0) {
        return null;
    }
    return Math.round(parsed * 100);
}

export function StockMovementSheet({
    open,
    onOpenChange,
    product,
    initialMode,
    onSaved,
}: StockMovementSheetProps) {
    const queryClient = useQueryClient();
    const userProfile = useSyncStore((s) => s.userProfile);
    const isOwner = userProfile?.role === 'owner';

    const [mode, setMode] = useState<'stock_in' | 'adjust'>(initialMode);
    const [adjustType, setAdjustType] = useState<AdjustType>('adjustment');
    const [direction, setDirection] = useState<'add' | 'deduct'>('deduct');
    const [quantity, setQuantity] = useState('1');
    const [unitCostInput, setUnitCostInput] = useState('');
    const [notes, setNotes] = useState('');
    const [saving, setSaving] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        if (!open || !product) {
            return;
        }
        setMode(initialMode);
        setAdjustType('adjustment');
        setDirection('deduct');
        setQuantity('1');
        setUnitCostInput(
            product.costPriceCentavos !== null
                ? (product.costPriceCentavos / 100).toFixed(2)
                : '',
        );
        setNotes('');
        setError(null);
    }, [open, product, initialMode]);

    if (!product) {
        return null;
    }

    const parsedQty = Number.parseInt(quantity, 10);
    const validQty =
        Number.isFinite(parsedQty) && parsedQty > 0 ? parsedQty : 0;

    const effectiveType:
        'stock_in' | 'adjustment' | 'damage_shrinkage' | 'return_in' =
        mode === 'stock_in' ? 'stock_in' : adjustType;

    const quantityDelta = (() => {
        if (validQty === 0) {
            return 0;
        }
        if (effectiveType === 'stock_in' || effectiveType === 'return_in') {
            return validQty;
        }
        if (effectiveType === 'damage_shrinkage') {
            return -validQty;
        }
        return direction === 'add' ? validQty : -validQty;
    })();

    const projectedBalance = product.stockOnHand + quantityDelta;
    const wouldGoNegative =
        (effectiveType === 'adjustment' ||
            effectiveType === 'damage_shrinkage') &&
        projectedBalance < 0;
    const notesRequired =
        effectiveType === 'adjustment' || effectiveType === 'damage_shrinkage';

    async function handleSubmit(event: FormEvent) {
        event.preventDefault();
        if (!product) {
            return;
        }
        if (validQty < 1) {
            setError('Enter a valid quantity of at least 1.');
            return;
        }
        if (wouldGoNegative) {
            setError(
                `Cannot reduce stock below 0. Only ${product.stockOnHand} ${product.unit} on hand.`,
            );
            return;
        }
        if (notesRequired && !notes.trim()) {
            setError('Please enter a brief reason for this stock change.');
            return;
        }

        setSaving(true);
        setError(null);
        try {
            const unitCostCentavos =
                mode === 'stock_in' && isOwner
                    ? parseMajorToCentavos(unitCostInput)
                    : null;

            await recordLocalInventoryMovement({
                productId: product.id,
                movementType: effectiveType,
                quantityDelta,
                unitCostCentavos,
                notes: notes.trim() || null,
                actorName: userProfile?.name ?? null,
                userId: userProfile?.id ?? null,
            });

            await useSyncStore.getState().refreshBootstrap();
            await Promise.all([
                queryClient.invalidateQueries({ queryKey: ['products'] }),
                queryClient.invalidateQueries({
                    queryKey: ['inventory-summary'],
                }),
                queryClient.invalidateQueries({
                    queryKey: ['product-detail', product.id],
                }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);
            scheduleDebouncedSync(queryClient);

            toast.success(
                mode === 'stock_in' ? 'Stock In recorded' : 'Adjustment saved',
                `${product.name}: ${product.stockOnHand} → ${projectedBalance} ${product.unit} (queued for sync)`,
            );
            onOpenChange(false);
            onSaved?.();
        } catch (err) {
            setError(
                err instanceof Error
                    ? err.message
                    : 'Could not save stock movement.',
            );
        } finally {
            setSaving(false);
        }
    }

    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent side="right" className="sm:max-w-lg">
                <SheetHeader>
                    <SheetTitle className="truncate">
                        {mode === 'stock_in' ? 'Stock In' : 'Adjust / Damage'}
                    </SheetTitle>
                    <SheetDescription className="truncate">
                        {product.name} · Saved locally and queued for sync.
                    </SheetDescription>
                </SheetHeader>

                <form
                    onSubmit={(e) => void handleSubmit(e)}
                    noValidate
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                >
                    <div className="min-h-0 flex-1 space-y-4 overflow-x-hidden overflow-y-auto px-5 py-4">
                        <div
                            role="tablist"
                            aria-label="Movement mode"
                            className="grid grid-cols-2 gap-1 rounded-lg border border-border bg-muted/40 p-1"
                        >
                            <button
                                type="button"
                                role="tab"
                                aria-selected={mode === 'stock_in'}
                                onClick={() => {
                                    setMode('stock_in');
                                    setError(null);
                                }}
                                className={cn(
                                    'flex cursor-pointer items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors',
                                    mode === 'stock_in'
                                        ? 'bg-card text-foreground shadow-xs'
                                        : 'text-muted-foreground hover:text-foreground',
                                )}
                            >
                                <PackagePlus className="size-3.5" />
                                <span>Stock In</span>
                            </button>
                            <button
                                type="button"
                                role="tab"
                                aria-selected={mode === 'adjust'}
                                onClick={() => {
                                    setMode('adjust');
                                    setError(null);
                                }}
                                className={cn(
                                    'flex cursor-pointer items-center justify-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors',
                                    mode === 'adjust'
                                        ? 'bg-card text-foreground shadow-xs'
                                        : 'text-muted-foreground hover:text-foreground',
                                )}
                            >
                                <SlidersHorizontal className="size-3.5" />
                                <span>Adjust / Damage</span>
                            </button>
                        </div>

                        {mode === 'adjust' && (
                            <div className="space-y-3">
                                <div className="space-y-1.5">
                                    <Label htmlFor="adjust-type">
                                        Movement Type
                                    </Label>
                                    <select
                                        id="adjust-type"
                                        value={adjustType}
                                        onChange={(e) => {
                                            setAdjustType(
                                                e.target.value as AdjustType,
                                            );
                                            setError(null);
                                        }}
                                        className="flex h-9 w-full rounded-lg border border-input bg-card px-3 text-sm text-foreground outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
                                    >
                                        <option value="adjustment">
                                            Manual Adjustment (Stock Count)
                                        </option>
                                        <option value="damage_shrinkage">
                                            Damage / Shrinkage Write-Off
                                        </option>
                                        <option value="return_in">
                                            Customer Return (Add Back)
                                        </option>
                                    </select>
                                </div>

                                {adjustType === 'adjustment' && (
                                    <div className="grid grid-cols-2 gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant={
                                                direction === 'add'
                                                    ? 'default'
                                                    : 'outline'
                                            }
                                            className="cursor-pointer gap-1.5"
                                            onClick={() => setDirection('add')}
                                        >
                                            <Plus className="size-3.5" />
                                            <span>Add</span>
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant={
                                                direction === 'deduct'
                                                    ? 'destructive'
                                                    : 'outline'
                                            }
                                            className="cursor-pointer gap-1.5"
                                            onClick={() =>
                                                setDirection('deduct')
                                            }
                                        >
                                            <Minus className="size-3.5" />
                                            <span>Deduct</span>
                                        </Button>
                                    </div>
                                )}
                            </div>
                        )}

                        <div className="space-y-1.5">
                            <Label htmlFor="movement-qty">
                                Quantity ({product.unit})
                            </Label>
                            <Input
                                id="movement-qty"
                                type="number"
                                min="1"
                                step="1"
                                inputMode="numeric"
                                value={quantity}
                                onChange={(e) => {
                                    setQuantity(e.target.value);
                                    setError(null);
                                }}
                                className="tabular-nums"
                                required
                            />
                        </div>

                        {mode === 'stock_in' && isOwner && (
                            <div className="space-y-1.5">
                                <Label htmlFor="movement-cost">
                                    Unit Cost (₱, optional)
                                </Label>
                                <Input
                                    id="movement-cost"
                                    type="number"
                                    min="0"
                                    step="0.01"
                                    inputMode="decimal"
                                    value={unitCostInput}
                                    onChange={(e) =>
                                        setUnitCostInput(e.target.value)
                                    }
                                    placeholder="0.00"
                                    className="tabular-nums"
                                />
                            </div>
                        )}

                        {/* Live Projected Balance */}
                        <div className="flex items-center justify-between rounded-xl border border-border bg-muted/30 px-4 py-3 text-xs">
                            <span className="font-medium text-muted-foreground">
                                Projected Stock
                            </span>
                            <div className="flex items-center gap-2 font-mono text-sm font-semibold tabular-nums">
                                <span className="text-muted-foreground">
                                    {product.stockOnHand}
                                </span>
                                <ArrowRight className="size-3.5 text-muted-foreground" />
                                <span
                                    className={cn(
                                        wouldGoNegative
                                            ? 'text-destructive'
                                            : projectedBalance >
                                                product.stockOnHand
                                              ? 'text-emerald-600 dark:text-emerald-400'
                                              : 'text-foreground',
                                    )}
                                >
                                    {projectedBalance} {product.unit}
                                </span>
                            </div>
                        </div>

                        {wouldGoNegative && (
                            <p className="flex items-start gap-1.5 text-xs text-destructive">
                                <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                                <span>
                                    Cannot reduce stock below 0. Only{' '}
                                    {product.stockOnHand} {product.unit} on
                                    hand.
                                </span>
                            </p>
                        )}

                        <div className="space-y-1.5">
                            <Label htmlFor="movement-notes">
                                {notesRequired ? (
                                    <>
                                        Reason / Notes{' '}
                                        <span className="text-destructive">
                                            *
                                        </span>
                                    </>
                                ) : (
                                    'Notes (optional)'
                                )}
                            </Label>
                            <Textarea
                                id="movement-notes"
                                rows={3}
                                maxLength={500}
                                value={notes}
                                onChange={(e) => {
                                    setNotes(e.target.value);
                                    setError(null);
                                }}
                                required={notesRequired}
                                placeholder={
                                    mode === 'stock_in'
                                        ? 'e.g. Supplier delivery, DR #1042'
                                        : 'e.g. Physical count correction or damaged packaging'
                                }
                            />
                        </div>

                        {error && (
                            <div
                                role="alert"
                                className="flex items-start gap-2 rounded-lg border border-red-600/20 bg-status-danger px-3 py-2 text-xs text-status-danger-foreground dark:border-red-400/25"
                            >
                                <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                                <span>{error}</span>
                            </div>
                        )}
                    </div>

                    <SheetFooter>
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => onOpenChange(false)}
                            disabled={saving}
                        >
                            Cancel
                        </Button>
                        <Button
                            type="submit"
                            disabled={saving || validQty < 1 || wouldGoNegative}
                            className="cursor-pointer gap-1.5"
                        >
                            {saving && (
                                <Loader2 className="size-4 animate-spin" />
                            )}
                            <span>
                                {mode === 'stock_in'
                                    ? 'Record Stock In'
                                    : 'Save Adjustment'}
                            </span>
                        </Button>
                    </SheetFooter>
                </form>
            </SheetContent>
        </Sheet>
    );
}

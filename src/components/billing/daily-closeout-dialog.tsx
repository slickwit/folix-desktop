import { useQuery } from '@tanstack/react-query';
import { AlertTriangle, Calendar, Loader2, Printer } from 'lucide-react';
import { useState } from 'react';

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
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTerminology } from '@/hooks/use-workspace';
import { formatPhpCentavos } from '@/lib/billing-math';
import { formatCloseoutDiscountLabel } from '@/lib/receipt-builder';
import { getDailyCloseoutSummary, getDeviceSettings } from '@/lib/tauri-db';
import { printDailyCloseoutWithFallback } from '@/lib/thermal-printer';
import { useSyncStore } from '@/stores/sync-store';
import { DEFAULT_DEVICE_SETTINGS } from '@/types/folix';

function todayIsoLocal(): string {
    const now = new Date();
    const y = now.getFullYear();
    const m = String(now.getMonth() + 1).padStart(2, '0');
    const d = String(now.getDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

function formatMethodLabel(
    method: string,
    paymentMethods: Record<string, string>,
): string {
    return (
        paymentMethods[method] ??
        method.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
    );
}

type DailyCloseoutDialogProps = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
};

export function DailyCloseoutDialog({
    open,
    onOpenChange,
}: DailyCloseoutDialogProps) {
    const [dateIso, setDateIso] = useState(todayIsoLocal);
    const [printing, setPrinting] = useState(false);

    const { organization, paymentMethods, currency, enabledModules } =
        useTerminology();
    const { userProfile } = useSyncStore();
    const counterCheckoutActive = enabledModules.includes('counter_checkout');

    const settingsQuery = useQuery({
        queryKey: ['device-settings'],
        queryFn: getDeviceSettings,
        enabled: open,
    });
    const deviceSettings = settingsQuery.data ?? DEFAULT_DEVICE_SETTINGS;

    const closeoutQuery = useQuery({
        queryKey: ['daily-closeout', dateIso],
        queryFn: () => getDailyCloseoutSummary(dateIso),
        enabled: open && dateIso.length === 10,
    });

    const summary = closeoutQuery.data;
    const displayCurrency = summary?.currency || currency || 'PHP';
    const staffName = userProfile?.name ?? 'Front Desk';
    const showRetailBreakdown = Boolean(
        summary &&
        (counterCheckoutActive ||
            summary.completedSlipsCount > 0 ||
            summary.voidedSlipsCount > 0),
    );
    const hasUnsyncedWarning = Boolean(
        summary &&
        (summary.pendingPaymentCount > 0 ||
            summary.provisionalPaymentCount > 0 ||
            summary.pendingCounterSalesCount > 0),
    );

    async function handlePrintSummary() {
        if (!summary) {
            return;
        }
        setPrinting(true);
        try {
            await printDailyCloseoutWithFallback({
                input: {
                    summary,
                    organization,
                    staffName,
                    paymentMethods,
                    showRetailBreakdown,
                    generatedAt: new Date(),
                },
                settings: deviceSettings,
                onFallbackPrint: () => window.print(),
            });
        } finally {
            setPrinting(false);
        }
    }

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
                <DialogHeader className="no-print">
                    <DialogTitle>Daily Counter Closeout</DialogTitle>
                    <DialogDescription>
                        End-of-day collection &amp; billing X-Read computed from
                        local records — works offline.
                    </DialogDescription>
                </DialogHeader>

                <div className="no-print flex flex-wrap items-end justify-between gap-3">
                    <div className="space-y-1.5">
                        <Label
                            htmlFor="closeout-date"
                            className="flex items-center gap-1.5 text-xs"
                        >
                            <Calendar className="size-3.5 text-muted-foreground" />
                            Closeout Date
                        </Label>
                        <Input
                            id="closeout-date"
                            type="date"
                            value={dateIso}
                            onChange={(e) => setDateIso(e.target.value)}
                            className="h-9 w-44"
                        />
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => setDateIso(todayIsoLocal())}
                    >
                        Jump to Today
                    </Button>
                </div>

                {closeoutQuery.isLoading ? (
                    <div className="flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground">
                        <Loader2 className="size-4 animate-spin text-primary" />
                        Calculating closeout summary...
                    </div>
                ) : closeoutQuery.isError ? (
                    <div className="rounded-lg border border-red-600/20 bg-status-danger p-4 text-xs text-status-danger-foreground">
                        {closeoutQuery.error instanceof Error
                            ? closeoutQuery.error.message
                            : 'Failed to load daily closeout summary.'}
                    </div>
                ) : summary ? (
                    <div className="folix-print-receipt space-y-4 rounded-xl border border-slate-200 bg-white p-6 text-slate-900 shadow-xs">
                        <div className="flex flex-wrap items-start justify-between gap-4 border-b border-slate-200 pb-4">
                            <div className="space-y-0.5">
                                <h3 className="text-lg font-bold tracking-tight text-slate-900">
                                    {organization?.name ?? 'Folix'}
                                </h3>
                                {organization?.address && (
                                    <p className="text-xs text-slate-600">
                                        {organization.address}
                                    </p>
                                )}
                                <p className="text-xs text-slate-500">
                                    Prepared by: {staffName}
                                </p>
                            </div>
                            <div className="text-right">
                                <p className="text-[11px] font-semibold tracking-wider text-emerald-700 uppercase">
                                    Daily Counter Closeout (X-Read)
                                </p>
                                <p className="mt-0.5 font-mono text-sm font-bold text-slate-900">
                                    {summary.dateIso}
                                </p>
                                <p className="mt-0.5 text-[10px] text-slate-500">
                                    Generated {new Date().toLocaleString()}
                                </p>
                            </div>
                        </div>

                        {hasUnsyncedWarning && (
                            <div className="flex items-start gap-2 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2.5 text-xs text-amber-900">
                                <AlertTriangle className="mt-0.5 size-4 shrink-0 text-amber-700" />
                                <div>
                                    <p className="font-semibold">
                                        Includes unsynced offline payments
                                    </p>
                                    <p className="mt-0.5 text-[11px]">
                                        {summary.pendingPaymentCount} pending
                                        sync · {summary.provisionalPaymentCount}{' '}
                                        provisional receipt
                                        {summary.provisionalPaymentCount === 1
                                            ? ''
                                            : 's'}
                                        {summary.pendingCounterSalesCount > 0
                                            ? ` · ${summary.pendingCounterSalesCount} pending slip${summary.pendingCounterSalesCount === 1 ? '' : 's'}`
                                            : ''}
                                        . Sync when online to finalize official
                                        numbers.
                                    </p>
                                </div>
                            </div>
                        )}

                        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                            <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
                                <p className="text-[10px] font-medium tracking-wider text-slate-500 uppercase">
                                    Total Collected
                                </p>
                                <p className="mt-1 font-mono text-base font-bold text-emerald-700 tabular-nums">
                                    {formatPhpCentavos(
                                        summary.totalCollectedCentavos,
                                        displayCurrency,
                                    )}
                                </p>
                            </div>
                            <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
                                <p className="text-[10px] font-medium tracking-wider text-slate-500 uppercase">
                                    Payments
                                </p>
                                <p className="mt-1 font-mono text-base font-bold text-slate-900 tabular-nums">
                                    {summary.paymentCount}
                                </p>
                            </div>
                            <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
                                <p className="text-[10px] font-medium tracking-wider text-slate-500 uppercase">
                                    Net Billed
                                </p>
                                <p className="mt-1 font-mono text-base font-bold text-slate-900 tabular-nums">
                                    {formatPhpCentavos(
                                        summary.totalNetBilledCentavos,
                                        displayCurrency,
                                    )}
                                </p>
                            </div>
                            <div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
                                <p className="text-[10px] font-medium tracking-wider text-slate-500 uppercase">
                                    Discounts
                                </p>
                                <p className="mt-1 font-mono text-base font-bold text-slate-900 tabular-nums">
                                    {formatPhpCentavos(
                                        summary.totalDiscountCentavos,
                                        displayCurrency,
                                    )}
                                </p>
                            </div>
                        </div>

                        {showRetailBreakdown && (
                            <div className="grid grid-cols-3 gap-3 rounded-lg border border-emerald-200 bg-emerald-50/70 p-3">
                                <div>
                                    <p className="text-[10px] font-medium tracking-wider text-slate-600 uppercase">
                                        Service Revenue
                                    </p>
                                    <p className="mt-0.5 font-mono text-sm font-bold text-slate-900 tabular-nums">
                                        {formatPhpCentavos(
                                            summary.serviceRevenueCentavos,
                                            displayCurrency,
                                        )}
                                    </p>
                                </div>
                                <div>
                                    <p className="text-[10px] font-medium tracking-wider text-slate-600 uppercase">
                                        Retail Revenue
                                    </p>
                                    <p className="mt-0.5 font-mono text-sm font-bold text-emerald-700 tabular-nums">
                                        {formatPhpCentavos(
                                            summary.retailRevenueCentavos,
                                            displayCurrency,
                                        )}
                                    </p>
                                </div>
                                <div>
                                    <p className="text-[10px] font-medium tracking-wider text-slate-600 uppercase">
                                        Counter Slips
                                    </p>
                                    <p className="mt-0.5 font-mono text-sm font-bold text-slate-900 tabular-nums">
                                        {summary.completedSlipsCount} ok ·{' '}
                                        {summary.voidedSlipsCount} void
                                    </p>
                                </div>
                            </div>
                        )}

                        <div className="space-y-2">
                            <div className="flex items-center justify-between">
                                <h4 className="text-xs font-semibold tracking-wider text-slate-600 uppercase">
                                    Collections by Payment Method
                                </h4>
                                <div className="no-print flex items-center gap-1.5">
                                    <Badge variant="success">
                                        {summary.syncedPaymentCount} synced
                                    </Badge>
                                    {summary.pendingPaymentCount > 0 && (
                                        <Badge variant="warning">
                                            {summary.pendingPaymentCount}{' '}
                                            pending
                                        </Badge>
                                    )}
                                </div>
                            </div>
                            <div className="overflow-hidden rounded-lg border border-slate-200">
                                <table className="w-full text-xs">
                                    <thead className="bg-slate-50 text-left text-[11px] font-semibold text-slate-600">
                                        <tr>
                                            <th className="px-3 py-2">
                                                Method
                                            </th>
                                            <th className="px-3 py-2 text-right">
                                                Count
                                            </th>
                                            <th className="px-3 py-2 text-right">
                                                Total
                                            </th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-slate-200">
                                        {summary.byMethod.length === 0 ? (
                                            <tr>
                                                <td
                                                    colSpan={3}
                                                    className="px-3 py-4 text-center text-slate-500"
                                                >
                                                    No payments recorded for{' '}
                                                    {summary.dateIso}.
                                                </td>
                                            </tr>
                                        ) : (
                                            summary.byMethod.map((entry) => (
                                                <tr key={entry.method}>
                                                    <td className="px-3 py-2 font-medium text-slate-900">
                                                        {formatMethodLabel(
                                                            entry.method,
                                                            paymentMethods,
                                                        )}
                                                    </td>
                                                    <td className="px-3 py-2 text-right font-mono tabular-nums">
                                                        {entry.count}
                                                    </td>
                                                    <td className="px-3 py-2 text-right font-mono font-semibold tabular-nums">
                                                        {formatPhpCentavos(
                                                            entry.totalCentavos,
                                                            displayCurrency,
                                                        )}
                                                    </td>
                                                </tr>
                                            ))
                                        )}
                                    </tbody>
                                </table>
                            </div>
                        </div>

                        <div className="space-y-2 rounded-lg border border-slate-200 bg-slate-50 p-3 text-xs">
                            <h4 className="text-[11px] font-semibold tracking-wider text-slate-600 uppercase">
                                Billing &amp; Discount Summary (
                                {summary.serviceRecordCount}{' '}
                                {summary.serviceRecordCount === 1
                                    ? 'visit'
                                    : 'visits'}
                                )
                            </h4>
                            <div className="space-y-1 text-slate-700">
                                <div className="flex justify-between">
                                    <span>Gross Billed</span>
                                    <span className="font-mono tabular-nums">
                                        {formatPhpCentavos(
                                            summary.totalGrossCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                                {summary.totalVatExemptCentavos > 0 && (
                                    <div className="flex justify-between">
                                        <span>Less 12% VAT Exempt</span>
                                        <span className="font-mono tabular-nums">
                                            -
                                            {formatPhpCentavos(
                                                summary.totalVatExemptCentavos,
                                                displayCurrency,
                                            )}
                                        </span>
                                    </div>
                                )}
                                {summary.discountsByType.map((d) => (
                                    <div
                                        key={d.discountType}
                                        className="flex justify-between"
                                    >
                                        <span>
                                            {formatCloseoutDiscountLabel(
                                                d.discountType,
                                            )}{' '}
                                            ({d.count})
                                        </span>
                                        <span className="font-mono tabular-nums">
                                            -
                                            {formatPhpCentavos(
                                                d.totalCentavos,
                                                displayCurrency,
                                            )}
                                        </span>
                                    </div>
                                ))}
                                <div className="flex justify-between border-t border-slate-200 pt-1.5 font-semibold text-slate-900">
                                    <span>Net Billed</span>
                                    <span className="font-mono tabular-nums">
                                        {formatPhpCentavos(
                                            summary.totalNetBilledCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                            </div>
                        </div>

                        <p className="border-t border-slate-200 pt-3 text-[10px] leading-relaxed text-slate-500">
                            Internal counter X-Read summary generated from this
                            terminal. Not an official BIR Z-Read or tax filing
                            report.
                        </p>
                    </div>
                ) : null}

                <DialogFooter className="no-print">
                    <Button
                        type="button"
                        variant="outline"
                        onClick={() => onOpenChange(false)}
                    >
                        Close
                    </Button>
                    <Button
                        type="button"
                        disabled={!summary || printing}
                        onClick={() => void handlePrintSummary()}
                    >
                        <Printer className="size-4" />
                        {printing ? 'Printing...' : 'Print Daily Summary'}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

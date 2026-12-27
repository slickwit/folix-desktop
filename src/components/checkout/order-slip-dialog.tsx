import { Printer } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { useTerminology } from '@/hooks/use-workspace';
import {
    formatDiscountBadgeLabel,
    formatPhpCentavos,
} from '@/lib/billing-math';
import {
    buildCounterOrderSlipTape,
    formatSlipMethodLabel,
    ORDER_SLIP_EOPT_NOTICE,
    ORDER_SLIP_EOPT_SUB_NOTICE,
    ORDER_SLIP_TITLE,
} from '@/lib/receipt-builder';
import { cn } from '@/lib/utils';
import type { CounterSaleRecord, ThermalPaperWidth } from '@/types/folix';

type OrderSlipFormat = '58mm' | '80mm' | 'a5';

type OrderSlipDialogProps = {
    sale: CounterSaleRecord | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    defaultFormat?: OrderSlipFormat;
};

export function OrderSlipDialog({
    sale,
    open,
    onOpenChange,
    defaultFormat = '80mm',
}: OrderSlipDialogProps) {
    const { organization, paymentMethods, currency } = useTerminology();
    const [format, setFormat] = useState<OrderSlipFormat>(defaultFormat);

    if (!sale) {
        return null;
    }

    const displayCurrency = organization?.defaultCurrency || currency || 'PHP';
    const isProvisional = !sale.slipNumber?.trim();
    const isVoided = sale.status === 'voided';
    const slipNumber =
        sale.slipNumber?.trim() || sale.provisionalSlipNumber || 'PENDING';
    const isThermal = format === '58mm' || format === '80mm';
    const hasRetailDiscount =
        sale.retailDiscountCentavos > 0 || sale.retailVatExemptCentavos > 0;
    const discountLabel = formatDiscountBadgeLabel(
        sale.discountType,
        sale.discountValue,
        sale.retailDiscountCentavos,
        displayCurrency,
    );

    const thermalTape = isThermal
        ? buildCounterOrderSlipTape(
              sale,
              organization,
              format as ThermalPaperWidth,
              paymentMethods,
          )
        : '';

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
                <DialogHeader className="no-print">
                    <DialogTitle>Order / Acknowledgment Slip</DialogTitle>
                    <DialogDescription>
                        Light-mode printable slip preview for 58mm, 80mm, or A5.
                    </DialogDescription>
                </DialogHeader>

                <div className="no-print flex flex-wrap items-center justify-between gap-2">
                    <div className="inline-flex rounded-lg border border-border bg-muted/40 p-0.5">
                        {(['58mm', '80mm', 'a5'] as const).map((opt) => (
                            <button
                                key={opt}
                                type="button"
                                onClick={() => setFormat(opt)}
                                className={cn(
                                    'rounded-md px-3 py-1 text-xs font-medium uppercase transition-colors',
                                    format === opt
                                        ? 'bg-background text-foreground shadow-2xs'
                                        : 'text-muted-foreground hover:text-foreground',
                                )}
                            >
                                {opt}
                            </button>
                        ))}
                    </div>
                    <span className="font-mono text-xs text-muted-foreground">
                        {slipNumber}
                    </span>
                </div>

                {isThermal ? (
                    <div className="folix-print-receipt flex justify-center rounded-xl border border-slate-200 bg-slate-100 p-4">
                        <pre
                            className={cn(
                                'overflow-x-auto rounded-md border border-slate-300 bg-white px-4 py-4 font-mono leading-snug whitespace-pre text-slate-900 shadow-xs print:border-0 print:shadow-none',
                                format === '58mm' ? 'text-[11px]' : 'text-xs',
                            )}
                        >
                            {thermalTape}
                        </pre>
                    </div>
                ) : (
                    <div className="folix-print-receipt mx-auto w-full max-w-[560px] rounded-xl border border-slate-200 bg-white px-7 py-6 font-sans text-xs leading-relaxed text-slate-900 shadow-xs print:max-w-none print:border-0 print:shadow-none">
                        <div className="space-y-1 text-center">
                            <p className="text-lg font-bold tracking-tight text-slate-900">
                                {organization?.name ?? 'Folix'}
                            </p>
                            {organization?.slogan && (
                                <p className="text-[11px] text-slate-600">
                                    {organization.slogan}
                                </p>
                            )}
                            {organization?.address && (
                                <p className="text-[11px] text-slate-600">
                                    {organization.address}
                                </p>
                            )}
                            {(organization?.phone ||
                                organization?.contactEmail) && (
                                <p className="text-[11px] text-slate-600">
                                    {[
                                        organization?.phone,
                                        organization?.contactEmail,
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                </p>
                            )}
                            <p className="text-[10px] font-medium tracking-wider text-slate-500 uppercase">
                                {sale.taxStatusSnapshot === 'vat'
                                    ? 'VAT-Registered'
                                    : 'Non-VAT'}
                            </p>
                        </div>

                        <div className="my-3 border-y border-dashed border-slate-400 py-2 text-center">
                            <p className="text-xs font-bold tracking-wide text-slate-900 uppercase">
                                {ORDER_SLIP_TITLE}
                            </p>
                            {isProvisional && (
                                <p className="mt-1 inline-block rounded border border-amber-400 bg-amber-50 px-2 py-0.5 text-[10px] font-semibold text-amber-900">
                                    PROVISIONAL — OFFLINE (Sync to assign
                                    official slip #)
                                </p>
                            )}
                            {isVoided && (
                                <div className="mt-1.5 rounded border border-rose-600 bg-rose-50 px-2 py-1 text-[10px] font-bold tracking-wider text-rose-700 uppercase">
                                    VOIDED SLIP
                                    {sale.voidReason && (
                                        <span className="block font-normal tracking-normal text-rose-700/90 normal-case">
                                            Reason: {sale.voidReason}
                                        </span>
                                    )}
                                </div>
                            )}
                        </div>

                        <div className="space-y-0.5 text-[11px]">
                            <div className="flex justify-between gap-2">
                                <span className="text-slate-500">Slip #:</span>
                                <span className="font-mono font-semibold text-slate-900 tabular-nums">
                                    {slipNumber}
                                </span>
                            </div>
                            <div className="flex justify-between gap-2">
                                <span className="text-slate-500">Date:</span>
                                <span className="text-slate-800">
                                    {new Date(
                                        sale.completedAt,
                                    ).toLocaleString()}
                                </span>
                            </div>
                            {sale.cashierName && (
                                <div className="flex justify-between gap-2">
                                    <span className="text-slate-500">
                                        Cashier:
                                    </span>
                                    <span className="text-slate-800">
                                        {sale.cashierName}
                                    </span>
                                </div>
                            )}
                            <div className="flex justify-between gap-2">
                                <span className="text-slate-500">
                                    Customer:
                                </span>
                                <span className="font-medium text-slate-900">
                                    {sale.clientName ?? 'Walk-In Customer'}
                                </span>
                            </div>
                        </div>

                        <div className="my-3 border-t border-dashed border-slate-400 pt-2">
                            <div className="mb-1.5 flex justify-between text-[10px] font-semibold tracking-wider text-slate-500 uppercase">
                                <span>Item</span>
                                <span>Amount</span>
                            </div>
                            <div className="space-y-2">
                                {sale.items.map((item) => (
                                    <div key={item.id} className="space-y-0.5">
                                        <div className="flex items-start justify-between gap-2">
                                            <span className="font-medium text-slate-900">
                                                {item.description}
                                                {item.itemType ===
                                                    'service_record' && (
                                                    <span className="ml-1 text-[10px] font-normal text-slate-500">
                                                        (Visit)
                                                    </span>
                                                )}
                                            </span>
                                            <span className="shrink-0 font-mono font-medium text-slate-900 tabular-nums">
                                                {formatPhpCentavos(
                                                    item.lineTotalCentavos,
                                                    displayCurrency,
                                                )}
                                            </span>
                                        </div>
                                        <p className="text-[10px] text-slate-500 tabular-nums">
                                            {item.itemType === 'service_record'
                                                ? 'Pre-discounted balance settlement'
                                                : `${item.quantity} × ${formatPhpCentavos(item.unitPriceCentavos, displayCurrency)}${item.skuSnapshot ? ` · ${item.skuSnapshot}` : ''}`}
                                        </p>
                                    </div>
                                ))}
                            </div>
                        </div>

                        <div className="space-y-1 border-t border-dashed border-slate-400 pt-2 text-[11px] tabular-nums">
                            {sale.retailGrossCentavos > 0 && (
                                <div className="flex justify-between">
                                    <span className="text-slate-600">
                                        Retail Subtotal
                                    </span>
                                    <span className="font-mono">
                                        {formatPhpCentavos(
                                            sale.retailGrossCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                            )}
                            {sale.retailVatExemptCentavos > 0 && (
                                <div className="flex justify-between">
                                    <span className="text-slate-600">
                                        Less: 12% VAT
                                    </span>
                                    <span className="font-mono">
                                        -
                                        {formatPhpCentavos(
                                            sale.retailVatExemptCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                            )}
                            {sale.retailDiscountCentavos > 0 && (
                                <div className="flex justify-between">
                                    <span className="text-slate-600">
                                        Less: {discountLabel ?? 'Discount'}
                                    </span>
                                    <span className="font-mono">
                                        -
                                        {formatPhpCentavos(
                                            sale.retailDiscountCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                            )}
                            {hasRetailDiscount && sale.oscaPwdId && (
                                <div className="flex justify-between text-[10px] text-slate-600">
                                    <span>OSCA / PWD ID</span>
                                    <span className="font-mono font-semibold text-slate-800">
                                        {sale.oscaPwdId}
                                    </span>
                                </div>
                            )}
                            {sale.serviceSettlementCentavos > 0 && (
                                <div className="flex justify-between">
                                    <span className="text-slate-600">
                                        Service Visits Settled
                                    </span>
                                    <span className="font-mono">
                                        {formatPhpCentavos(
                                            sale.serviceSettlementCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                            )}
                            <div className="flex justify-between border-t border-slate-900 pt-1.5 text-sm font-bold text-slate-900">
                                <span>GRAND TOTAL</span>
                                <span className="font-mono">
                                    {formatPhpCentavos(
                                        sale.grandTotalCentavos,
                                        displayCurrency,
                                    )}
                                </span>
                            </div>
                        </div>

                        <div className="mt-3 space-y-1 border-t border-dashed border-slate-400 pt-2 text-[11px] tabular-nums">
                            <p className="text-[10px] font-semibold tracking-wider text-slate-500 uppercase">
                                Payments
                            </p>
                            {sale.payments.map((pay) => (
                                <div key={pay.id} className="space-y-0.5">
                                    <div className="flex justify-between">
                                        <span className="text-slate-700">
                                            {formatSlipMethodLabel(
                                                pay.method,
                                                paymentMethods,
                                            )}
                                            {pay.referenceNo
                                                ? ` (${pay.referenceNo})`
                                                : ''}
                                        </span>
                                        <span className="font-mono font-medium text-slate-900">
                                            {formatPhpCentavos(
                                                pay.amountCentavos,
                                                displayCurrency,
                                            )}
                                        </span>
                                    </div>
                                    {pay.method === 'cash' &&
                                        pay.tenderedCentavos !== null &&
                                        pay.tenderedCentavos >
                                            pay.amountCentavos && (
                                            <p className="flex justify-between text-[10px] text-slate-500">
                                                <span>
                                                    Tendered:{' '}
                                                    {formatPhpCentavos(
                                                        pay.tenderedCentavos,
                                                        displayCurrency,
                                                    )}
                                                </span>
                                                <span>
                                                    Change:{' '}
                                                    {formatPhpCentavos(
                                                        pay.changeCentavos,
                                                        displayCurrency,
                                                    )}
                                                </span>
                                            </p>
                                        )}
                                </div>
                            ))}
                            {sale.changeCentavos > 0 && (
                                <div className="flex justify-between pt-1 font-semibold text-slate-900">
                                    <span>Total Change</span>
                                    <span className="font-mono">
                                        {formatPhpCentavos(
                                            sale.changeCentavos,
                                            displayCurrency,
                                        )}
                                    </span>
                                </div>
                            )}
                        </div>

                        {sale.notes && (
                            <div className="mt-3 border-t border-dashed border-slate-300 pt-2 text-[10px] text-slate-600">
                                <span className="font-semibold text-slate-700">
                                    Notes:
                                </span>{' '}
                                {sale.notes}
                            </div>
                        )}

                        <div className="mt-4 border-t border-slate-900 pt-2.5 text-center">
                            <p className="text-[10px] font-bold tracking-wide text-slate-900 uppercase">
                                {ORDER_SLIP_EOPT_NOTICE}
                            </p>
                            <p className="mt-1 text-[9px] leading-snug text-slate-600">
                                {ORDER_SLIP_EOPT_SUB_NOTICE}
                            </p>
                        </div>
                    </div>
                )}

                <DialogFooter className="no-print">
                    <Button
                        type="button"
                        variant="outline"
                        onClick={() => onOpenChange(false)}
                    >
                        Close
                    </Button>
                    <Button type="button" onClick={() => window.print()}>
                        <Printer className="size-4" />
                        Print Slip
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

import { Printer } from 'lucide-react';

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
import type { PaymentRow } from '@/types/folix';

const BIR_EOPT_NOTICE =
    'Acknowledgment Receipt — Supplementary proof of payment only. Not an Official BIR Sales/Service Invoice and not valid for claiming input tax.';

type PaymentReceiptDialogProps = {
    payment: PaymentRow | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
};

export function PaymentReceiptDialog({
    payment,
    open,
    onOpenChange,
}: PaymentReceiptDialogProps) {
    const { organization, paymentMethods, isVatRegistered, currency } =
        useTerminology();

    if (!payment) {
        return null;
    }

    const isProvisional = !payment.officialReceiptNo;
    const receiptNo =
        payment.officialReceiptNo ?? payment.provisionalReceiptNo ?? 'PENDING';
    const methodLabel =
        paymentMethods[payment.method] ??
        payment.method
            .replace(/_/g, ' ')
            .replace(/\b\w/g, (c) => c.toUpperCase());
    const hasDiscountBreakdown =
        (payment.discountAmountCentavos ?? 0) > 0 ||
        (payment.vatExemptCentavos ?? 0) > 0;
    const discountLabel = formatDiscountBadgeLabel(
        payment.discountType,
        payment.discountType === 'senior_citizen' ||
            payment.discountType === 'pwd'
            ? 20
            : null,
        payment.discountAmountCentavos ?? 0,
        payment.currency || currency,
    );

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-lg">
                <DialogHeader className="no-print">
                    <DialogTitle>Payment Acknowledgment Receipt</DialogTitle>
                    <DialogDescription>
                        Light-mode printable receipt preview.
                    </DialogDescription>
                </DialogHeader>

                <div className="folix-print-receipt rounded-xl border border-slate-200 bg-white p-6 text-slate-900 shadow-xs">
                    <div className="flex items-start justify-between gap-4 border-b border-slate-200 pb-4">
                        <div className="space-y-0.5">
                            <h3 className="text-lg font-bold tracking-tight text-slate-900">
                                {organization?.name ?? 'Folix'}
                            </h3>
                            {organization?.slogan && (
                                <p className="text-xs text-slate-500">
                                    {organization.slogan}
                                </p>
                            )}
                            {organization?.address && (
                                <p className="text-xs text-slate-600">
                                    {organization.address}
                                </p>
                            )}
                            {(organization?.phone ||
                                organization?.contactEmail) && (
                                <p className="text-xs text-slate-600">
                                    {[
                                        organization?.phone,
                                        organization?.contactEmail,
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                </p>
                            )}
                        </div>
                        <div className="text-right">
                            <p className="text-[11px] font-semibold tracking-wider text-emerald-700 uppercase">
                                {isProvisional
                                    ? 'Provisional Receipt'
                                    : 'Acknowledgment Receipt'}
                            </p>
                            <p className="mt-0.5 font-mono text-sm font-bold text-slate-900">
                                {receiptNo}
                            </p>
                            <p className="mt-1 text-[10px] font-medium text-slate-500 uppercase">
                                {isVatRegistered
                                    ? 'VAT-Registered (12%)'
                                    : 'Non-VAT'}
                            </p>
                        </div>
                    </div>

                    {isProvisional && (
                        <div className="mt-4 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900">
                            Provisional offline receipt — official number
                            assigned upon sync.
                        </div>
                    )}

                    <div className="mt-4 grid grid-cols-2 gap-3 text-xs">
                        <div>
                            <p className="text-slate-500">Received From</p>
                            <p className="font-semibold text-slate-900">
                                {payment.clientName}
                            </p>
                        </div>
                        <div className="text-right">
                            <p className="text-slate-500">Date Paid</p>
                            <p className="font-medium text-slate-900">
                                {new Date(payment.paidAt).toLocaleString()}
                            </p>
                        </div>
                        <div>
                            <p className="text-slate-500">Payment Method</p>
                            <p className="font-medium text-slate-900">
                                {methodLabel}
                                {payment.providerReference
                                    ? ` (${payment.providerReference})`
                                    : ''}
                            </p>
                        </div>
                        {payment.payerType === 'third_party' &&
                            payment.payerName && (
                                <div className="text-right">
                                    <p className="text-slate-500">
                                        Third-Party Payer
                                    </p>
                                    <p className="font-medium text-slate-900">
                                        {payment.payerName}
                                    </p>
                                </div>
                            )}
                    </div>

                    {payment.serviceName && (
                        <div className="mt-4 rounded-lg border border-slate-200 bg-slate-50 p-3 text-xs">
                            <div className="flex items-center justify-between font-semibold text-slate-900">
                                <span>For: {payment.serviceName}</span>
                                {payment.netPayableCentavos !== null && (
                                    <span className="font-mono tabular-nums">
                                        {formatPhpCentavos(
                                            payment.netPayableCentavos,
                                            payment.currency || currency,
                                        )}
                                    </span>
                                )}
                            </div>

                            {hasDiscountBreakdown && (
                                <div className="mt-2 space-y-1 border-t border-slate-200 pt-2 text-[11px] text-slate-700">
                                    {payment.grossFeeCentavos !== null && (
                                        <div className="flex justify-between">
                                            <span>Gross Fee</span>
                                            <span className="font-mono tabular-nums">
                                                {formatPhpCentavos(
                                                    payment.grossFeeCentavos,
                                                    payment.currency ||
                                                        currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                    {payment.isVatExemptApplied &&
                                        (payment.vatExemptCentavos ?? 0) >
                                            0 && (
                                            <div className="flex justify-between">
                                                <span>Less 12% VAT Exempt</span>
                                                <span className="font-mono tabular-nums">
                                                    -
                                                    {formatPhpCentavos(
                                                        payment.vatExemptCentavos ??
                                                            0,
                                                        payment.currency ||
                                                            currency,
                                                    )}
                                                </span>
                                            </div>
                                        )}
                                    {(payment.discountAmountCentavos ?? 0) >
                                        0 && (
                                        <div className="flex justify-between">
                                            <span>
                                                Less Discount
                                                {discountLabel
                                                    ? ` (${discountLabel})`
                                                    : ''}
                                                {payment.oscaPwdId
                                                    ? ` — ID: ${payment.oscaPwdId}`
                                                    : ''}
                                            </span>
                                            <span className="font-mono tabular-nums">
                                                -
                                                {formatPhpCentavos(
                                                    payment.discountAmountCentavos ??
                                                        0,
                                                    payment.currency ||
                                                        currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                    {payment.netPayableCentavos !== null && (
                                        <div className="flex justify-between border-t border-slate-200 pt-1 font-semibold text-slate-900">
                                            <span>Net Payable</span>
                                            <span className="font-mono tabular-nums">
                                                {formatPhpCentavos(
                                                    payment.netPayableCentavos,
                                                    payment.currency ||
                                                        currency,
                                                )}
                                            </span>
                                        </div>
                                    )}
                                </div>
                            )}
                        </div>
                    )}

                    <div className="mt-4 flex items-center justify-between border-t border-b border-slate-200 py-3">
                        <span className="text-sm font-semibold text-slate-700">
                            Amount Paid
                        </span>
                        <span className="font-mono text-xl font-bold text-emerald-700 tabular-nums">
                            {formatPhpCentavos(
                                payment.amountCentavos,
                                payment.currency || currency,
                            )}
                        </span>
                    </div>

                    {payment.remainingBalanceCentavos !== null &&
                        (payment.netPayableCentavos ?? 0) > 0 && (
                            <div className="mt-2 flex items-center justify-between text-xs text-slate-600">
                                <span>Remaining Balance</span>
                                <span className="font-mono font-semibold text-slate-900 tabular-nums">
                                    {formatPhpCentavos(
                                        payment.remainingBalanceCentavos,
                                        payment.currency || currency,
                                    )}
                                </span>
                            </div>
                        )}

                    <p className="mt-5 border-t border-slate-200 pt-3 text-[10px] leading-relaxed text-slate-500">
                        {BIR_EOPT_NOTICE}
                    </p>
                </div>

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
                        Print Receipt
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

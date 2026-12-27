import {
    ENCODE,
    type PaperSize,
    type PrintJobRequest,
    type PrintSections,
} from 'tauri-plugin-thermal-printer';

import { formatDiscountBadgeLabel } from '@/lib/billing-math';
import type {
    CounterSaleRecord,
    DailyCloseoutSummary,
    DeviceSettings,
    OrganizationRecord,
    PaymentRow,
    ThermalPaperWidth,
} from '@/types/folix';

export const BIR_EOPT_NOTICE_ASCII =
    'Acknowledgment Receipt - Supplementary proof of payment only. Not an Official BIR Sales/Service Invoice and not valid for claiming input tax.';

export const ORDER_SLIP_TITLE = 'ORDER / ACKNOWLEDGMENT SLIP';
export const ORDER_SLIP_EOPT_NOTICE =
    'THIS DOCUMENT IS NOT VALID FOR CLAIM OF INPUT TAX.';
export const ORDER_SLIP_EOPT_SUB_NOTICE =
    'Supplementary order / acknowledgment slip only. Not an official BIR Sales or Service Invoice.';

export type ReceiptLineItem = {
    label: string;
    quantity: number;
    amountCentavos: number;
};

/**
 * Decoupled generic POS-ready receipt model so future retail/product sales
 * plug into the same ESC/POS thermal and plain-text rendering pipeline.
 */
export type ReceiptDocument = {
    business: {
        name: string;
        slogan?: string | null;
        address?: string | null;
        phone?: string | null;
        email?: string | null;
        taxStatusLabel: string;
    };
    receiptNumber: string;
    isProvisional: boolean;
    paidAtLabel: string;
    clientName: string;
    providerName?: string | null;
    currency: string;
    items: ReceiptLineItem[];
    grossCentavos: number;
    vatExemptCentavos: number;
    discountLabel?: string | null;
    discountCentavos: number;
    oscaPwdId?: string | null;
    netPayableCentavos: number;
    amountPaidCentavos: number;
    remainingBalanceCentavos: number | null;
    paymentMethod: string;
    payerName?: string | null;
    referenceNo?: string | null;
    birNotice: string;
    footer: string;
};

/**
 * Pure-ASCII currency formatter for thermal printers so budget hardware never
 * emits garbled glyphs for the Unicode Peso sign (`₱`).
 */
export function formatAsciiCurrency(
    centavos: number,
    currency = 'PHP',
): string {
    const negative = centavos < 0;
    const major = Math.abs(centavos) / 100;
    const formatted = major.toLocaleString('en-US', {
        minimumFractionDigits: 2,
        maximumFractionDigits: 2,
    });
    const code = (currency || 'PHP').replace(/[^\x20-\x7E]/g, '').toUpperCase();
    return `${negative ? '-' : ''}${code} ${formatted}`;
}

function toAscii(text: string): string {
    return text
        .replace(/₱/g, 'PHP ')
        .replace(/[—–]/g, '-')
        .replace(/[•·]/g, '-')
        .replace(/[“”]/g, '"')
        .replace(/[‘’]/g, "'")
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '')
        .replace(/[^\x20-\x7E]/g, '');
}

export function paperColumns(width: ThermalPaperWidth): number {
    return width === '58mm' ? 32 : 48;
}

export function wrapReceiptText(text: string, width: number): string[] {
    const clean = toAscii(text).trim();
    if (!clean) {
        return [''];
    }

    const lines: string[] = [];
    for (const rawLine of clean.split('\n')) {
        const trimmed = rawLine.trim();
        if (!trimmed) {
            lines.push('');
            continue;
        }
        let current = '';
        for (const word of trimmed.split(/\s+/)) {
            if (word.length > width) {
                if (current) {
                    lines.push(current);
                    current = '';
                }
                for (let i = 0; i < word.length; i += width) {
                    const chunk = word.slice(i, i + width);
                    if (chunk.length === width) {
                        lines.push(chunk);
                    } else {
                        current = chunk;
                    }
                }
                continue;
            }
            if (!current) {
                current = word;
            } else if (current.length + 1 + word.length <= width) {
                current = `${current} ${word}`;
            } else {
                lines.push(current);
                current = word;
            }
        }
        if (current) {
            lines.push(current);
        }
    }

    return lines;
}

export function centerLine(text: string, width: number): string {
    const clean = toAscii(text).trim().slice(0, width);
    const pad = Math.max(0, Math.floor((width - clean.length) / 2));
    return `${' '.repeat(pad)}${clean}`;
}

export function twoColLine(left: string, right: string, width: number): string {
    const l = toAscii(left);
    const r = toAscii(right);
    if (r.length >= width) {
        return r.slice(0, width);
    }
    const maxLeft = Math.max(0, width - r.length - 1);
    const leftTrimmed = l.length > maxLeft ? l.slice(0, maxLeft) : l;
    const spaces = Math.max(1, width - leftTrimmed.length - r.length);
    return `${leftTrimmed}${' '.repeat(spaces)}${r}`;
}

export function buildReceiptFromPayment(
    payment: PaymentRow,
    organization: OrganizationRecord | null,
    paymentMethods: Record<string, string>,
): ReceiptDocument {
    const currency = payment.currency || organization?.defaultCurrency || 'PHP';
    const isProvisional = !payment.officialReceiptNo;
    const methodLabel =
        paymentMethods[payment.method] ??
        payment.method
            .replace(/_/g, ' ')
            .replace(/\b\w/g, (c) => c.toUpperCase());

    const discountLabelRaw = formatDiscountBadgeLabel(
        payment.discountType,
        payment.discountType === 'senior_citizen' ||
            payment.discountType === 'pwd'
            ? 20
            : null,
        payment.discountAmountCentavos ?? 0,
        currency,
    );

    const netCentavos = payment.netPayableCentavos ?? payment.amountCentavos;
    const grossCentavos = payment.grossFeeCentavos ?? netCentavos;

    return {
        business: {
            name: organization?.name ?? 'Folix',
            slogan: organization?.slogan,
            address: organization?.address,
            phone: organization?.phone,
            email: organization?.contactEmail,
            taxStatusLabel:
                organization?.taxStatus === 'vat_registered'
                    ? 'VAT-Registered (12%)'
                    : 'Non-VAT',
        },
        receiptNumber:
            payment.officialReceiptNo ??
            payment.provisionalReceiptNo ??
            'PENDING',
        isProvisional,
        paidAtLabel: new Date(payment.paidAt).toLocaleString('en-PH', {
            year: 'numeric',
            month: 'short',
            day: '2-digit',
            hour: '2-digit',
            minute: '2-digit',
        }),
        clientName: payment.clientName,
        currency,
        items: payment.serviceName
            ? [
                  {
                      label: payment.serviceName,
                      quantity: 1,
                      amountCentavos: grossCentavos,
                  },
              ]
            : [
                  {
                      label: 'Payment',
                      quantity: 1,
                      amountCentavos: payment.amountCentavos,
                  },
              ],
        grossCentavos,
        vatExemptCentavos: payment.isVatExemptApplied
            ? (payment.vatExemptCentavos ?? 0)
            : 0,
        discountLabel: discountLabelRaw ? toAscii(discountLabelRaw) : null,
        discountCentavos: payment.discountAmountCentavos ?? 0,
        oscaPwdId: payment.oscaPwdId,
        netPayableCentavos: netCentavos,
        amountPaidCentavos: payment.amountCentavos,
        remainingBalanceCentavos: payment.remainingBalanceCentavos,
        paymentMethod: methodLabel,
        payerName:
            payment.payerType === 'third_party' ? payment.payerName : null,
        referenceNo: payment.providerReference,
        birNotice: BIR_EOPT_NOTICE_ASCII,
        footer: 'Thank you for visiting!',
    };
}

export const SAMPLE_RECEIPT_DOCUMENT: ReceiptDocument = {
    business: {
        name: 'Smile Craft Clinic',
        slogan: 'Gentle Care Every Visit',
        address: '123 Ayala Ave, Makati City',
        phone: '0917-555-0100',
        taxStatusLabel: 'VAT-Registered (12%)',
    },
    receiptNumber: 'AR-20261227-SAMPLE',
    isProvisional: false,
    paidAtLabel: 'Dec 27, 2026, 09:30 AM',
    clientName: 'Lola Nena Reyes',
    providerName: 'Dr. Santos',
    currency: 'PHP',
    items: [
        {
            label: 'Tooth Extraction & Care',
            quantity: 1,
            amountCentavos: 112000,
        },
    ],
    grossCentavos: 112000,
    vatExemptCentavos: 12000,
    discountLabel: 'SC 20%',
    discountCentavos: 20000,
    oscaPwdId: 'OSCA-99887',
    netPayableCentavos: 80000,
    amountPaidCentavos: 80000,
    remainingBalanceCentavos: 0,
    paymentMethod: 'Cash',
    birNotice: BIR_EOPT_NOTICE_ASCII,
    footer: 'Thank you for visiting!',
};

/**
 * Deterministic column-wrapped plain-text receipt tape for 58mm (32 cols)
 * and 80mm (48 cols) thermal printers and live in-app preview.
 */
export function formatReceiptPaperTape(
    doc: ReceiptDocument,
    width: ThermalPaperWidth,
): string {
    const cols = paperColumns(width);
    const divider = '-'.repeat(cols);
    const lines: string[] = [];

    for (const line of wrapReceiptText(doc.business.name, cols)) {
        lines.push(centerLine(line, cols));
    }
    if (doc.business.slogan) {
        for (const line of wrapReceiptText(doc.business.slogan, cols)) {
            lines.push(centerLine(line, cols));
        }
    }
    if (doc.business.address) {
        for (const line of wrapReceiptText(doc.business.address, cols)) {
            lines.push(centerLine(line, cols));
        }
    }
    if (doc.business.phone) {
        lines.push(centerLine(doc.business.phone, cols));
    }
    lines.push(centerLine(doc.business.taxStatusLabel, cols));
    lines.push(divider);

    lines.push(
        centerLine(
            doc.isProvisional
                ? 'PROVISIONAL RECEIPT'
                : 'ACKNOWLEDGMENT RECEIPT',
            cols,
        ),
    );
    lines.push(twoColLine('Receipt #', doc.receiptNumber, cols));
    lines.push(twoColLine('Date', doc.paidAtLabel, cols));
    lines.push(twoColLine('Client', doc.clientName, cols));
    if (doc.providerName) {
        lines.push(twoColLine('Provider', doc.providerName, cols));
    }
    lines.push(divider);

    for (const item of doc.items) {
        const qtyPrefix = item.quantity > 1 ? `${item.quantity}x ` : '';
        const amountStr = formatAsciiCurrency(
            item.amountCentavos,
            doc.currency,
        );
        lines.push(twoColLine(`${qtyPrefix}${item.label}`, amountStr, cols));
    }
    lines.push(divider);

    if (doc.vatExemptCentavos > 0 || doc.discountCentavos > 0) {
        lines.push(
            twoColLine(
                'Gross',
                formatAsciiCurrency(doc.grossCentavos, doc.currency),
                cols,
            ),
        );
        if (doc.vatExemptCentavos > 0) {
            lines.push(
                twoColLine(
                    'Less 12% VAT Ex',
                    `-${formatAsciiCurrency(doc.vatExemptCentavos, doc.currency)}`,
                    cols,
                ),
            );
        }
        if (doc.discountCentavos > 0) {
            const label = doc.discountLabel
                ? `Less ${doc.discountLabel}`
                : 'Less Discount';
            lines.push(
                twoColLine(
                    label,
                    `-${formatAsciiCurrency(doc.discountCentavos, doc.currency)}`,
                    cols,
                ),
            );
        }
        if (doc.oscaPwdId) {
            lines.push(twoColLine('OSCA/PWD ID', doc.oscaPwdId, cols));
        }
        lines.push(
            twoColLine(
                'Net Payable',
                formatAsciiCurrency(doc.netPayableCentavos, doc.currency),
                cols,
            ),
        );
        lines.push(divider);
    }

    lines.push(
        twoColLine(
            'AMOUNT PAID',
            formatAsciiCurrency(doc.amountPaidCentavos, doc.currency),
            cols,
        ),
    );
    lines.push(twoColLine('Method', doc.paymentMethod, cols));
    if (doc.payerName) {
        lines.push(twoColLine('Payer', doc.payerName, cols));
    }
    if (doc.referenceNo) {
        lines.push(twoColLine('Ref #', doc.referenceNo, cols));
    }
    if (doc.remainingBalanceCentavos !== null && doc.netPayableCentavos > 0) {
        lines.push(
            twoColLine(
                'Balance Due',
                formatAsciiCurrency(doc.remainingBalanceCentavos, doc.currency),
                cols,
            ),
        );
    }

    if (doc.isProvisional) {
        lines.push(divider);
        for (const line of wrapReceiptText(
            'Offline provisional receipt. Official number assigned upon sync.',
            cols,
        )) {
            lines.push(centerLine(line, cols));
        }
    }

    lines.push(divider);
    for (const line of wrapReceiptText(doc.birNotice, cols)) {
        lines.push(centerLine(line, cols));
    }
    lines.push('');
    lines.push(centerLine(doc.footer, cols));

    return lines.join('\n');
}

export function buildRawTapeThermalPrintJob(
    tape: string,
    target: string,
    settings: DeviceSettings,
    openCashDrawer: boolean,
): PrintJobRequest {
    const paperSize: PaperSize =
        settings.paperWidth === '58mm' ? 'Mm58' : 'Mm80';

    const sections: PrintSections[] = [
        {
            Text: {
                text: tape,
                styles: { align: 'left', font: 'A', size: 'normal' },
            },
        },
        { Feed: { feed_type: 'lines', value: 3 } },
    ];

    if (settings.beepOnPrint) {
        sections.push({ Beep: { times: 1, duration: 50 } });
    }

    if (openCashDrawer && settings.openCashDrawerOnCash) {
        sections.push({ Drawer: { pin: 2, pulse_time: 100 } });
    }

    if (settings.autoCut) {
        sections.push({ Cut: { mode: 'partial', feed: 1 } });
    }

    return {
        printer: target,
        paper_size: paperSize,
        options: {
            code_page: 0,
            encode: ENCODE.ACCENT_REMOVER,
        },
        sections,
    };
}

export function buildThermalPrintJob(
    doc: ReceiptDocument,
    target: string,
    settings: DeviceSettings,
    isCashPayment: boolean,
): PrintJobRequest {
    const tape = formatReceiptPaperTape(doc, settings.paperWidth);
    return buildRawTapeThermalPrintJob(tape, target, settings, isCashPayment);
}

export type DailyCloseoutReceiptInput = {
    summary: DailyCloseoutSummary;
    organization: OrganizationRecord | null;
    staffName: string;
    paymentMethods: Record<string, string>;
    showRetailBreakdown?: boolean;
    generatedAt?: Date;
};

const DISCOUNT_TYPE_LABELS: Record<string, string> = {
    senior_citizen: 'Senior Citizen (20%)',
    pwd: 'PWD (20%)',
    percentage: 'Percentage',
    fixed: 'Fixed',
};

export function formatCloseoutDiscountLabel(discountType: string): string {
    return (
        DISCOUNT_TYPE_LABELS[discountType] ??
        discountType.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
    );
}

/**
 * Formats an end-of-day counter closeout X-Read slip in pure ASCII constrained
 * to 58mm (32 cols) or 80mm (48 cols) thermal paper width.
 */
export function buildDailyCloseoutReceipt(
    input: DailyCloseoutReceiptInput,
    width: ThermalPaperWidth,
): string {
    const cols = paperColumns(width);
    const divider = '-'.repeat(cols);
    const { summary, organization, staffName, paymentMethods } = input;
    const generatedAt = input.generatedAt ?? new Date();
    const currency = summary.currency || organization?.defaultCurrency || 'PHP';
    const lines: string[] = [];

    for (const line of wrapReceiptText(organization?.name ?? 'Folix', cols)) {
        lines.push(centerLine(line, cols));
    }
    if (organization?.address) {
        for (const line of wrapReceiptText(organization.address, cols)) {
            lines.push(centerLine(line, cols));
        }
    }
    lines.push(divider);
    lines.push(centerLine('DAILY COUNTER CLOSEOUT', cols));
    lines.push(centerLine('(X-READ SUMMARY)', cols));
    lines.push(divider);

    lines.push(twoColLine('Date', summary.dateIso, cols));
    lines.push(twoColLine('Staff', staffName || 'Front Desk', cols));
    lines.push(
        twoColLine(
            'Generated',
            generatedAt.toLocaleTimeString('en-PH', {
                hour: '2-digit',
                minute: '2-digit',
            }),
            cols,
        ),
    );
    lines.push(divider);

    lines.push(
        twoColLine(
            'TOTAL COLLECTED',
            formatAsciiCurrency(summary.totalCollectedCentavos, currency),
            cols,
        ),
    );
    lines.push(twoColLine('Payments', String(summary.paymentCount), cols));
    if (
        input.showRetailBreakdown ||
        summary.completedSlipsCount > 0 ||
        summary.voidedSlipsCount > 0
    ) {
        lines.push(
            twoColLine(
                'Service Revenue',
                formatAsciiCurrency(summary.serviceRevenueCentavos, currency),
                cols,
            ),
        );
        lines.push(
            twoColLine(
                'Retail Revenue',
                formatAsciiCurrency(summary.retailRevenueCentavos, currency),
                cols,
            ),
        );
        lines.push(
            twoColLine(
                'Counter Slips',
                `${summary.completedSlipsCount} ok / ${summary.voidedSlipsCount} void`,
                cols,
            ),
        );
    }
    lines.push(divider);

    if (summary.byMethod.length === 0) {
        lines.push(centerLine('No payments collected', cols));
    } else {
        for (const entry of summary.byMethod) {
            const label =
                paymentMethods[entry.method] ??
                entry.method
                    .replace(/_/g, ' ')
                    .replace(/\b\w/g, (c) => c.toUpperCase());
            lines.push(
                twoColLine(
                    `${label} (${entry.count})`,
                    formatAsciiCurrency(entry.totalCentavos, currency),
                    cols,
                ),
            );
        }
    }

    lines.push(divider);
    lines.push(
        twoColLine('Visits Billed', String(summary.serviceRecordCount), cols),
    );
    lines.push(
        twoColLine(
            'Gross Billed',
            formatAsciiCurrency(summary.totalGrossCentavos, currency),
            cols,
        ),
    );
    if (summary.totalVatExemptCentavos > 0) {
        lines.push(
            twoColLine(
                'Less VAT Exempt',
                `-${formatAsciiCurrency(summary.totalVatExemptCentavos, currency)}`,
                cols,
            ),
        );
    }
    if (summary.discountsByType.length > 0) {
        for (const d of summary.discountsByType) {
            const dLabel =
                d.discountType === 'senior_citizen'
                    ? `SC 20% (${d.count})`
                    : d.discountType === 'pwd'
                      ? `PWD 20% (${d.count})`
                      : `${formatCloseoutDiscountLabel(d.discountType)} (${d.count})`;
            lines.push(
                twoColLine(
                    dLabel,
                    `-${formatAsciiCurrency(d.totalCentavos, currency)}`,
                    cols,
                ),
            );
        }
    }
    lines.push(
        twoColLine(
            'Net Billed',
            formatAsciiCurrency(summary.totalNetBilledCentavos, currency),
            cols,
        ),
    );
    lines.push(divider);
    lines.push(
        twoColLine('Synced Payments', String(summary.syncedPaymentCount), cols),
    );
    lines.push(
        twoColLine(
            'Unsynced Payments',
            String(summary.pendingPaymentCount),
            cols,
        ),
    );

    if (
        summary.pendingPaymentCount > 0 ||
        summary.provisionalPaymentCount > 0 ||
        summary.pendingCounterSalesCount > 0
    ) {
        lines.push(divider);
        for (const line of wrapReceiptText(
            `WARNING: Includes ${summary.pendingPaymentCount} unsynced / ${summary.provisionalPaymentCount} provisional payment(s) and ${summary.pendingCounterSalesCount} pending slip(s). Sync to finalize official numbers.`,
            cols,
        )) {
            lines.push(centerLine(line, cols));
        }
    }

    lines.push(divider);
    lines.push(centerLine('END OF X-READ SUMMARY', cols));

    return lines.join('\n');
}

const SLIP_METHOD_LABELS: Record<string, string> = {
    cash: 'Cash',
    gcash: 'GCash',
    card: 'Card',
    bank_transfer: 'Bank Transfer',
    hmo: 'HMO / Payer',
};

export function formatSlipMethodLabel(
    method: string,
    paymentMethods?: Record<string, string>,
): string {
    return (
        paymentMethods?.[method] ??
        SLIP_METHOD_LABELS[method] ??
        method.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase())
    );
}

/**
 * Pure-ASCII ESC/POS Counter Checkout Order / Acknowledgment Slip tape
 * constrained to 58mm (32 cols) or 80mm (48 cols).
 */
export function buildCounterOrderSlipTape(
    sale: CounterSaleRecord,
    organization: OrganizationRecord | null,
    width: ThermalPaperWidth,
    paymentMethods?: Record<string, string>,
): string {
    const cols = paperColumns(width);
    const divider = '-'.repeat(cols);
    const currency = organization?.defaultCurrency || 'PHP';
    const lines: string[] = [];

    for (const line of wrapReceiptText(organization?.name ?? 'Folix', cols)) {
        lines.push(centerLine(line, cols));
    }
    if (organization?.address) {
        for (const line of wrapReceiptText(organization.address, cols)) {
            lines.push(centerLine(line, cols));
        }
    }
    if (organization?.phone) {
        lines.push(centerLine(organization.phone, cols));
    }
    lines.push(
        centerLine(
            sale.taxStatusSnapshot === 'vat' ? 'VAT-Registered' : 'Non-VAT',
            cols,
        ),
    );
    lines.push(divider);

    for (const line of wrapReceiptText(ORDER_SLIP_TITLE, cols)) {
        lines.push(centerLine(line, cols));
    }

    const isProvisional = !sale.slipNumber?.trim();
    if (isProvisional) {
        lines.push(centerLine('[PROVISIONAL - OFFLINE]', cols));
    }
    if (sale.status === 'voided') {
        lines.push(centerLine('*** VOIDED ***', cols));
        if (sale.voidReason) {
            for (const line of wrapReceiptText(
                `Reason: ${sale.voidReason}`,
                cols,
            )) {
                lines.push(line);
            }
        }
    }
    lines.push(divider);

    const slipNo =
        sale.slipNumber?.trim() || sale.provisionalSlipNumber || 'PENDING';
    lines.push(twoColLine('Slip #', slipNo, cols));
    lines.push(
        twoColLine(
            'Date',
            new Date(sale.completedAt).toLocaleString('en-PH', {
                year: 'numeric',
                month: 'short',
                day: '2-digit',
                hour: '2-digit',
                minute: '2-digit',
            }),
            cols,
        ),
    );
    if (sale.cashierName) {
        lines.push(twoColLine('Cashier', sale.cashierName, cols));
    }
    lines.push(
        twoColLine('Client', sale.clientName ?? 'Walk-In Customer', cols),
    );
    lines.push(divider);

    for (const item of sale.items) {
        lines.push(
            twoColLine(
                item.description,
                formatAsciiCurrency(item.lineTotalCentavos, currency),
                cols,
            ),
        );
        const detail =
            item.itemType === 'service_record'
                ? '  Visit balance settlement'
                : `  ${item.quantity} x ${formatAsciiCurrency(item.unitPriceCentavos, currency)}`;
        for (const line of wrapReceiptText(detail, cols)) {
            lines.push(line);
        }
    }
    lines.push(divider);

    if (sale.retailGrossCentavos > 0) {
        lines.push(
            twoColLine(
                'Retail Subtotal',
                formatAsciiCurrency(sale.retailGrossCentavos, currency),
                cols,
            ),
        );
    }
    if (sale.retailVatExemptCentavos > 0) {
        lines.push(
            twoColLine(
                'Less 12% VAT',
                `-${formatAsciiCurrency(sale.retailVatExemptCentavos, currency)}`,
                cols,
            ),
        );
    }
    if (sale.retailDiscountCentavos > 0) {
        const badge = formatDiscountBadgeLabel(
            sale.discountType,
            sale.discountValue,
            sale.retailDiscountCentavos,
            currency,
        );
        lines.push(
            twoColLine(
                badge ? `Less ${badge}` : 'Less Discount',
                `-${formatAsciiCurrency(sale.retailDiscountCentavos, currency)}`,
                cols,
            ),
        );
    }
    if (sale.oscaPwdId) {
        lines.push(twoColLine('OSCA/PWD ID', sale.oscaPwdId, cols));
    }
    if (sale.serviceSettlementCentavos > 0) {
        lines.push(
            twoColLine(
                'Visits Settled',
                formatAsciiCurrency(sale.serviceSettlementCentavos, currency),
                cols,
            ),
        );
    }
    lines.push(
        twoColLine(
            'GRAND TOTAL',
            formatAsciiCurrency(sale.grandTotalCentavos, currency),
            cols,
        ),
    );
    lines.push(divider);

    for (const pay of sale.payments) {
        const label = formatSlipMethodLabel(
            pay.method,
            paymentMethods,
        ).toUpperCase();
        lines.push(
            twoColLine(
                label,
                formatAsciiCurrency(pay.amountCentavos, currency),
                cols,
            ),
        );
        if (
            pay.method === 'cash' &&
            pay.tenderedCentavos !== null &&
            pay.tenderedCentavos > pay.amountCentavos
        ) {
            lines.push(
                twoColLine(
                    '  Tendered',
                    formatAsciiCurrency(pay.tenderedCentavos, currency),
                    cols,
                ),
            );
        }
        if (pay.referenceNo) {
            lines.push(twoColLine('  Ref #', pay.referenceNo, cols));
        }
    }
    if (sale.changeCentavos > 0) {
        lines.push(
            twoColLine(
                'CHANGE',
                formatAsciiCurrency(sale.changeCentavos, currency),
                cols,
            ),
        );
    }

    lines.push(divider);
    for (const line of wrapReceiptText(ORDER_SLIP_EOPT_NOTICE, cols)) {
        lines.push(centerLine(line, cols));
    }

    return lines.join('\n');
}

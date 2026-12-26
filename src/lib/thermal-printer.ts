import {
    list_thermal_printers,
    print_thermal_printer,
} from 'tauri-plugin-thermal-printer';

import {
    buildDailyCloseoutReceipt,
    buildRawTapeThermalPrintJob,
    buildReceiptFromPayment,
    buildThermalPrintJob,
    type DailyCloseoutReceiptInput,
    type ReceiptDocument,
} from '@/lib/receipt-builder';
import { isTauriRuntime } from '@/lib/tauri-db';
import { toast } from '@/stores/toast-store';
import type {
    DeviceSettings,
    OrganizationRecord,
    PaymentRow,
    ThermalPrinterInfo,
} from '@/types/folix';

export function resolvePrinterTarget(settings: DeviceSettings): string {
    return settings.useManualNetwork
        ? settings.manualNetworkAddress.trim()
        : settings.printerTarget.trim();
}

export async function listConnectedPrinters(): Promise<ThermalPrinterInfo[]> {
    if (!isTauriRuntime()) {
        return [];
    }
    try {
        return await list_thermal_printers();
    } catch {
        return [];
    }
}

export async function printReceiptSilent(
    doc: ReceiptDocument,
    settings: DeviceSettings,
    isCashPayment: boolean,
): Promise<void> {
    const target = resolvePrinterTarget(settings);
    if (!target) {
        throw new Error('No thermal printer selected or configured.');
    }
    if (!isTauriRuntime()) {
        throw new Error('Direct thermal printing requires the desktop app.');
    }

    const job = buildThermalPrintJob(doc, target, settings, isCashPayment);
    await print_thermal_printer(job);
}

/**
 * Sends directly to ESC/POS thermal printer when enabled. On any error, shows
 * a clear warning toast and immediately falls back to opening the standard
 * printable receipt preview so the counter never stalls.
 */
export async function printReceiptWithFallback({
    payment,
    organization,
    paymentMethods,
    settings,
    onFallbackOpen,
}: {
    payment: PaymentRow;
    organization: OrganizationRecord | null;
    paymentMethods: Record<string, string>;
    settings: DeviceSettings;
    onFallbackOpen: (payment: PaymentRow) => void;
}): Promise<void> {
    if (settings.printMode !== 'thermal') {
        onFallbackOpen(payment);
        return;
    }

    try {
        const doc = buildReceiptFromPayment(
            payment,
            organization,
            paymentMethods,
        );
        const isCash = payment.method.toLowerCase() === 'cash';
        await printReceiptSilent(doc, settings, isCash);
        toast.success(
            'Receipt printed',
            `Sent to ${resolvePrinterTarget(settings)}.`,
        );
    } catch (err) {
        const reason =
            err instanceof Error ? err.message : String(err ?? 'Unknown error');
        toast.warning('Thermal print failed — opened print preview', reason);
        onFallbackOpen(payment);
    }
}

/**
 * Prints an end-of-day Daily Counter Closeout (X-Read) slip via ESC/POS when
 * silent thermal mode is enabled, falling back cleanly to the A5 print dialog
 * on failure so closeout never stalls.
 */
export async function printDailyCloseoutWithFallback({
    input,
    settings,
    onFallbackPrint,
}: {
    input: DailyCloseoutReceiptInput;
    settings: DeviceSettings;
    onFallbackPrint: () => void;
}): Promise<void> {
    if (settings.printMode !== 'thermal') {
        onFallbackPrint();
        return;
    }

    const target = resolvePrinterTarget(settings);
    if (!target || !isTauriRuntime()) {
        toast.warning(
            'Thermal printer unavailable — opened print dialog',
            'Select a printer in Device & Hardware to enable silent printing.',
        );
        onFallbackPrint();
        return;
    }

    try {
        const tape = buildDailyCloseoutReceipt(input, settings.paperWidth);
        const job = buildRawTapeThermalPrintJob(tape, target, settings, false);
        await print_thermal_printer(job);
        toast.success('Daily closeout printed', `Sent to ${target}.`);
    } catch (err) {
        const reason =
            err instanceof Error ? err.message : String(err ?? 'Unknown error');
        toast.warning('Thermal print failed — opened print dialog', reason);
        onFallbackPrint();
    }
}

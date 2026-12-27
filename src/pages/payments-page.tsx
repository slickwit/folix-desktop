import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
    Calculator,
    Clock,
    CreditCard,
    Plus,
    Receipt,
    Search,
} from 'lucide-react';
import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Link, useSearchParams } from 'react-router-dom';

import { DailyCloseoutDialog } from '@/components/billing/daily-closeout-dialog';
import { PaymentReceiptDialog } from '@/components/billing/payment-receipt-dialog';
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
import { formatPhpCentavos, parseMajorToMinorHalfUp } from '@/lib/billing-math';
import { scheduleDebouncedSync } from '@/lib/sync-engine';
import {
    createPaymentLocal,
    getDeviceSettings,
    listPayments,
    listServiceRecords,
} from '@/lib/tauri-db';
import { printReceiptWithFallback } from '@/lib/thermal-printer';
import { DEFAULT_DEVICE_SETTINGS, type PaymentRow } from '@/types/folix';

const SELECT_CLASS =
    'flex h-9 w-full rounded-lg border border-input bg-card px-3 text-sm text-foreground shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30';

export function PaymentsPage() {
    const queryClient = useQueryClient();
    const [searchParams, setSearchParams] = useSearchParams();
    const {
        organization,
        labels,
        paymentMethods,
        acceptsThirdPartyPayers,
        currency,
    } = useTerminology();

    const deviceSettingsQuery = useQuery({
        queryKey: ['device-settings'],
        queryFn: getDeviceSettings,
    });
    const deviceSettings = deviceSettingsQuery.data ?? DEFAULT_DEVICE_SETTINGS;

    const [search, setSearch] = useState('');
    const [dialogOpen, setDialogOpen] = useState(false);
    const [closeoutOpen, setCloseoutOpen] = useState(false);
    const [receiptPayment, setReceiptPayment] = useState<PaymentRow | null>(
        null,
    );

    const [selectedRecordId, setSelectedRecordId] = useState('');
    const [amountMajor, setAmountMajor] = useState('');
    const [method, setMethod] = useState('cash');
    const [payerType, setPayerType] = useState<'client' | 'third_party'>(
        'client',
    );
    const [payerName, setPayerName] = useState('');
    const [providerReference, setProviderReference] = useState('');
    const [formError, setFormError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    const paymentsQuery = useQuery({
        queryKey: ['payments', search],
        queryFn: () => listPayments(search || undefined),
    });

    const recordsQuery = useQuery({
        queryKey: ['service-records', ''],
        queryFn: () => listServiceRecords(),
    });

    const payments = paymentsQuery.data ?? [];
    const unpaidRecords = useMemo(
        () =>
            (recordsQuery.data ?? []).filter(
                (sr) => sr.remainingBalanceCentavos > 0,
            ),
        [recordsQuery.data],
    );

    const availableMethods = useMemo(() => {
        const entries = Object.entries(paymentMethods);
        return acceptsThirdPartyPayers
            ? entries
            : entries.filter(([key]) => key !== 'hmo');
    }, [paymentMethods, acceptsThirdPartyPayers]);

    const selectedRecord = useMemo(
        () => unpaidRecords.find((r) => r.id === selectedRecordId) ?? null,
        [unpaidRecords, selectedRecordId],
    );

    useEffect(() => {
        const paramRecordId = searchParams.get('serviceRecordId');
        const paramClientId = searchParams.get('clientId');
        const paramNewPayment = searchParams.get('newPayment');
        const paramCloseout = searchParams.get('closeout');
        if (paramCloseout === '1') {
            setCloseoutOpen(true);
            setSearchParams({}, { replace: true });
            return;
        }
        if (!paramRecordId && !paramClientId && paramNewPayment !== '1') {
            return;
        }
        const match = paramRecordId
            ? unpaidRecords.find((r) => r.id === paramRecordId)
            : paramClientId
              ? unpaidRecords.find((r) => r.clientId === paramClientId)
              : unpaidRecords[0];
        if (match) {
            setSelectedRecordId(match.id);
            setAmountMajor((match.remainingBalanceCentavos / 100).toFixed(2));
        }
        setMethod(availableMethods[0]?.[0] ?? 'cash');
        setDialogOpen(true);
        setSearchParams({}, { replace: true });
    }, [searchParams, setSearchParams, unpaidRecords, availableMethods]);

    const amountCentavos = useMemo(
        () => parseMajorToMinorHalfUp(amountMajor),
        [amountMajor],
    );

    const overpaymentError = useMemo(() => {
        if (!selectedRecord || amountCentavos <= 0) {
            return null;
        }
        if (amountCentavos > selectedRecord.remainingBalanceCentavos) {
            return `Amount exceeds remaining balance (${formatPhpCentavos(selectedRecord.remainingBalanceCentavos, currency)}).`;
        }
        return null;
    }, [selectedRecord, amountCentavos, currency]);

    function openCollectDialog() {
        const first = unpaidRecords[0];
        setSelectedRecordId(first?.id ?? '');
        setAmountMajor(
            first ? (first.remainingBalanceCentavos / 100).toFixed(2) : '',
        );
        setMethod(availableMethods[0]?.[0] ?? 'cash');
        setPayerType('client');
        setPayerName('');
        setProviderReference('');
        setFormError(null);
        setDialogOpen(true);
    }

    function handleSelectRecord(nextRecordId: string) {
        setSelectedRecordId(nextRecordId);
        const match = unpaidRecords.find((r) => r.id === nextRecordId);
        setAmountMajor(
            match ? (match.remainingBalanceCentavos / 100).toFixed(2) : '',
        );
    }

    async function handleSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setFormError(null);

        if (!selectedRecord) {
            setFormError(
                `Select an unpaid ${labels.serviceRecord.toLowerCase()}.`,
            );
            return;
        }
        if (amountCentavos <= 0) {
            setFormError('Enter a payment amount greater than zero.');
            return;
        }
        if (overpaymentError) {
            setFormError(overpaymentError);
            return;
        }

        setSaving(true);
        try {
            const created = await createPaymentLocal({
                clientId: selectedRecord.clientId,
                serviceRecordId: selectedRecord.id,
                amountCentavos,
                method,
                payerType: acceptsThirdPartyPayers ? payerType : 'client',
                payerName:
                    payerType === 'third_party'
                        ? payerName.trim() || null
                        : null,
                providerReference: providerReference.trim() || null,
            });

            await Promise.all([
                queryClient.invalidateQueries({ queryKey: ['payments'] }),
                queryClient.invalidateQueries({
                    queryKey: ['service-records'],
                }),
                queryClient.invalidateQueries({ queryKey: ['clients'] }),
                queryClient.invalidateQueries({ queryKey: ['client-detail'] }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);
            scheduleDebouncedSync(queryClient);
            setDialogOpen(false);
            if (deviceSettings.printMode === 'thermal') {
                void printReceiptWithFallback({
                    payment: created,
                    organization,
                    paymentMethods,
                    settings: deviceSettings,
                    onFallbackOpen: (fallbackPayment) =>
                        setReceiptPayment(fallbackPayment),
                });
            } else {
                setReceiptPayment(created);
            }
        } catch (err) {
            setFormError(
                err instanceof Error
                    ? err.message
                    : 'Failed to collect payment.',
            );
        } finally {
            setSaving(false);
        }
    }

    return (
        <div className="space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Payments &amp; Receipts
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Collect payments offline with provisional receipts and
                        overpayment guardrails.
                    </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                    <Button
                        type="button"
                        variant="outline"
                        onClick={() => setCloseoutOpen(true)}
                    >
                        <Calculator className="size-4" />
                        Daily Closeout
                    </Button>
                    <Button type="button" onClick={openCollectDialog}>
                        <Plus className="size-4" />
                        Collect Payment
                    </Button>
                </div>
            </div>

            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                    <div>
                        <CardTitle className="text-base">
                            Payment History ({payments.length})
                        </CardTitle>
                        <CardDescription>
                            Official AR receipt numbers are assigned
                            automatically when synced.
                        </CardDescription>
                    </div>
                    <div className="relative w-full sm:w-64">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                        <Input
                            value={search}
                            onChange={(e) => setSearch(e.target.value)}
                            placeholder="Search receipt, client, method..."
                            className="h-8 pl-8 text-xs"
                        />
                    </div>
                </CardHeader>

                <CardContent>
                    {payments.length === 0 ? (
                        <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                            <CreditCard className="mb-3 size-8 text-muted-foreground" />
                            <p className="text-sm font-medium text-foreground">
                                No payments recorded yet
                            </p>
                            <p className="mt-1 max-w-md text-xs text-muted-foreground">
                                Collect against any unpaid{' '}
                                {labels.serviceRecord.toLowerCase()} to generate
                                an instant printable receipt.
                            </p>
                        </div>
                    ) : (
                        <div className="divide-y divide-border rounded-xl border border-border">
                            {payments.map((payment) => {
                                const methodLabel =
                                    paymentMethods[payment.method] ??
                                    payment.method;
                                const isOfficial = Boolean(
                                    payment.officialReceiptNo,
                                );

                                return (
                                    <div
                                        key={payment.id}
                                        className="flex flex-col gap-3 p-4 transition-colors hover:bg-muted/30 sm:flex-row sm:items-center sm:justify-between"
                                    >
                                        <div className="min-w-0 space-y-1">
                                            <div className="flex flex-wrap items-center gap-2">
                                                {isOfficial ? (
                                                    <Badge
                                                        variant="tagAccent"
                                                        className="font-mono"
                                                    >
                                                        {
                                                            payment.officialReceiptNo
                                                        }
                                                    </Badge>
                                                ) : (
                                                    <Badge
                                                        variant="tagWarning"
                                                        className="font-mono"
                                                    >
                                                        Provisional:{' '}
                                                        {payment.provisionalReceiptNo ??
                                                            'PENDING'}
                                                    </Badge>
                                                )}
                                                <span className="font-semibold text-foreground">
                                                    {payment.clientName}
                                                </span>
                                                <Badge
                                                    variant={
                                                        payment.status ===
                                                        'confirmed'
                                                            ? 'success'
                                                            : payment.status ===
                                                                'voided'
                                                              ? 'danger'
                                                              : 'warning'
                                                    }
                                                >
                                                    {payment.status}
                                                </Badge>
                                                {payment.syncState ===
                                                    'pending' && (
                                                    <Badge variant="tag">
                                                        <Clock className="size-3" />
                                                        Pending sync
                                                    </Badge>
                                                )}
                                                {payment.counterSaleId && (
                                                    <Link
                                                        to={`/checkout?tab=slips&slipId=${encodeURIComponent(payment.counterSaleId)}`}
                                                        className="inline-flex"
                                                    >
                                                        <Badge
                                                            variant="tagAccent"
                                                            className="font-mono hover:opacity-85"
                                                        >
                                                            Slip:{' '}
                                                            {payment.counterSaleSlipNumber ??
                                                                'VIEW'}
                                                        </Badge>
                                                    </Link>
                                                )}
                                            </div>
                                            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                                                {payment.serviceName && (
                                                    <span>
                                                        {payment.serviceName}
                                                    </span>
                                                )}
                                                <Badge variant="tag">
                                                    {methodLabel}
                                                </Badge>
                                                {payment.providerReference && (
                                                    <span className="font-mono text-[11px]">
                                                        Ref:{' '}
                                                        {
                                                            payment.providerReference
                                                        }
                                                    </span>
                                                )}
                                                <span>
                                                    {new Date(
                                                        payment.paidAt,
                                                    ).toLocaleString()}
                                                </span>
                                            </div>
                                        </div>

                                        <div className="flex shrink-0 items-center gap-3">
                                            <span className="font-mono text-sm font-bold tabular-nums">
                                                {formatPhpCentavos(
                                                    payment.amountCentavos,
                                                    payment.currency ||
                                                        currency,
                                                )}
                                            </span>
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="xs"
                                                onClick={() =>
                                                    void printReceiptWithFallback(
                                                        {
                                                            payment,
                                                            organization,
                                                            paymentMethods,
                                                            settings:
                                                                deviceSettings,
                                                            onFallbackOpen: (
                                                                fallbackPayment,
                                                            ) =>
                                                                setReceiptPayment(
                                                                    fallbackPayment,
                                                                ),
                                                        },
                                                    )
                                                }
                                            >
                                                <Receipt className="size-3.5" />
                                                Receipt
                                            </Button>
                                        </div>
                                    </div>
                                );
                            })}
                        </div>
                    )}
                </CardContent>
            </Card>

            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>Collect Payment</DialogTitle>
                        <DialogDescription>
                            Generates a provisional receipt offline; official AR
                            number assigns on sync.
                        </DialogDescription>
                    </DialogHeader>

                    <form className="space-y-4" onSubmit={handleSubmit}>
                        <div className="space-y-1.5">
                            <Label htmlFor="pay-record">
                                Unpaid {labels.serviceRecord}
                            </Label>
                            <select
                                id="pay-record"
                                className={SELECT_CLASS}
                                value={selectedRecordId}
                                onChange={(e) =>
                                    handleSelectRecord(e.target.value)
                                }
                                required
                            >
                                <option value="">Select balance due...</option>
                                {unpaidRecords.map((sr) => (
                                    <option key={sr.id} value={sr.id}>
                                        {sr.clientName} — {sr.serviceName} (Due:{' '}
                                        {formatPhpCentavos(
                                            sr.remainingBalanceCentavos,
                                            currency,
                                        )}
                                        )
                                    </option>
                                ))}
                            </select>
                            {unpaidRecords.length === 0 && (
                                <p className="text-xs text-muted-foreground">
                                    No unpaid{' '}
                                    {labels.serviceRecords.toLowerCase()} found.
                                </p>
                            )}
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="pay-amount">
                                    Amount ({currency})
                                </Label>
                                <Input
                                    id="pay-amount"
                                    type="number"
                                    min="0.01"
                                    step="0.01"
                                    value={amountMajor}
                                    onChange={(e) =>
                                        setAmountMajor(e.target.value)
                                    }
                                    required
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="pay-method">Method</Label>
                                <select
                                    id="pay-method"
                                    className={SELECT_CLASS}
                                    value={method}
                                    onChange={(e) => setMethod(e.target.value)}
                                >
                                    {availableMethods.map(([key, label]) => (
                                        <option key={key} value={key}>
                                            {label}
                                        </option>
                                    ))}
                                </select>
                            </div>
                        </div>

                        {acceptsThirdPartyPayers && (
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1.5">
                                    <Label htmlFor="pay-payer-type">
                                        Payer
                                    </Label>
                                    <select
                                        id="pay-payer-type"
                                        className={SELECT_CLASS}
                                        value={payerType}
                                        onChange={(e) =>
                                            setPayerType(
                                                e.target.value as
                                                    'client' | 'third_party',
                                            )
                                        }
                                    >
                                        <option value="client">
                                            {labels.client}
                                        </option>
                                        <option value="third_party">
                                            Third-Party / HMO
                                        </option>
                                    </select>
                                </div>
                                {payerType === 'third_party' && (
                                    <div className="space-y-1.5">
                                        <Label htmlFor="pay-payer-name">
                                            Payer Name
                                        </Label>
                                        <Input
                                            id="pay-payer-name"
                                            value={payerName}
                                            onChange={(e) =>
                                                setPayerName(e.target.value)
                                            }
                                            placeholder="Maxicare, Intellicare..."
                                            required
                                        />
                                    </div>
                                )}
                            </div>
                        )}

                        <div className="space-y-1.5">
                            <Label htmlFor="pay-ref">
                                Reference # (optional)
                            </Label>
                            <Input
                                id="pay-ref"
                                value={providerReference}
                                onChange={(e) =>
                                    setProviderReference(e.target.value)
                                }
                                placeholder="GCash / Bank ref..."
                            />
                        </div>

                        {(formError || overpaymentError) && (
                            <p
                                role="alert"
                                className="rounded-lg border border-red-600/20 bg-status-danger px-3 py-2 text-xs text-status-danger-foreground"
                            >
                                {formError ?? overpaymentError}
                            </p>
                        )}

                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => setDialogOpen(false)}
                            >
                                Cancel
                            </Button>
                            <Button
                                type="submit"
                                disabled={
                                    saving ||
                                    !selectedRecord ||
                                    Boolean(overpaymentError)
                                }
                            >
                                {saving ? 'Saving...' : 'Record Payment'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>

            <PaymentReceiptDialog
                payment={receiptPayment}
                open={Boolean(receiptPayment)}
                onOpenChange={(open) => {
                    if (!open) {
                        setReceiptPayment(null);
                    }
                }}
            />

            <DailyCloseoutDialog
                open={closeoutOpen}
                onOpenChange={setCloseoutOpen}
            />
        </div>
    );
}

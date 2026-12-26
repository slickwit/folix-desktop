import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ClipboardList, Clock, CreditCard, Plus, Search } from 'lucide-react';
import { useEffect, useMemo, useState, type FormEvent } from 'react';
import { Link, useSearchParams } from 'react-router-dom';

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
import { Textarea } from '@/components/ui/textarea';
import { useTerminology, useWorkspaceSnapshot } from '@/hooks/use-workspace';
import {
    calculateDiscount,
    DISCOUNT_OPTIONS,
    formatDiscountBadgeLabel,
    formatPhpCentavos,
    getDiscountValidationError,
    parseMajorToMinorHalfUp,
    type DiscountType,
} from '@/lib/billing-math';
import { scheduleDebouncedSync } from '@/lib/sync-engine';
import {
    createServiceRecordLocal,
    listClients,
    listServiceRecords,
} from '@/lib/tauri-db';

const SELECT_CLASS =
    'flex h-9 w-full rounded-lg border border-input bg-card px-3 text-sm text-foreground shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30';

export function ServiceRecordsPage() {
    const queryClient = useQueryClient();
    const [searchParams, setSearchParams] = useSearchParams();
    const { labels, isVatRegistered, currency } = useTerminology();
    const workspaceQuery = useWorkspaceSnapshot();
    const providers = workspaceQuery.data?.providers ?? [];
    const services = workspaceQuery.data?.services ?? [];

    const [search, setSearch] = useState('');
    const [dialogOpen, setDialogOpen] = useState(false);

    // Form state
    const [clientId, setClientId] = useState('');
    const [appointmentId, setAppointmentId] = useState<string | null>(null);
    const [providerId, setProviderId] = useState('');
    const [serviceId, setServiceId] = useState('');
    const [serviceName, setServiceName] = useState('');
    const [grossMajor, setGrossMajor] = useState('');
    const [discountType, setDiscountType] = useState<DiscountType>('none');
    const [discountValueRaw, setDiscountValueRaw] = useState('');
    const [oscaPwdId, setOscaPwdId] = useState('');
    const [discountReason, setDiscountReason] = useState('');
    const [summary, setSummary] = useState('');
    const [notes, setNotes] = useState('');
    const [formError, setFormError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    const recordsQuery = useQuery({
        queryKey: ['service-records', search],
        queryFn: () => listServiceRecords(search || undefined),
    });

    const clientsQuery = useQuery({
        queryKey: ['clients', ''],
        queryFn: () => listClients(),
    });

    const records = recordsQuery.data ?? [];
    const clients = clientsQuery.data ?? [];

    useEffect(() => {
        const paramClientId = searchParams.get('clientId');
        const paramApptId = searchParams.get('appointmentId');
        if (paramClientId) {
            setClientId(paramClientId);
            setAppointmentId(paramApptId);
            setDialogOpen(true);
            setSearchParams({}, { replace: true });
        }
    }, [searchParams, setSearchParams]);

    const grossAmountMinor = useMemo(
        () => parseMajorToMinorHalfUp(grossMajor),
        [grossMajor],
    );

    const numericDiscountValue = useMemo(() => {
        if (discountType !== 'fixed' && discountType !== 'percentage') {
            return null;
        }
        const parsed = Number.parseFloat(discountValueRaw);
        return Number.isFinite(parsed) ? parsed : 0;
    }, [discountType, discountValueRaw]);

    const discountValidationError = useMemo(
        () =>
            getDiscountValidationError({
                grossAmountMinor,
                discountType,
                rawDiscountValue: discountValueRaw,
            }),
        [grossAmountMinor, discountType, discountValueRaw],
    );

    const billing = useMemo(
        () =>
            calculateDiscount({
                grossAmountMinor,
                discountType,
                discountValue: numericDiscountValue,
                isVatRegistered,
            }),
        [grossAmountMinor, discountType, numericDiscountValue, isVatRegistered],
    );

    function openCreateDialog() {
        setClientId(clients[0]?.id ?? '');
        setAppointmentId(null);
        setProviderId('');
        setServiceId('');
        setServiceName('');
        setGrossMajor('');
        setDiscountType('none');
        setDiscountValueRaw('');
        setOscaPwdId('');
        setDiscountReason('');
        setSummary('');
        setNotes('');
        setFormError(null);
        setDialogOpen(true);
    }

    function handleCatalogSelect(nextId: string) {
        setServiceId(nextId);
        const match = services.find((s) => s.id === nextId);
        if (!match) {
            return;
        }
        setServiceName(match.name);
        if (match.defaultFeeCentavos > 0) {
            setGrossMajor((match.defaultFeeCentavos / 100).toFixed(2));
        }
        if (match.defaultSummary) {
            setSummary(match.defaultSummary);
        }
        if (match.defaultNotes) {
            setNotes(match.defaultNotes);
        }
    }

    async function handleSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setFormError(null);

        if (!clientId) {
            setFormError(`Select a ${labels.client.toLowerCase()}.`);
            return;
        }
        if (!serviceName.trim()) {
            setFormError('Enter a service name.');
            return;
        }
        if (discountValidationError) {
            setFormError(discountValidationError);
            return;
        }

        setSaving(true);
        try {
            await createServiceRecordLocal({
                clientId,
                appointmentId,
                providerId: providerId || null,
                serviceId: serviceId || null,
                serviceName: serviceName.trim(),
                grossFeeCentavos: billing.grossAmountMinor,
                vatExemptCentavos: billing.vatExemptAmountMinor,
                discountType: billing.discountType,
                discountValue: billing.discountValue,
                discountAmountCentavos: billing.discountAmountMinor,
                netPayableCentavos: billing.netAmountMinor,
                isVatExemptApplied: billing.isVatExemptApplied,
                oscaPwdId:
                    discountType === 'senior_citizen' || discountType === 'pwd'
                        ? oscaPwdId.trim() || null
                        : null,
                discountReason:
                    discountType === 'fixed' || discountType === 'percentage'
                        ? discountReason.trim() || null
                        : null,
                summary: summary.trim() || null,
                notes: notes.trim() || null,
            });

            await Promise.all([
                queryClient.invalidateQueries({
                    queryKey: ['service-records'],
                }),
                queryClient.invalidateQueries({ queryKey: ['appointments'] }),
                queryClient.invalidateQueries({ queryKey: ['clients'] }),
                queryClient.invalidateQueries({ queryKey: ['client-detail'] }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);
            scheduleDebouncedSync(queryClient);
            setDialogOpen(false);
        } catch (err) {
            setFormError(
                err instanceof Error
                    ? err.message
                    : 'Failed to save service record.',
            );
        } finally {
            setSaving(false);
        }
    }

    const isStatutory =
        discountType === 'senior_citizen' || discountType === 'pwd';

    return (
        <div className="space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        {labels.serviceRecords}
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Visit logging with exact PH SC/PWD &amp; VAT-exempt
                        rounding (
                        {isVatRegistered ? 'VAT-Registered 12%' : 'Non-VAT'}).
                    </p>
                </div>

                <Button type="button" onClick={openCreateDialog}>
                    <Plus className="size-4" />
                    Log {labels.serviceRecord}
                </Button>
            </div>

            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                    <div>
                        <CardTitle className="text-base">
                            Visit History ({records.length})
                        </CardTitle>
                        <CardDescription>
                            Authoritative centavo totals recalculated on server
                            sync.
                        </CardDescription>
                    </div>
                    <div className="relative w-full sm:w-64">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                        <Input
                            value={search}
                            onChange={(e) => setSearch(e.target.value)}
                            placeholder="Search service or client..."
                            className="h-8 pl-8 text-xs"
                        />
                    </div>
                </CardHeader>

                <CardContent>
                    {records.length === 0 ? (
                        <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                            <ClipboardList className="mb-3 size-8 text-muted-foreground" />
                            <p className="text-sm font-medium text-foreground">
                                No {labels.serviceRecords.toLowerCase()} cached
                            </p>
                            <p className="mt-1 max-w-md text-xs text-muted-foreground">
                                Log a visit with optional SC/PWD, percentage, or
                                fixed discount. Works completely offline.
                            </p>
                        </div>
                    ) : (
                        <div className="divide-y divide-border rounded-xl border border-border">
                            {records.map((sr) => {
                                const discountLabel = formatDiscountBadgeLabel(
                                    sr.discountType,
                                    sr.discountValue,
                                    sr.discountAmountCentavos,
                                    currency,
                                );
                                const isPaid =
                                    sr.netPayableCentavos === 0 ||
                                    sr.remainingBalanceCentavos === 0;
                                const isPartial =
                                    !isPaid && sr.confirmedPaidCentavos > 0;

                                return (
                                    <div
                                        key={sr.id}
                                        className="flex flex-col gap-3 p-4 transition-colors hover:bg-muted/30 lg:flex-row lg:items-center lg:justify-between"
                                    >
                                        <div className="min-w-0 space-y-1">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-semibold text-foreground">
                                                    {sr.serviceName}
                                                </span>
                                                <Badge
                                                    variant={
                                                        isPaid
                                                            ? 'success'
                                                            : isPartial
                                                              ? 'warning'
                                                              : 'danger'
                                                    }
                                                >
                                                    {sr.netPayableCentavos === 0
                                                        ? 'No Charge'
                                                        : isPaid
                                                          ? 'Paid'
                                                          : isPartial
                                                            ? 'Partial'
                                                            : 'Unpaid'}
                                                </Badge>
                                                {discountLabel && (
                                                    <Badge variant="tagAccent">
                                                        {discountLabel}
                                                    </Badge>
                                                )}
                                                {sr.syncState === 'pending' && (
                                                    <Badge variant="tagWarning">
                                                        <Clock className="size-3" />
                                                        Pending sync
                                                    </Badge>
                                                )}
                                            </div>
                                            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                                                <span className="font-medium text-foreground/85">
                                                    {sr.clientName}
                                                </span>
                                                <span>
                                                    {new Date(
                                                        sr.recordedAt,
                                                    ).toLocaleString()}
                                                </span>
                                                {sr.providerName && (
                                                    <Badge variant="tag">
                                                        {sr.providerName}
                                                    </Badge>
                                                )}
                                                {sr.oscaPwdId && (
                                                    <span className="font-mono text-[11px]">
                                                        ID: {sr.oscaPwdId}
                                                    </span>
                                                )}
                                            </div>
                                        </div>

                                        <div className="flex shrink-0 items-center gap-4">
                                            <div className="text-right">
                                                {sr.grossFeeCentavos !==
                                                    sr.netPayableCentavos && (
                                                    <p className="font-mono text-[11px] text-muted-foreground line-through tabular-nums">
                                                        {formatPhpCentavos(
                                                            sr.grossFeeCentavos,
                                                            currency,
                                                        )}
                                                    </p>
                                                )}
                                                <p className="font-mono text-sm font-bold tabular-nums">
                                                    {formatPhpCentavos(
                                                        sr.netPayableCentavos,
                                                        currency,
                                                    )}
                                                </p>
                                                {!isPaid && (
                                                    <p className="font-mono text-[11px] text-amber-600 tabular-nums dark:text-amber-400">
                                                        Due{' '}
                                                        {formatPhpCentavos(
                                                            sr.remainingBalanceCentavos,
                                                            currency,
                                                        )}
                                                    </p>
                                                )}
                                            </div>

                                            {!isPaid && (
                                                <Button
                                                    asChild
                                                    variant="outline"
                                                    size="xs"
                                                >
                                                    <Link
                                                        to={`/payments?clientId=${encodeURIComponent(sr.clientId)}&serviceRecordId=${encodeURIComponent(sr.id)}`}
                                                    >
                                                        <CreditCard className="size-3" />
                                                        Collect
                                                    </Link>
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

            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent className="sm:max-w-xl">
                    <DialogHeader>
                        <DialogTitle>Log {labels.serviceRecord}</DialogTitle>
                        <DialogDescription>
                            Live PH billing math (
                            {isVatRegistered
                                ? 'VAT-Registered: removes 12% VAT before 20% SC/PWD discount'
                                : 'Non-VAT: straight 20% SC/PWD discount'}
                            ).
                        </DialogDescription>
                    </DialogHeader>

                    <form className="space-y-4" onSubmit={handleSubmit}>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="sr-client">
                                    {labels.client}
                                </Label>
                                <select
                                    id="sr-client"
                                    className={SELECT_CLASS}
                                    value={clientId}
                                    onChange={(e) =>
                                        setClientId(e.target.value)
                                    }
                                    required
                                >
                                    <option value="">
                                        Select {labels.client.toLowerCase()}...
                                    </option>
                                    {clients.map((c) => (
                                        <option key={c.id} value={c.id}>
                                            {c.fullName}
                                        </option>
                                    ))}
                                </select>
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="sr-provider">
                                    {labels.provider} (optional)
                                </Label>
                                <select
                                    id="sr-provider"
                                    className={SELECT_CLASS}
                                    value={providerId}
                                    onChange={(e) =>
                                        setProviderId(e.target.value)
                                    }
                                >
                                    <option value="">Unassigned</option>
                                    {providers.map((p) => (
                                        <option key={p.id} value={p.id}>
                                            {p.name}
                                        </option>
                                    ))}
                                </select>
                            </div>
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="sr-catalog">
                                    Catalog Service (optional)
                                </Label>
                                <select
                                    id="sr-catalog"
                                    className={SELECT_CLASS}
                                    value={serviceId}
                                    onChange={(e) =>
                                        handleCatalogSelect(e.target.value)
                                    }
                                >
                                    <option value="">Custom entry</option>
                                    {services.map((s) => (
                                        <option key={s.id} value={s.id}>
                                            {s.name} (
                                            {formatPhpCentavos(
                                                s.defaultFeeCentavos,
                                                currency,
                                            )}
                                            )
                                        </option>
                                    ))}
                                </select>
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="sr-name">Service Name</Label>
                                <Input
                                    id="sr-name"
                                    value={serviceName}
                                    onChange={(e) =>
                                        setServiceName(e.target.value)
                                    }
                                    placeholder="Oral Prophylaxis"
                                    required
                                />
                            </div>
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="sr-gross">
                                    Gross Fee ({currency})
                                </Label>
                                <Input
                                    id="sr-gross"
                                    type="number"
                                    min="0"
                                    step="0.01"
                                    value={grossMajor}
                                    onChange={(e) =>
                                        setGrossMajor(e.target.value)
                                    }
                                    placeholder="1120.00"
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="sr-discount-type">
                                    Discount
                                </Label>
                                <select
                                    id="sr-discount-type"
                                    className={SELECT_CLASS}
                                    value={discountType}
                                    onChange={(e) => {
                                        setDiscountType(
                                            e.target.value as DiscountType,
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
                            </div>
                        </div>

                        {(discountType === 'fixed' ||
                            discountType === 'percentage') && (
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1.5">
                                    <Label htmlFor="sr-discount-val">
                                        {discountType === 'fixed'
                                            ? `Fixed Discount (${currency})`
                                            : 'Discount Percentage (%)'}
                                    </Label>
                                    <Input
                                        id="sr-discount-val"
                                        type="number"
                                        min="0"
                                        step="0.01"
                                        value={discountValueRaw}
                                        onChange={(e) =>
                                            setDiscountValueRaw(e.target.value)
                                        }
                                        placeholder={
                                            discountType === 'fixed'
                                                ? '200.00'
                                                : '10'
                                        }
                                    />
                                </div>
                                <div className="space-y-1.5">
                                    <Label htmlFor="sr-discount-reason">
                                        Reason (optional)
                                    </Label>
                                    <Input
                                        id="sr-discount-reason"
                                        value={discountReason}
                                        onChange={(e) =>
                                            setDiscountReason(e.target.value)
                                        }
                                        placeholder="Promo, courtesy..."
                                    />
                                </div>
                            </div>
                        )}

                        {isStatutory && (
                            <div className="space-y-1.5">
                                <Label htmlFor="sr-osca-id">
                                    OSCA / PWD ID # (optional)
                                </Label>
                                <Input
                                    id="sr-osca-id"
                                    value={oscaPwdId}
                                    onChange={(e) =>
                                        setOscaPwdId(e.target.value)
                                    }
                                    placeholder="e.g. OSCA-123456"
                                />
                            </div>
                        )}

                        <div className="rounded-xl border border-border bg-muted/40 p-3 text-xs">
                            <div className="flex justify-between text-muted-foreground">
                                <span>Gross Fee</span>
                                <span className="font-mono tabular-nums">
                                    {formatPhpCentavos(
                                        billing.grossAmountMinor,
                                        currency,
                                    )}
                                </span>
                            </div>
                            {billing.isVatExemptApplied &&
                                billing.vatExemptAmountMinor > 0 && (
                                    <div className="mt-1 flex justify-between text-muted-foreground">
                                        <span>Less 12% VAT Exempt</span>
                                        <span className="font-mono tabular-nums">
                                            -
                                            {formatPhpCentavos(
                                                billing.vatExemptAmountMinor,
                                                currency,
                                            )}
                                        </span>
                                    </div>
                                )}
                            {billing.discountAmountMinor > 0 && (
                                <div className="mt-1 flex justify-between text-muted-foreground">
                                    <span>Less Discount</span>
                                    <span className="font-mono tabular-nums">
                                        -
                                        {formatPhpCentavos(
                                            billing.discountAmountMinor,
                                            currency,
                                        )}
                                    </span>
                                </div>
                            )}
                            <div className="mt-2 flex justify-between border-t border-border pt-2 text-sm font-bold text-foreground">
                                <span>Net Payable</span>
                                <span className="font-mono text-primary tabular-nums">
                                    {formatPhpCentavos(
                                        billing.netAmountMinor,
                                        currency,
                                    )}
                                </span>
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="sr-summary">
                                Summary (optional)
                            </Label>
                            <Input
                                id="sr-summary"
                                value={summary}
                                onChange={(e) => setSummary(e.target.value)}
                                placeholder="Short visit summary..."
                            />
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="sr-notes">Notes (optional)</Label>
                            <Textarea
                                id="sr-notes"
                                value={notes}
                                onChange={(e) => setNotes(e.target.value)}
                                placeholder="Detailed procedure notes..."
                                rows={2}
                            />
                        </div>

                        {(formError || discountValidationError) && (
                            <p
                                role="alert"
                                className="rounded-lg border border-red-600/20 bg-status-danger px-3 py-2 text-xs text-status-danger-foreground"
                            >
                                {formError ?? discountValidationError}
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
                                    saving || Boolean(discountValidationError)
                                }
                            >
                                {saving
                                    ? 'Saving...'
                                    : `Save ${labels.serviceRecord}`}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}

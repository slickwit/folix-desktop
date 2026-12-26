import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
    AlertTriangle,
    ClipboardList,
    Clock,
    CreditCard,
    Mail,
    Pencil,
    Phone,
    Plus,
    Search,
    Users,
    X,
} from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';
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
import { useTerminology } from '@/hooks/use-workspace';
import { formatPhpCentavos } from '@/lib/billing-math';
import { scheduleDebouncedSync } from '@/lib/sync-engine';
import {
    createClientLocal,
    getClientDetail,
    listClients,
    updateClientLocal,
} from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import type { ClientRecord } from '@/types/folix';

export function ClientsPage() {
    const queryClient = useQueryClient();
    const [searchParams, setSearchParams] = useSearchParams();
    const { labels, currency } = useTerminology();

    const [search, setSearch] = useState('');
    const [selectedClientId, setSelectedClientId] = useState<string | null>(
        null,
    );

    useEffect(() => {
        const paramClientId = searchParams.get('clientId');
        if (paramClientId) {
            setSelectedClientId(paramClientId);
            setSearchParams({}, { replace: true });
        }
    }, [searchParams, setSearchParams]);
    const [dialogOpen, setDialogOpen] = useState(false);
    const [editingClient, setEditingClient] = useState<ClientRecord | null>(
        null,
    );

    const [fullName, setFullName] = useState('');
    const [phone, setPhone] = useState('');
    const [email, setEmail] = useState('');
    const [pinnedAlert, setPinnedAlert] = useState('');
    const [formError, setFormError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    const clientsQuery = useQuery({
        queryKey: ['clients', search],
        queryFn: () => listClients(search || undefined),
    });

    const detailQuery = useQuery({
        queryKey: ['client-detail', selectedClientId],
        queryFn: () => getClientDetail(selectedClientId as string),
        enabled: Boolean(selectedClientId),
    });

    const clients = clientsQuery.data ?? [];
    const detail = detailQuery.data;

    function openCreateDialog() {
        setEditingClient(null);
        setFullName('');
        setPhone('');
        setEmail('');
        setPinnedAlert('');
        setFormError(null);
        setDialogOpen(true);
    }

    function openEditDialog(client: ClientRecord) {
        setEditingClient(client);
        setFullName(client.fullName);
        setPhone(client.phone ?? '');
        setEmail(client.email ?? '');
        setPinnedAlert(client.pinnedAlert ?? '');
        setFormError(null);
        setDialogOpen(true);
    }

    async function handleSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setFormError(null);
        setSaving(true);

        try {
            if (!fullName.trim()) {
                setFormError(`${labels.client} name is required.`);
                setSaving(false);
                return;
            }

            if (editingClient) {
                await updateClientLocal({
                    id: editingClient.id,
                    fullName: fullName.trim(),
                    phone: phone.trim() || null,
                    email: email.trim() || null,
                    pinnedAlert: pinnedAlert.trim() || null,
                });
            } else {
                const created = await createClientLocal({
                    fullName: fullName.trim(),
                    phone: phone.trim() || null,
                    email: email.trim() || null,
                    pinnedAlert: pinnedAlert.trim() || null,
                });
                setSelectedClientId(created.id);
            }

            await Promise.all([
                queryClient.invalidateQueries({ queryKey: ['clients'] }),
                queryClient.invalidateQueries({ queryKey: ['client-detail'] }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);
            scheduleDebouncedSync(queryClient);
            setDialogOpen(false);
        } catch (err) {
            setFormError(
                err instanceof Error ? err.message : 'Failed to save record.',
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
                        {labels.clients}
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Instant directory search and quick-create — works even
                        offline.
                    </p>
                </div>

                <Button type="button" onClick={openCreateDialog}>
                    <Plus className="size-4" />
                    New {labels.client}
                </Button>
            </div>

            <div
                className={cn(
                    'grid gap-5',
                    selectedClientId && 'lg:grid-cols-[1fr_380px]',
                )}
            >
                <Card className="min-w-0">
                    <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                        <div>
                            <CardTitle className="text-base">
                                Directory ({clients.length})
                            </CardTitle>
                            <CardDescription>
                                Select a {labels.client.toLowerCase()} to view
                                alerts, balance, and history.
                            </CardDescription>
                        </div>
                        <div className="relative w-full sm:w-64">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder="Search name, phone, email..."
                                className="h-8 pl-8 text-xs"
                            />
                        </div>
                    </CardHeader>

                    <CardContent>
                        {clients.length === 0 ? (
                            <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                                <Users className="mb-3 size-8 text-muted-foreground" />
                                <p className="text-sm font-medium text-foreground">
                                    No {labels.clients.toLowerCase()} found
                                </p>
                                <p className="mt-1 max-w-md text-xs text-muted-foreground">
                                    Create a new {labels.client.toLowerCase()}{' '}
                                    locally or sync with your Folix server.
                                </p>
                            </div>
                        ) : (
                            <div className="divide-y divide-border rounded-xl border border-border">
                                {clients.map((client) => {
                                    const selected =
                                        selectedClientId === client.id;
                                    return (
                                        <button
                                            key={client.id}
                                            type="button"
                                            onClick={() =>
                                                setSelectedClientId(client.id)
                                            }
                                            className={cn(
                                                'flex w-full flex-col gap-1.5 p-3.5 text-left transition-colors hover:bg-muted/40 sm:flex-row sm:items-center sm:justify-between',
                                                selected && 'bg-accent/50',
                                            )}
                                        >
                                            <div className="min-w-0 space-y-1">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-semibold text-foreground">
                                                        {client.fullName}
                                                    </span>
                                                    {client.pinnedAlert && (
                                                        <Badge variant="tagWarning">
                                                            <AlertTriangle className="size-3" />
                                                            Alert
                                                        </Badge>
                                                    )}
                                                    {client.syncState ===
                                                        'pending' && (
                                                        <Badge variant="tag">
                                                            <Clock className="size-3" />
                                                            Pending
                                                        </Badge>
                                                    )}
                                                </div>
                                                <div className="flex flex-wrap gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                                                    {client.phone && (
                                                        <span>
                                                            {client.phone}
                                                        </span>
                                                    )}
                                                    {client.email && (
                                                        <span>
                                                            {client.email}
                                                        </span>
                                                    )}
                                                </div>
                                            </div>

                                            <div className="flex shrink-0 items-center gap-2">
                                                <Badge variant="tag">
                                                    {client.serviceRecordsCount}{' '}
                                                    {client.serviceRecordsCount ===
                                                    1
                                                        ? 'visit'
                                                        : 'visits'}
                                                </Badge>
                                                {client.balanceDueCentavos >
                                                    0 && (
                                                    <Badge variant="warning">
                                                        Due{' '}
                                                        {formatPhpCentavos(
                                                            client.balanceDueCentavos,
                                                            currency,
                                                        )}
                                                    </Badge>
                                                )}
                                            </div>
                                        </button>
                                    );
                                })}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {selectedClientId && (
                    <Card className="h-fit">
                        <CardHeader className="flex flex-row items-start justify-between gap-2 pb-3">
                            <div className="min-w-0">
                                <CardTitle className="truncate text-lg">
                                    {detail?.client.fullName ?? 'Loading...'}
                                </CardTitle>
                                <CardDescription className="mt-1 space-y-1">
                                    {detail?.client.phone && (
                                        <span className="flex items-center gap-1.5 text-xs">
                                            <Phone className="size-3" />
                                            {detail.client.phone}
                                        </span>
                                    )}
                                    {detail?.client.email && (
                                        <span className="flex items-center gap-1.5 text-xs">
                                            <Mail className="size-3" />
                                            {detail.client.email}
                                        </span>
                                    )}
                                </CardDescription>
                            </div>

                            <div className="flex shrink-0 items-center gap-1">
                                {detail && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon-sm"
                                        title="Edit details"
                                        onClick={() =>
                                            openEditDialog(detail.client)
                                        }
                                    >
                                        <Pencil className="size-4" />
                                    </Button>
                                )}
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-sm"
                                    title="Close panel"
                                    onClick={() => setSelectedClientId(null)}
                                >
                                    <X className="size-4" />
                                </Button>
                            </div>
                        </CardHeader>

                        <CardContent className="space-y-4">
                            {detail?.client.pinnedAlert && (
                                <div className="flex items-start gap-2 rounded-xl border border-amber-600/25 bg-status-warning p-3 text-xs text-status-warning-foreground dark:border-amber-400/30">
                                    <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                                    <div>
                                        <p className="font-semibold">
                                            Pinned Alert
                                        </p>
                                        <p className="mt-0.5">
                                            {detail.client.pinnedAlert}
                                        </p>
                                    </div>
                                </div>
                            )}

                            <div className="rounded-xl border border-border bg-muted/40 p-3">
                                <p className="text-xs text-muted-foreground">
                                    Unpaid Balance
                                </p>
                                <p className="mt-1 font-mono text-xl font-bold tabular-nums">
                                    {formatPhpCentavos(
                                        detail?.balanceDueCentavos ?? 0,
                                        currency,
                                    )}
                                </p>
                            </div>

                            <div className="grid grid-cols-2 gap-2">
                                <Button asChild size="sm">
                                    <Link
                                        to={`/records?clientId=${encodeURIComponent(selectedClientId)}`}
                                    >
                                        <ClipboardList className="size-3.5" />
                                        Log {labels.serviceRecord}
                                    </Link>
                                </Button>
                                <Button asChild variant="outline" size="sm">
                                    <Link
                                        to={`/payments?clientId=${encodeURIComponent(selectedClientId)}`}
                                    >
                                        <CreditCard className="size-3.5" />
                                        Collect Pay
                                    </Link>
                                </Button>
                            </div>

                            <div className="space-y-2">
                                <p className="text-xs font-semibold text-muted-foreground uppercase">
                                    Recent {labels.serviceRecords}
                                </p>
                                {!detail ||
                                detail.serviceRecords.length === 0 ? (
                                    <p className="text-xs text-muted-foreground">
                                        No service records logged yet.
                                    </p>
                                ) : (
                                    <div className="space-y-2">
                                        {detail.serviceRecords
                                            .slice(0, 5)
                                            .map((sr) => (
                                                <div
                                                    key={sr.id}
                                                    className="rounded-lg border border-border bg-background/60 p-2.5 text-xs"
                                                >
                                                    <div className="flex items-center justify-between gap-2">
                                                        <span className="truncate font-medium">
                                                            {sr.serviceName}
                                                        </span>
                                                        <span className="font-mono font-semibold tabular-nums">
                                                            {formatPhpCentavos(
                                                                sr.netPayableCentavos,
                                                                currency,
                                                            )}
                                                        </span>
                                                    </div>
                                                    <div className="mt-1 flex items-center justify-between text-[11px] text-muted-foreground">
                                                        <span>
                                                            {new Date(
                                                                sr.recordedAt,
                                                            ).toLocaleDateString()}
                                                        </span>
                                                        {sr.remainingBalanceCentavos >
                                                        0 ? (
                                                            <span className="font-medium text-amber-600 dark:text-amber-400">
                                                                Bal:{' '}
                                                                {formatPhpCentavos(
                                                                    sr.remainingBalanceCentavos,
                                                                    currency,
                                                                )}
                                                            </span>
                                                        ) : (
                                                            <span className="font-medium text-emerald-600 dark:text-emerald-400">
                                                                Settled
                                                            </span>
                                                        )}
                                                    </div>
                                                </div>
                                            ))}
                                    </div>
                                )}
                            </div>

                            <div className="space-y-2">
                                <p className="text-xs font-semibold text-muted-foreground uppercase">
                                    Recent Payments
                                </p>
                                {!detail || detail.payments.length === 0 ? (
                                    <p className="text-xs text-muted-foreground">
                                        No payments recorded yet.
                                    </p>
                                ) : (
                                    <div className="space-y-2">
                                        {detail.payments
                                            .slice(0, 5)
                                            .map((p) => (
                                                <div
                                                    key={p.id}
                                                    className="flex items-center justify-between rounded-lg border border-border bg-background/60 p-2.5 text-xs"
                                                >
                                                    <div className="min-w-0">
                                                        <p className="truncate font-mono text-[11px] font-medium">
                                                            {p.officialReceiptNo ??
                                                                p.provisionalReceiptNo ??
                                                                p.method}
                                                        </p>
                                                        <p className="text-[11px] text-muted-foreground">
                                                            {p.method} ·{' '}
                                                            {new Date(
                                                                p.paidAt,
                                                            ).toLocaleDateString()}
                                                        </p>
                                                    </div>
                                                    <span className="font-mono font-semibold tabular-nums">
                                                        {formatPhpCentavos(
                                                            p.amountCentavos,
                                                            p.currency,
                                                        )}
                                                    </span>
                                                </div>
                                            ))}
                                    </div>
                                )}
                            </div>
                        </CardContent>
                    </Card>
                )}
            </div>

            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent className="sm:max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {editingClient
                                ? `Edit ${labels.client}`
                                : `New ${labels.client}`}
                        </DialogTitle>
                        <DialogDescription>
                            Saves locally right away and syncs automatically
                            when online.
                        </DialogDescription>
                    </DialogHeader>

                    <form className="space-y-4" onSubmit={handleSubmit}>
                        <div className="space-y-1.5">
                            <Label htmlFor="client-name">Full Name</Label>
                            <Input
                                id="client-name"
                                value={fullName}
                                onChange={(e) => setFullName(e.target.value)}
                                placeholder="Juan Dela Cruz"
                                required
                            />
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="client-phone">Phone</Label>
                                <Input
                                    id="client-phone"
                                    value={phone}
                                    onChange={(e) => setPhone(e.target.value)}
                                    placeholder="0917-555-0100"
                                />
                            </div>
                            <div className="space-y-1.5">
                                <Label htmlFor="client-email">Email</Label>
                                <Input
                                    id="client-email"
                                    type="email"
                                    value={email}
                                    onChange={(e) => setEmail(e.target.value)}
                                    placeholder="name@example.com"
                                />
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="client-alert">
                                Pinned Alert (optional)
                            </Label>
                            <Textarea
                                id="client-alert"
                                value={pinnedAlert}
                                onChange={(e) => setPinnedAlert(e.target.value)}
                                placeholder="Allergies, VIP notes, or urgent reminders..."
                                rows={2}
                            />
                        </div>

                        {formError && (
                            <p
                                role="alert"
                                className="rounded-lg border border-red-600/20 bg-status-danger px-3 py-2 text-xs text-status-danger-foreground"
                            >
                                {formError}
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
                            <Button type="submit" disabled={saving}>
                                {saving
                                    ? 'Saving...'
                                    : editingClient
                                      ? 'Save Changes'
                                      : `Create ${labels.client}`}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}

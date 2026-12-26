import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
    CalendarClock,
    ChevronLeft,
    ChevronRight,
    ClipboardList,
    Clock,
    CreditCard,
    Plus,
    Search,
    UserPlus,
    XCircle,
} from 'lucide-react';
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
import { scheduleDebouncedSync } from '@/lib/sync-engine';
import {
    createAppointmentLocal,
    createClientLocal,
    listAppointments,
    listClients,
    updateAppointmentStatusLocal,
} from '@/lib/tauri-db';
import { cn } from '@/lib/utils';
import type { AppointmentRecord, AppointmentStatus } from '@/types/folix';

const STATUS_FILTERS: { value: string; label: string }[] = [
    { value: 'all', label: 'All' },
    { value: 'scheduled', label: 'Scheduled' },
    { value: 'checked_in', label: 'Checked In' },
    { value: 'in_progress', label: 'In Progress' },
    { value: 'completed', label: 'Completed' },
    { value: 'cancelled', label: 'Cancelled' },
    { value: 'no_show', label: 'No-Show' },
];

function todayDateString(): string {
    const now = new Date();
    const y = now.getFullYear();
    const m = String(now.getMonth() + 1).padStart(2, '0');
    const d = String(now.getDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

function shiftDate(dateStr: string, days: number): string {
    const [y, m, d] = dateStr.split('-').map(Number);
    const dt = new Date(y, m - 1, d);
    dt.setDate(dt.getDate() + days);
    const ny = dt.getFullYear();
    const nm = String(dt.getMonth() + 1).padStart(2, '0');
    const nd = String(dt.getDate()).padStart(2, '0');
    return `${ny}-${nm}-${nd}`;
}

function formatTime(iso: string): string {
    const dt = new Date(iso);
    if (Number.isNaN(dt.getTime())) {
        return iso;
    }
    return dt.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
}

function statusBadge(status: string) {
    switch (status) {
        case 'scheduled':
            return { variant: 'info' as const, label: 'Scheduled' };
        case 'checked_in':
            return { variant: 'warning' as const, label: 'Checked In' };
        case 'in_progress':
            return { variant: 'tagAccent' as const, label: 'In Progress' };
        case 'completed':
            return { variant: 'success' as const, label: 'Completed' };
        case 'cancelled':
            return { variant: 'danger' as const, label: 'Cancelled' };
        case 'no_show':
            return { variant: 'danger' as const, label: 'No-Show' };
        default:
            return { variant: 'secondary' as const, label: status };
    }
}

function nextStatusAction(
    status: string,
): { status: AppointmentStatus; label: string } | null {
    switch (status) {
        case 'scheduled':
            return { status: 'checked_in', label: 'Check In' };
        case 'checked_in':
            return { status: 'in_progress', label: 'Start' };
        case 'in_progress':
            return { status: 'completed', label: 'Complete' };
        default:
            return null;
    }
}

const SELECT_CLASS =
    'flex h-9 w-full rounded-lg border border-input bg-card px-3 text-sm text-foreground shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30';

export function FrontDeskPage() {
    const queryClient = useQueryClient();
    const [searchParams, setSearchParams] = useSearchParams();
    const { labels } = useTerminology();
    const workspaceQuery = useWorkspaceSnapshot();
    const providers = workspaceQuery.data?.providers ?? [];
    const services = workspaceQuery.data?.services ?? [];

    const [selectedDate, setSelectedDate] = useState(todayDateString);
    const [search, setSearch] = useState('');
    const [statusFilter, setStatusFilter] = useState('all');
    const [dialogOpen, setDialogOpen] = useState(false);

    // Form state
    const [appointmentType, setAppointmentType] = useState<
        'walk_in' | 'scheduled'
    >('walk_in');
    const [createNewClient, setCreateNewClient] = useState(false);
    const [clientId, setClientId] = useState('');
    const [newClientName, setNewClientName] = useState('');
    const [newClientPhone, setNewClientPhone] = useState('');
    const [serviceId, setServiceId] = useState('');
    const [providerId, setProviderId] = useState('');
    const [title, setTitle] = useState('');
    const [timeValue, setTimeValue] = useState('09:00');
    const [notes, setNotes] = useState('');
    const [formError, setFormError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    const appointmentsQuery = useQuery({
        queryKey: ['appointments', selectedDate, search, statusFilter],
        queryFn: () =>
            listAppointments({
                datePrefix: selectedDate,
                search: search || undefined,
                status: statusFilter,
            }),
    });

    const clientsQuery = useQuery({
        queryKey: ['clients', ''],
        queryFn: () => listClients(),
    });

    const appointments = useMemo(
        () => appointmentsQuery.data ?? [],
        [appointmentsQuery.data],
    );
    const clients = clientsQuery.data ?? [];

    const stats = useMemo(() => {
        const scheduled = appointments.filter(
            (a) => a.status === 'scheduled',
        ).length;
        const active = appointments.filter(
            (a) => a.status === 'checked_in' || a.status === 'in_progress',
        ).length;
        const walkIns = appointments.filter(
            (a) => a.appointmentType === 'walk_in',
        ).length;
        return { scheduled, active, walkIns };
    }, [appointments]);

    function resetDialog(type: 'walk_in' | 'scheduled' = 'walk_in') {
        const now = new Date();
        const hh = String(now.getHours()).padStart(2, '0');
        const mm = String(now.getMinutes()).padStart(2, '0');
        setAppointmentType(type);
        setCreateNewClient(clients.length === 0);
        setClientId(clients[0]?.id ?? '');
        setNewClientName('');
        setNewClientPhone('');
        setServiceId('');
        setProviderId('');
        setTitle('');
        setTimeValue(`${hh}:${mm}`);
        setNotes('');
        setFormError(null);
    }

    function openCreateDialog() {
        resetDialog('walk_in');
        setDialogOpen(true);
    }

    useEffect(() => {
        if (searchParams.get('newAppointment') === '1') {
            resetDialog('walk_in');
            setDialogOpen(true);
            setSearchParams({}, { replace: true });
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [searchParams, setSearchParams]);

    function handleServiceSelect(nextServiceId: string) {
        setServiceId(nextServiceId);
        const match = services.find((s) => s.id === nextServiceId);
        if (match && !title.trim()) {
            setTitle(match.name);
        }
    }

    async function handleCreateSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setFormError(null);
        setSaving(true);

        try {
            let resolvedClientId = clientId;
            let resolvedClientName: string | undefined;
            let resolvedClientPhone: string | undefined;

            if (createNewClient) {
                if (!newClientName.trim()) {
                    setFormError(
                        `Enter the ${labels.client.toLowerCase()} name.`,
                    );
                    setSaving(false);
                    return;
                }
                const createdClient = await createClientLocal({
                    fullName: newClientName.trim(),
                    phone: newClientPhone.trim() || null,
                });
                resolvedClientId = createdClient.id;
                resolvedClientName = createdClient.fullName;
                resolvedClientPhone = createdClient.phone ?? undefined;
            } else if (!resolvedClientId) {
                setFormError(
                    `Select a ${labels.client.toLowerCase()} or create a new one.`,
                );
                setSaving(false);
                return;
            }

            const scheduledIso = new Date(
                `${selectedDate}T${timeValue || '09:00'}:00`,
            ).toISOString();

            await createAppointmentLocal({
                clientId: resolvedClientId,
                clientName: resolvedClientName,
                clientPhone: resolvedClientPhone,
                providerId: providerId || null,
                serviceId: serviceId || null,
                title: title.trim() || 'Visit',
                scheduledAt: scheduledIso,
                appointmentType,
                notes: notes.trim() || null,
            });

            await Promise.all([
                queryClient.invalidateQueries({ queryKey: ['appointments'] }),
                queryClient.invalidateQueries({ queryKey: ['clients'] }),
                queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
                queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
            ]);
            scheduleDebouncedSync(queryClient);
            setDialogOpen(false);
        } catch (err) {
            setFormError(
                err instanceof Error
                    ? err.message
                    : 'Failed to create appointment.',
            );
        } finally {
            setSaving(false);
        }
    }

    async function handleStatusChange(
        appointment: AppointmentRecord,
        nextStatus: AppointmentStatus,
    ) {
        await updateAppointmentStatusLocal({
            id: appointment.id,
            status: nextStatus,
        });
        await Promise.all([
            queryClient.invalidateQueries({ queryKey: ['appointments'] }),
            queryClient.invalidateQueries({ queryKey: ['sync-outbox'] }),
            queryClient.invalidateQueries({ queryKey: ['app-bootstrap'] }),
        ]);
        scheduleDebouncedSync(queryClient);
    }

    const isToday = selectedDate === todayDateString();

    return (
        <div className="space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Front Desk Queue
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Today&apos;s schedule and walk-ins — works even offline.
                    </p>
                </div>

                <Button type="button" onClick={openCreateDialog}>
                    <Plus className="size-4" />
                    New Appointment / Walk-In
                </Button>
            </div>

            <div className="grid gap-3 sm:grid-cols-3">
                <Card className="gap-2 py-4">
                    <CardHeader className="px-5">
                        <CardDescription>Scheduled</CardDescription>
                        <CardTitle className="flex items-center gap-2 text-2xl tabular-nums">
                            <CalendarClock className="size-5 text-primary" />
                            {stats.scheduled}
                        </CardTitle>
                    </CardHeader>
                </Card>

                <Card className="gap-2 py-4">
                    <CardHeader className="px-5">
                        <CardDescription>Checked In / Active</CardDescription>
                        <CardTitle className="flex items-center gap-2 text-2xl tabular-nums">
                            <Clock className="size-5 text-amber-500" />
                            {stats.active}
                        </CardTitle>
                    </CardHeader>
                </Card>

                <Card className="gap-2 py-4">
                    <CardHeader className="px-5">
                        <CardDescription>Walk-Ins</CardDescription>
                        <CardTitle className="flex items-center gap-2 text-2xl tabular-nums">
                            <UserPlus className="size-5 text-primary" />
                            {stats.walkIns}
                        </CardTitle>
                    </CardHeader>
                </Card>
            </div>

            <Card>
                <CardHeader className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="flex items-center gap-1.5">
                            <Button
                                type="button"
                                variant="outline"
                                size="icon-sm"
                                aria-label="Previous day"
                                onClick={() =>
                                    setSelectedDate((d) => shiftDate(d, -1))
                                }
                            >
                                <ChevronLeft className="size-4" />
                            </Button>
                            <Button
                                type="button"
                                variant={isToday ? 'default' : 'outline'}
                                size="sm"
                                onClick={() =>
                                    setSelectedDate(todayDateString())
                                }
                            >
                                Today
                            </Button>
                            <Button
                                type="button"
                                variant="outline"
                                size="icon-sm"
                                aria-label="Next day"
                                onClick={() =>
                                    setSelectedDate((d) => shiftDate(d, 1))
                                }
                            >
                                <ChevronRight className="size-4" />
                            </Button>
                            <Input
                                type="date"
                                value={selectedDate}
                                onChange={(e) =>
                                    setSelectedDate(e.target.value)
                                }
                                className="ml-1 h-8 w-auto text-xs"
                            />
                        </div>

                        <div className="relative w-full sm:w-64">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={`Search ${labels.client.toLowerCase()} or visit...`}
                                className="h-8 pl-8 text-xs"
                            />
                        </div>
                    </div>

                    <div className="flex flex-wrap gap-1.5">
                        {STATUS_FILTERS.map((f) => (
                            <Button
                                key={f.value}
                                type="button"
                                size="xs"
                                variant={
                                    statusFilter === f.value
                                        ? 'default'
                                        : 'outline'
                                }
                                onClick={() => setStatusFilter(f.value)}
                            >
                                {f.label}
                            </Button>
                        ))}
                    </div>
                </CardHeader>

                <CardContent>
                    {appointments.length === 0 ? (
                        <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                            <CalendarClock className="mb-3 size-8 text-muted-foreground" />
                            <p className="text-sm font-medium text-foreground">
                                No appointments for {selectedDate}
                            </p>
                            <p className="mt-1 max-w-md text-xs text-muted-foreground">
                                Add a walk-in or scheduled appointment locally.
                                It will appear immediately and sync when online.
                            </p>
                        </div>
                    ) : (
                        <div className="divide-y divide-border rounded-xl border border-border">
                            {appointments.map((appt) => {
                                const badge = statusBadge(appt.status);
                                const nextAction = nextStatusAction(
                                    appt.status,
                                );
                                const isActive =
                                    appt.status === 'scheduled' ||
                                    appt.status === 'checked_in' ||
                                    appt.status === 'in_progress';

                                return (
                                    <div
                                        key={appt.id}
                                        className="flex flex-col gap-3 p-4 transition-colors hover:bg-muted/30 lg:flex-row lg:items-center lg:justify-between"
                                    >
                                        <div className="min-w-0 space-y-1.5">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-mono text-xs font-semibold text-muted-foreground tabular-nums">
                                                    {formatTime(
                                                        appt.scheduledAt,
                                                    )}
                                                </span>
                                                <span className="font-semibold text-foreground">
                                                    {appt.clientName ||
                                                        labels.client}
                                                </span>
                                                <Badge variant={badge.variant}>
                                                    {badge.label}
                                                </Badge>
                                                <Badge variant="tag">
                                                    {appt.appointmentType ===
                                                    'walk_in'
                                                        ? 'Walk-In'
                                                        : 'Booked'}
                                                </Badge>
                                                {appt.syncState ===
                                                    'pending' && (
                                                    <Badge variant="tagWarning">
                                                        <Clock className="size-3" />
                                                        Pending sync
                                                    </Badge>
                                                )}
                                                {appt.syncState ===
                                                    'conflict' && (
                                                    <Badge variant="danger">
                                                        Conflict
                                                    </Badge>
                                                )}
                                            </div>

                                            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                                                <span className="font-medium text-foreground/85">
                                                    {appt.title}
                                                </span>
                                                {appt.providerName && (
                                                    <Badge variant="tag">
                                                        {appt.providerName}
                                                    </Badge>
                                                )}
                                                {appt.clientPhone && (
                                                    <span>
                                                        {appt.clientPhone}
                                                    </span>
                                                )}
                                                {appt.notes && (
                                                    <span className="truncate italic">
                                                        {appt.notes}
                                                    </span>
                                                )}
                                            </div>
                                        </div>

                                        <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                            {nextAction && (
                                                <Button
                                                    type="button"
                                                    size="xs"
                                                    onClick={() =>
                                                        void handleStatusChange(
                                                            appt,
                                                            nextAction.status,
                                                        )
                                                    }
                                                >
                                                    {nextAction.label}
                                                </Button>
                                            )}

                                            <Button
                                                asChild
                                                variant="outline"
                                                size="xs"
                                            >
                                                <Link
                                                    to={`/records?clientId=${encodeURIComponent(appt.clientId)}&appointmentId=${encodeURIComponent(appt.id)}`}
                                                >
                                                    <ClipboardList className="size-3" />
                                                    Log {labels.serviceRecord}
                                                </Link>
                                            </Button>

                                            <Button
                                                asChild
                                                variant="outline"
                                                size="xs"
                                            >
                                                <Link
                                                    to={`/payments?clientId=${encodeURIComponent(appt.clientId)}`}
                                                >
                                                    <CreditCard className="size-3" />
                                                    Pay
                                                </Link>
                                            </Button>

                                            {isActive && (
                                                <>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="xs"
                                                        className="text-muted-foreground hover:text-destructive"
                                                        onClick={() =>
                                                            void handleStatusChange(
                                                                appt,
                                                                'no_show',
                                                            )
                                                        }
                                                    >
                                                        No-Show
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon-sm"
                                                        className="text-muted-foreground hover:text-destructive"
                                                        title="Cancel appointment"
                                                        onClick={() =>
                                                            void handleStatusChange(
                                                                appt,
                                                                'cancelled',
                                                            )
                                                        }
                                                    >
                                                        <XCircle className="size-4" />
                                                    </Button>
                                                </>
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
                <DialogContent className="sm:max-w-lg">
                    <DialogHeader>
                        <DialogTitle>New Appointment / Walk-In</DialogTitle>
                        <DialogDescription>
                            Saves locally right away and syncs automatically
                            when online.
                        </DialogDescription>
                    </DialogHeader>

                    <form className="space-y-4" onSubmit={handleCreateSubmit}>
                        <div className="grid grid-cols-2 gap-2">
                            <Button
                                type="button"
                                variant={
                                    appointmentType === 'walk_in'
                                        ? 'default'
                                        : 'outline'
                                }
                                size="sm"
                                onClick={() => setAppointmentType('walk_in')}
                            >
                                Walk-In
                            </Button>
                            <Button
                                type="button"
                                variant={
                                    appointmentType === 'scheduled'
                                        ? 'default'
                                        : 'outline'
                                }
                                size="sm"
                                onClick={() => setAppointmentType('scheduled')}
                            >
                                Scheduled
                            </Button>
                        </div>

                        <div className="space-y-2">
                            <div className="flex items-center justify-between">
                                <Label>{labels.client}</Label>
                                <Button
                                    type="button"
                                    variant="link"
                                    size="xs"
                                    onClick={() =>
                                        setCreateNewClient((prev) => !prev)
                                    }
                                >
                                    {createNewClient
                                        ? `Select existing ${labels.client.toLowerCase()}`
                                        : `+ Quick-create new ${labels.client.toLowerCase()}`}
                                </Button>
                            </div>

                            {createNewClient ? (
                                <div className="grid gap-2 sm:grid-cols-2">
                                    <Input
                                        placeholder="Full name *"
                                        value={newClientName}
                                        onChange={(e) =>
                                            setNewClientName(e.target.value)
                                        }
                                        required
                                    />
                                    <Input
                                        placeholder="Phone (optional)"
                                        value={newClientPhone}
                                        onChange={(e) =>
                                            setNewClientPhone(e.target.value)
                                        }
                                    />
                                </div>
                            ) : (
                                <select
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
                                            {c.phone ? ` (${c.phone})` : ''}
                                        </option>
                                    ))}
                                </select>
                            )}
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="appt-service">
                                    Catalog Service (optional)
                                </Label>
                                <select
                                    id="appt-service"
                                    className={SELECT_CLASS}
                                    value={serviceId}
                                    onChange={(e) =>
                                        handleServiceSelect(e.target.value)
                                    }
                                >
                                    <option value="">None</option>
                                    {services.map((s) => (
                                        <option key={s.id} value={s.id}>
                                            {s.name}
                                        </option>
                                    ))}
                                </select>
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="appt-provider">
                                    {labels.provider} (optional)
                                </Label>
                                <select
                                    id="appt-provider"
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

                        <div className="grid gap-3 sm:grid-cols-3">
                            <div className="space-y-1.5 sm:col-span-2">
                                <Label htmlFor="appt-title">Visit Title</Label>
                                <Input
                                    id="appt-title"
                                    value={title}
                                    onChange={(e) => setTitle(e.target.value)}
                                    placeholder="Consultation, Cleaning..."
                                    required
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="appt-time">Time</Label>
                                <Input
                                    id="appt-time"
                                    type="time"
                                    value={timeValue}
                                    onChange={(e) =>
                                        setTimeValue(e.target.value)
                                    }
                                    required
                                />
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="appt-notes">Notes (optional)</Label>
                            <Textarea
                                id="appt-notes"
                                value={notes}
                                onChange={(e) => setNotes(e.target.value)}
                                placeholder="Brief front-desk note..."
                                rows={2}
                            />
                        </div>

                        {formError && (
                            <p
                                role="alert"
                                className={cn(
                                    'rounded-lg border border-red-600/20 bg-status-danger px-3 py-2 text-xs text-status-danger-foreground',
                                )}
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
                                {saving ? 'Saving...' : 'Save Appointment'}
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}

import { save } from '@tauri-apps/plugin-dialog';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
    Check,
    Copy,
    Database,
    Download,
    Printer,
    RefreshCw,
    Save,
    ShieldCheck,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
    formatReceiptPaperTape,
    paperColumns,
    SAMPLE_RECEIPT_DOCUMENT,
} from '@/lib/receipt-builder';
import {
    exportLocalBackup,
    getDeviceSettings,
    getSupportDiagnostics,
    isTauriRuntime,
    saveDeviceSettings,
} from '@/lib/tauri-db';
import {
    listConnectedPrinters,
    printReceiptSilent,
    resolvePrinterTarget,
} from '@/lib/thermal-printer';
import { cn } from '@/lib/utils';
import { toast } from '@/stores/toast-store';
import {
    DEFAULT_DEVICE_SETTINGS,
    type DeviceSettings,
    type ThermalPrinterInfo,
} from '@/types/folix';

const SELECT_CLASS =
    'flex h-9 w-full rounded-lg border border-input bg-card px-3 text-sm text-foreground shadow-2xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30';

function defaultBackupFilename(): string {
    const now = new Date();
    const y = now.getFullYear();
    const m = String(now.getMonth() + 1).padStart(2, '0');
    const d = String(now.getDate()).padStart(2, '0');
    const hh = String(now.getHours()).padStart(2, '0');
    const mm = String(now.getMinutes()).padStart(2, '0');
    return `folix-backup-${y}${m}${d}-${hh}${mm}.db`;
}

function formatBytes(bytes: number): string {
    if (bytes <= 0) {
        return '—';
    }
    if (bytes < 1024) {
        return `${bytes} B`;
    }
    if (bytes < 1024 * 1024) {
        return `${(bytes / 1024).toFixed(1)} KB`;
    }
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function DeviceSettingsPage() {
    const queryClient = useQueryClient();
    const [form, setForm] = useState<DeviceSettings>({
        ...DEFAULT_DEVICE_SETTINGS,
    });
    const [printers, setPrinters] = useState<ThermalPrinterInfo[]>([]);
    const [loadingPrinters, setLoadingPrinters] = useState(false);
    const [saving, setSaving] = useState(false);
    const [testingPrint, setTestingPrint] = useState(false);
    const [exporting, setExporting] = useState(false);
    const [copiedDiag, setCopiedDiag] = useState(false);

    const settingsQuery = useQuery({
        queryKey: ['device-settings'],
        queryFn: getDeviceSettings,
    });

    const diagnosticsQuery = useQuery({
        queryKey: ['support-diagnostics'],
        queryFn: getSupportDiagnostics,
    });

    useEffect(() => {
        if (settingsQuery.data) {
            setForm(settingsQuery.data);
        }
    }, [settingsQuery.data]);

    async function refreshPrinters() {
        setLoadingPrinters(true);
        try {
            const list = await listConnectedPrinters();
            setPrinters(list);
            if (list.length === 0 && isTauriRuntime()) {
                toast.info(
                    'No system printers found',
                    'Connect a USB printer or enter a network printer IP:9100 below.',
                );
            }
        } finally {
            setLoadingPrinters(false);
        }
    }

    useEffect(() => {
        void refreshPrinters();
    }, []);

    const previewTape = useMemo(
        () => formatReceiptPaperTape(SAMPLE_RECEIPT_DOCUMENT, form.paperWidth),
        [form.paperWidth],
    );

    const cols = paperColumns(form.paperWidth);
    const diagnostics = diagnosticsQuery.data;

    async function handleSaveSettings() {
        setSaving(true);
        try {
            await saveDeviceSettings(form);
            await queryClient.invalidateQueries({
                queryKey: ['device-settings'],
            });
            toast.success(
                'Device settings saved',
                'Stored locally on this machine (never synced).',
            );
        } catch (err) {
            toast.error(
                'Failed to save settings',
                err instanceof Error ? err.message : 'Unknown error',
            );
        } finally {
            setSaving(false);
        }
    }

    async function handleTestPrint() {
        const target = resolvePrinterTarget(form);
        if (!target) {
            toast.warning(
                'Select a printer first',
                'Choose an OS printer or enter a network address like 192.168.1.100:9100.',
            );
            return;
        }
        setTestingPrint(true);
        try {
            await printReceiptSilent(SAMPLE_RECEIPT_DOCUMENT, form, true);
            toast.success('Test print sent', `Target: ${target}`);
        } catch (err) {
            toast.error(
                'Test print failed',
                err instanceof Error ? err.message : String(err),
            );
        } finally {
            setTestingPrint(false);
        }
    }

    async function handleExportBackup() {
        if (!isTauriRuntime()) {
            toast.info(
                'Desktop app required',
                'Backup export is available inside the installed Folix Desktop app.',
            );
            return;
        }

        setExporting(true);
        try {
            const destPath = await save({
                defaultPath: defaultBackupFilename(),
                filters: [{ name: 'SQLite Database', extensions: ['db'] }],
            });
            if (!destPath) {
                return;
            }
            const savedPath = await exportLocalBackup(destPath);
            toast.success('Local backup saved', savedPath);
        } catch (err) {
            toast.error(
                'Backup failed',
                err instanceof Error ? err.message : String(err),
            );
        } finally {
            setExporting(false);
        }
    }

    async function handleCopyDiagnostics() {
        if (!diagnostics) {
            return;
        }
        await navigator.clipboard.writeText(
            JSON.stringify(diagnostics, null, 2),
        );
        setCopiedDiag(true);
        toast.success(
            'Diagnostics copied',
            'Redacted — no tokens or client information included.',
        );
        window.setTimeout(() => setCopiedDiag(false), 1800);
    }

    return (
        <div className="space-y-6">
            <div>
                <h2 className="text-xl font-semibold tracking-tight">
                    Device &amp; Hardware
                </h2>
                <p className="text-sm text-muted-foreground">
                    Per-machine receipt printer, backup, and support settings —
                    saved only on this computer.
                </p>
            </div>

            <div className="grid gap-5 lg:grid-cols-[1fr_auto]">
                <Card className="min-w-0">
                    <CardHeader>
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Printer className="size-4 text-primary" />
                                Receipt Printing
                            </CardTitle>
                            <Badge variant="tag">Local Only</Badge>
                        </div>
                        <CardDescription>
                            Choose between the system print dialog or silent
                            1-click ESC/POS thermal printing.
                        </CardDescription>
                    </CardHeader>

                    <CardContent className="space-y-4">
                        <div className="grid grid-cols-2 gap-2">
                            <Button
                                type="button"
                                variant={
                                    form.printMode === 'system'
                                        ? 'default'
                                        : 'outline'
                                }
                                size="sm"
                                onClick={() =>
                                    setForm((f) => ({
                                        ...f,
                                        printMode: 'system',
                                    }))
                                }
                            >
                                System Print Dialog
                            </Button>
                            <Button
                                type="button"
                                variant={
                                    form.printMode === 'thermal'
                                        ? 'default'
                                        : 'outline'
                                }
                                size="sm"
                                onClick={() =>
                                    setForm((f) => ({
                                        ...f,
                                        printMode: 'thermal',
                                    }))
                                }
                            >
                                Direct Silent Thermal
                            </Button>
                        </div>

                        <div className="space-y-3 rounded-xl border border-border bg-muted/30 p-4">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <Label className="text-xs font-semibold uppercase">
                                    Thermal Printer Target
                                </Label>
                                <label className="flex items-center gap-2 text-xs text-muted-foreground">
                                    <input
                                        type="checkbox"
                                        checked={form.useManualNetwork}
                                        onChange={(e) =>
                                            setForm((f) => ({
                                                ...f,
                                                useManualNetwork:
                                                    e.target.checked,
                                            }))
                                        }
                                        className="rounded border-input accent-primary"
                                    />
                                    Manual Network IP:9100
                                </label>
                            </div>

                            {form.useManualNetwork ? (
                                <div className="space-y-1.5">
                                    <Label htmlFor="network-printer-addr">
                                        Network Address (host:port)
                                    </Label>
                                    <Input
                                        id="network-printer-addr"
                                        value={form.manualNetworkAddress}
                                        onChange={(e) =>
                                            setForm((f) => ({
                                                ...f,
                                                manualNetworkAddress:
                                                    e.target.value,
                                            }))
                                        }
                                        placeholder="192.168.1.100:9100"
                                        className="font-mono text-xs"
                                    />
                                </div>
                            ) : (
                                <div className="flex items-center gap-2">
                                    <select
                                        className={SELECT_CLASS}
                                        value={form.printerTarget}
                                        onChange={(e) =>
                                            setForm((f) => ({
                                                ...f,
                                                printerTarget: e.target.value,
                                            }))
                                        }
                                    >
                                        <option value="">
                                            Select connected printer...
                                        </option>
                                        {printers.map((p) => (
                                            <option
                                                key={p.identifier}
                                                value={p.name}
                                            >
                                                {p.name} ({p.interface_type} ·{' '}
                                                {p.status})
                                            </option>
                                        ))}
                                    </select>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="icon"
                                        onClick={() => void refreshPrinters()}
                                        title="Refresh connected printers"
                                        aria-label="Refresh connected printers"
                                    >
                                        <RefreshCw
                                            className={cn(
                                                'size-4',
                                                loadingPrinters &&
                                                    'animate-spin',
                                            )}
                                        />
                                    </Button>
                                </div>
                            )}

                            <div className="space-y-1.5 pt-1">
                                <Label>Paper Width</Label>
                                <div className="grid grid-cols-2 gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant={
                                            form.paperWidth === '58mm'
                                                ? 'default'
                                                : 'outline'
                                        }
                                        onClick={() =>
                                            setForm((f) => ({
                                                ...f,
                                                paperWidth: '58mm',
                                            }))
                                        }
                                    >
                                        58mm (32 chars/line)
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant={
                                            form.paperWidth === '80mm'
                                                ? 'default'
                                                : 'outline'
                                        }
                                        onClick={() =>
                                            setForm((f) => ({
                                                ...f,
                                                paperWidth: '80mm',
                                            }))
                                        }
                                    >
                                        80mm (48 chars/line)
                                    </Button>
                                </div>
                            </div>

                            <div className="grid gap-2 pt-2 text-xs sm:grid-cols-3">
                                <label className="flex items-center gap-2">
                                    <input
                                        type="checkbox"
                                        checked={form.autoCut}
                                        onChange={(e) =>
                                            setForm((f) => ({
                                                ...f,
                                                autoCut: e.target.checked,
                                            }))
                                        }
                                        className="rounded border-input accent-primary"
                                    />
                                    Auto-cut paper
                                </label>
                                <label className="flex items-center gap-2">
                                    <input
                                        type="checkbox"
                                        checked={form.beepOnPrint}
                                        onChange={(e) =>
                                            setForm((f) => ({
                                                ...f,
                                                beepOnPrint: e.target.checked,
                                            }))
                                        }
                                        className="rounded border-input accent-primary"
                                    />
                                    Beep on print
                                </label>
                                <label className="flex items-center gap-2">
                                    <input
                                        type="checkbox"
                                        checked={form.openCashDrawerOnCash}
                                        onChange={(e) =>
                                            setForm((f) => ({
                                                ...f,
                                                openCashDrawerOnCash:
                                                    e.target.checked,
                                            }))
                                        }
                                        className="rounded border-input accent-primary"
                                    />
                                    Open drawer on Cash
                                </label>
                            </div>
                        </div>

                        <div className="flex flex-wrap items-center gap-2">
                            <Button
                                type="button"
                                disabled={saving}
                                onClick={() => void handleSaveSettings()}
                            >
                                <Save className="size-4" />
                                {saving ? 'Saving...' : 'Save Settings'}
                            </Button>
                            <Button
                                type="button"
                                variant="outline"
                                disabled={testingPrint}
                                onClick={() => void handleTestPrint()}
                            >
                                <Printer className="size-4" />
                                {testingPrint ? 'Printing...' : 'Test Print'}
                            </Button>
                        </div>
                    </CardContent>
                </Card>

                <Card className="h-fit">
                    <CardHeader className="pb-3">
                        <div className="flex items-center justify-between gap-2">
                            <CardTitle className="text-base">
                                Live Thermal Preview
                            </CardTitle>
                            <Badge variant="tagAccent">
                                {cols} chars · {form.paperWidth}
                            </Badge>
                        </div>
                        <CardDescription>
                            Pure ASCII (`PHP `) output prevents garbled glyphs
                            on budget printers.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <div className="mx-auto w-fit rounded-lg border border-slate-300 bg-white p-4 text-slate-900 shadow-inner">
                            <pre
                                className="overflow-x-auto font-mono text-[11px] leading-[1.35] whitespace-pre"
                                style={{ width: `${cols}ch` }}
                            >
                                {previewTape}
                            </pre>
                        </div>
                    </CardContent>
                </Card>
            </div>

            <div className="grid gap-5 lg:grid-cols-2">
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Database className="size-4 text-primary" />
                            Local Database Backup
                        </CardTitle>
                        <CardDescription>
                            Export a safe, consistent snapshot of your offline
                            data to another folder or drive.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <Button
                            type="button"
                            variant="outline"
                            disabled={exporting}
                            onClick={() => void handleExportBackup()}
                        >
                            <Download className="size-4" />
                            {exporting
                                ? 'Exporting...'
                                : 'Export Local Backup (.db)'}
                        </Button>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <div className="flex items-center justify-between gap-2">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <ShieldCheck className="size-4 text-primary" />
                                Support Diagnostics
                            </CardTitle>
                            <Button
                                type="button"
                                variant="outline"
                                size="xs"
                                disabled={!diagnostics}
                                onClick={() => void handleCopyDiagnostics()}
                            >
                                {copiedDiag ? (
                                    <Check className="size-3.5 text-primary" />
                                ) : (
                                    <Copy className="size-3.5" />
                                )}
                                Copy Diagnostics
                            </Button>
                        </div>
                        <CardDescription>
                            Redacted snapshot — excludes sign-in tokens and all
                            client records.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-xs">
                            <div>
                                <dt className="text-muted-foreground">
                                    App Version
                                </dt>
                                <dd className="font-mono font-medium">
                                    v{diagnostics?.appVersion ?? '—'}
                                </dd>
                            </div>
                            <div>
                                <dt className="text-muted-foreground">
                                    Platform
                                </dt>
                                <dd className="font-mono font-medium">
                                    {diagnostics
                                        ? `${diagnostics.os}/${diagnostics.arch}`
                                        : '—'}
                                </dd>
                            </div>
                            <div>
                                <dt className="text-muted-foreground">
                                    Database Size
                                </dt>
                                <dd className="font-mono font-medium">
                                    {diagnostics
                                        ? formatBytes(diagnostics.dbSizeBytes)
                                        : '—'}
                                </dd>
                            </div>
                            <div>
                                <dt className="text-muted-foreground">
                                    Schema Version
                                </dt>
                                <dd className="font-mono font-medium">
                                    v{diagnostics?.schemaVersion ?? '—'}
                                </dd>
                            </div>
                            <div className="col-span-2">
                                <dt className="text-muted-foreground">
                                    Server Host
                                </dt>
                                <dd className="truncate font-mono font-medium">
                                    {diagnostics?.apiHost ?? '—'}
                                </dd>
                            </div>
                            <div className="col-span-2">
                                <dt className="text-muted-foreground">
                                    Device UUID
                                </dt>
                                <dd className="truncate font-mono text-[11px]">
                                    {diagnostics?.deviceId ?? '—'}
                                </dd>
                            </div>
                            <div className="col-span-2 flex flex-wrap gap-2 pt-1">
                                <Badge variant="info">
                                    Pending:{' '}
                                    {diagnostics?.pendingOutboxCount ?? 0}
                                </Badge>
                                <Badge variant="warning">
                                    Failed:{' '}
                                    {diagnostics?.failedOutboxCount ?? 0}
                                </Badge>
                                <Badge variant="danger">
                                    Conflicts:{' '}
                                    {diagnostics?.conflictOutboxCount ?? 0}
                                </Badge>
                            </div>
                        </dl>
                    </CardContent>
                </Card>
            </div>
        </div>
    );
}

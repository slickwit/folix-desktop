import { Badge } from '@/components/ui/badge';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { useTerminology } from '@/hooks/use-workspace';

type ShortcutsDialogProps = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
};

export function ShortcutsDialog({ open, onOpenChange }: ShortcutsDialogProps) {
    const { labels, enabledModules } = useTerminology();
    const retailInventoryActive = enabledModules.includes('retail_inventory');
    const counterCheckoutActive = enabledModules.includes('counter_checkout');

    const groups = [
        {
            title: 'Navigation',
            rows: [
                { keys: 'Ctrl / Cmd + K', label: 'Open Command Palette' },
                { keys: 'Alt + 1', label: 'Front Desk' },
                { keys: 'Alt + 2', label: labels.clients },
                { keys: 'Alt + 3', label: labels.serviceRecords },
                { keys: 'Alt + 4', label: 'Payments' },
                { keys: 'Alt + 5', label: 'Sync Queue' },
                ...(retailInventoryActive
                    ? [{ keys: 'Alt + 6', label: 'Inventory' }]
                    : []),
                ...(counterCheckoutActive
                    ? [{ keys: 'Alt + 7', label: 'Counter Checkout' }]
                    : []),
            ],
        },
        {
            title: 'Quick Actions',
            rows: [
                {
                    keys: 'Ctrl / Cmd + Shift + N',
                    label: 'New Appointment / Walk-In',
                },
                { keys: 'Ctrl / Cmd + Shift + P', label: 'Collect Payment' },
                { keys: 'Ctrl / Cmd + Shift + S', label: 'Sync Now' },
                { keys: '?', label: 'Show Keyboard Shortcuts' },
            ],
        },
    ];

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Keyboard Shortcuts</DialogTitle>
                    <DialogDescription>
                        Shortcuts are paused while typing in form fields or
                        during a sync.
                    </DialogDescription>
                </DialogHeader>

                <div className="space-y-4">
                    {groups.map((group) => (
                        <div key={group.title} className="space-y-2">
                            <p className="text-[11px] font-semibold tracking-wider text-muted-foreground uppercase">
                                {group.title}
                            </p>
                            <div className="divide-y divide-border rounded-xl border border-border">
                                {group.rows.map((row) => (
                                    <div
                                        key={row.keys}
                                        className="flex items-center justify-between gap-3 px-3 py-2 text-xs"
                                    >
                                        <span className="text-foreground">
                                            {row.label}
                                        </span>
                                        <Badge
                                            variant="tag"
                                            className="font-mono text-[10px]"
                                        >
                                            {row.keys}
                                        </Badge>
                                    </div>
                                ))}
                            </div>
                        </div>
                    ))}
                </div>
            </DialogContent>
        </Dialog>
    );
}

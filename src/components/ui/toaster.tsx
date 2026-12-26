import { AlertTriangle, CheckCircle2, Info, X, XCircle } from 'lucide-react';

import { useToastStore, type ToastVariant } from '@/stores/toast-store';
import { cn } from '@/lib/utils';

const VARIANT_CLASSES: Record<ToastVariant, string> = {
    success:
        'border-emerald-600/25 bg-status-success text-status-success-foreground dark:border-emerald-400/30',
    info: 'border-sky-600/25 bg-status-info text-status-info-foreground dark:border-sky-400/30',
    warning:
        'border-amber-600/30 bg-status-warning text-status-warning-foreground dark:border-amber-400/35',
    error: 'border-red-600/25 bg-status-danger text-status-danger-foreground dark:border-red-400/30',
};

function ToastIcon({ variant }: { variant: ToastVariant }) {
    switch (variant) {
        case 'success':
            return <CheckCircle2 className="mt-0.5 size-4 shrink-0" />;
        case 'warning':
            return <AlertTriangle className="mt-0.5 size-4 shrink-0" />;
        case 'error':
            return <XCircle className="mt-0.5 size-4 shrink-0" />;
        default:
            return <Info className="mt-0.5 size-4 shrink-0" />;
    }
}

export function Toaster() {
    const items = useToastStore((state) => state.items);
    const dismiss = useToastStore((state) => state.dismiss);

    if (items.length === 0) {
        return null;
    }

    return (
        <div
            className="no-print pointer-events-none fixed right-4 bottom-4 z-100 flex w-full max-w-sm flex-col gap-2"
            aria-live="polite"
        >
            {items.map((item) => (
                <div
                    key={item.id}
                    className={cn(
                        'pointer-events-auto flex items-start gap-2.5 rounded-xl border p-3 text-xs shadow-lg backdrop-blur-xs',
                        VARIANT_CLASSES[item.variant],
                    )}
                >
                    <ToastIcon variant={item.variant} />
                    <div className="min-w-0 flex-1">
                        <p className="font-semibold">{item.title}</p>
                        {item.description && (
                            <p className="mt-0.5 opacity-90">
                                {item.description}
                            </p>
                        )}
                    </div>
                    <button
                        type="button"
                        onClick={() => dismiss(item.id)}
                        className="shrink-0 rounded p-0.5 opacity-70 transition-opacity hover:opacity-100"
                        aria-label="Dismiss notification"
                    >
                        <X className="size-3.5" />
                    </button>
                </div>
            ))}
        </div>
    );
}

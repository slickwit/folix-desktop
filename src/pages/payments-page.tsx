import { CreditCard } from 'lucide-react';

import { Badge } from '@/components/ui/badge';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';

export function PaymentsPage() {
    return (
        <div className="space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Payments &amp; Receipts
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Payment collection and provisional/official receipt
                        tracking backed by `payments_cache`.
                    </p>
                </div>
                <Badge variant="tagAccent">Phase 2 Ready</Badge>
            </div>

            <Card>
                <CardHeader>
                    <CardTitle>Collection Queue</CardTitle>
                    <CardDescription>
                        Offline payment posting queues safely in `sync_outbox`
                        with idempotency keys to prevent duplicate charges.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                        <CreditCard className="mb-3 size-8 text-muted-foreground" />
                        <p className="text-sm font-medium text-foreground">
                            Payments shell ready
                        </p>
                        <p className="mt-1 max-w-md text-xs text-muted-foreground">
                            SQLite table `payments_cache` is migrated with
                            provisional and official receipt number fields.
                        </p>
                    </div>
                </CardContent>
            </Card>
        </div>
    );
}

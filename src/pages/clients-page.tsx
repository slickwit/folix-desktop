import { Users } from 'lucide-react';

import { Badge } from '@/components/ui/badge';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';

export function ClientsPage() {
    return (
        <div className="space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Client Directory
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Instant offline search and quick-create backed by
                        `clients_cache`.
                    </p>
                </div>
                <Badge variant="tagAccent">Phase 2 Ready</Badge>
            </div>

            <Card>
                <CardHeader>
                    <CardTitle>Cached Clients</CardTitle>
                    <CardDescription>
                        Pinned alerts, contact details, and local-first client
                        creation will live here in Phase 2.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                        <Users className="mb-3 size-8 text-muted-foreground" />
                        <p className="text-sm font-medium text-foreground">
                            Client directory shell ready
                        </p>
                        <p className="mt-1 max-w-md text-xs text-muted-foreground">
                            SQLite table `clients_cache` is initialized with
                            indexed `full_name` lookup and `sync_state`
                            tracking.
                        </p>
                    </div>
                </CardContent>
            </Card>
        </div>
    );
}

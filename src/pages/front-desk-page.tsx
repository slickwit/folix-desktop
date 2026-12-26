import { ArrowRight, CalendarClock, Clock, UserPlus } from 'lucide-react';
import { Link } from 'react-router-dom';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';
import { useSyncStore } from '@/stores/sync-store';

export function FrontDeskPage() {
    const { pendingCount, lastSyncedAt } = useSyncStore();

    return (
        <div className="space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Today&apos;s Front Desk
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Appointments, walk-in queue, and quick check-in powered
                        by local SQLite.
                    </p>
                </div>
                <Badge variant="tagAccent">Phase 2 Ready</Badge>
            </div>

            <div className="grid gap-4 md:grid-cols-3">
                <Card>
                    <CardHeader className="pb-3">
                        <CardDescription>Scheduled Today</CardDescription>
                        <CardTitle className="flex items-center gap-2 text-2xl">
                            <CalendarClock className="size-5 text-primary" />0
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="text-xs text-muted-foreground">
                        Appointments will populate once synced with Laravel in
                        Phase 2.
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader className="pb-3">
                        <CardDescription>Walk-In Queue</CardDescription>
                        <CardTitle className="flex items-center gap-2 text-2xl">
                            <UserPlus className="size-5 text-primary" />0
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="text-xs text-muted-foreground">
                        Check-ins write immediately to SQLite and queue for
                        background sync.
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader className="pb-3">
                        <CardDescription>Outbox Pending</CardDescription>
                        <CardTitle className="flex items-center gap-2 text-2xl">
                            <Clock className="size-5 text-primary" />
                            {pendingCount}
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                        <span>
                            {lastSyncedAt
                                ? `Last synced ${lastSyncedAt}`
                                : 'Not synced yet'}
                        </span>
                        <Button asChild variant="link" size="xs">
                            <Link to="/sync">
                                Inspect
                                <ArrowRight className="size-3" />
                            </Link>
                        </Button>
                    </CardContent>
                </Card>
            </div>

            <Card>
                <CardHeader>
                    <CardTitle>Schedule &amp; Walk-In Queue</CardTitle>
                    <CardDescription>
                        Placeholder shell for Phase 2 front-desk check-in
                        workflows. Administrative tools (QR Studio, Reports,
                        Team &amp; Org Settings) remain in the web back-office.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                        <CalendarClock className="mb-3 size-8 text-muted-foreground" />
                        <p className="text-sm font-medium text-foreground">
                            No appointments cached locally yet
                        </p>
                        <p className="mt-1 max-w-md text-xs text-muted-foreground">
                            The local `appointments_cache` table is migrated and
                            ready. Connect your Laravel sync worker in Phase 2
                            to stream today&apos;s schedule.
                        </p>
                    </div>
                </CardContent>
            </Card>
        </div>
    );
}

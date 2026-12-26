import { Calculator, ClipboardList } from 'lucide-react';

import { Badge } from '@/components/ui/badge';
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from '@/components/ui/card';
import { calculateDiscount, formatPhpCentavos } from '@/lib/billing-math';

const SAMPLE_VAT_SC = calculateDiscount({
    grossAmountMinor: 112000,
    discountType: 'senior_citizen',
    discountValue: 20,
    isVatRegistered: true,
});

export function ServiceRecordsPage() {
    return (
        <div className="space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                    <h2 className="text-xl font-semibold tracking-tight">
                        Service Records &amp; Billing
                    </h2>
                    <p className="text-sm text-muted-foreground">
                        Visit logging with exact PH SC/PWD, VAT-exempt,
                        percentage, and fixed discount math.
                    </p>
                </div>
                <Badge variant="tagAccent">Phase 2 Ready</Badge>
            </div>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2">
                        <Calculator className="size-4 text-primary" />
                        PH Billing Utility Wired
                    </CardTitle>
                    <CardDescription>
                        Ported directly from Folix Laravel&apos;s verified
                        integer-centavo half-up rounding engine (`
                        src/lib/billing-math.ts`).
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="grid gap-3 sm:grid-cols-4">
                        <div className="rounded-lg border border-border bg-muted/40 p-3">
                            <p className="text-[11px] font-medium text-muted-foreground">
                                Sample Gross (VAT)
                            </p>
                            <p className="mt-1 font-mono text-sm font-semibold">
                                {formatPhpCentavos(
                                    SAMPLE_VAT_SC.grossAmountMinor,
                                )}
                            </p>
                        </div>
                        <div className="rounded-lg border border-border bg-muted/40 p-3">
                            <p className="text-[11px] font-medium text-muted-foreground">
                                12% VAT Exempt
                            </p>
                            <p className="mt-1 font-mono text-sm font-semibold">
                                -
                                {formatPhpCentavos(
                                    SAMPLE_VAT_SC.vatExemptAmountMinor,
                                )}
                            </p>
                        </div>
                        <div className="rounded-lg border border-border bg-muted/40 p-3">
                            <p className="text-[11px] font-medium text-muted-foreground">
                                SC 20% Discount
                            </p>
                            <p className="mt-1 font-mono text-sm font-semibold">
                                -
                                {formatPhpCentavos(
                                    SAMPLE_VAT_SC.discountAmountMinor,
                                )}
                            </p>
                        </div>
                        <div className="rounded-lg border border-primary/30 bg-accent/50 p-3">
                            <p className="text-[11px] font-medium text-accent-foreground">
                                Net Payable
                            </p>
                            <p className="mt-1 font-mono text-sm font-semibold text-accent-foreground">
                                {formatPhpCentavos(
                                    SAMPLE_VAT_SC.netAmountMinor,
                                )}
                            </p>
                        </div>
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle>Visit Log</CardTitle>
                    <CardDescription>
                        Offline service record logging backed by
                        `service_records_cache` will be built in Phase 2.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-border py-12 text-center">
                        <ClipboardList className="mb-3 size-8 text-muted-foreground" />
                        <p className="text-sm font-medium text-foreground">
                            Service records shell ready
                        </p>
                        <p className="mt-1 max-w-md text-xs text-muted-foreground">
                            Supports Non-VAT, VAT-Registered 12%, Senior
                            Citizen, PWD, OSCA/PWD ID capture, and dental chart
                            JSON payloads.
                        </p>
                    </div>
                </CardContent>
            </Card>
        </div>
    );
}

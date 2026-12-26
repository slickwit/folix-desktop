import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';

import { getWorkspaceSnapshot } from '@/lib/tauri-db';
import type { TerminologyMap } from '@/types/folix';

const DEFAULT_TERMINOLOGY: Required<TerminologyMap> = {
    organization: 'Organization',
    client: 'Client',
    clients: 'Clients',
    serviceRecord: 'Service Record',
    serviceRecords: 'Service Records',
    intakeForm: 'Intake Form',
    intakeSubmission: 'Intake Submission',
    receivables: 'Payer Receivables',
    provider: 'Provider',
};

const DEFAULT_PAYMENT_METHODS: Record<string, string> = {
    cash: 'Cash',
    gcash: 'GCash',
    bank_transfer: 'Bank transfer',
    card: 'Card',
    other: 'Other',
};

export function useWorkspaceSnapshot() {
    return useQuery({
        queryKey: ['workspace-snapshot'],
        queryFn: getWorkspaceSnapshot,
    });
}

export function useTerminology() {
    const query = useWorkspaceSnapshot();
    const org = query.data?.organization ?? null;

    return useMemo(() => {
        let parsedLabels: TerminologyMap = {};
        if (org?.terminologyJson) {
            try {
                parsedLabels = JSON.parse(
                    org.terminologyJson,
                ) as TerminologyMap;
            } catch {
                parsedLabels = {};
            }
        }

        let enabledModules: string[] = [];
        if (org?.enabledModulesJson) {
            try {
                const parsed = JSON.parse(org.enabledModulesJson) as unknown;
                enabledModules = Array.isArray(parsed)
                    ? parsed.filter((m): m is string => typeof m === 'string')
                    : [];
            } catch {
                enabledModules = [];
            }
        }

        let paymentMethods: Record<string, string> = DEFAULT_PAYMENT_METHODS;
        if (org?.paymentMethodsJson) {
            try {
                const parsed = JSON.parse(org.paymentMethodsJson) as Record<
                    string,
                    string
                >;
                if (parsed && Object.keys(parsed).length > 0) {
                    paymentMethods = parsed;
                }
            } catch {
                paymentMethods = DEFAULT_PAYMENT_METHODS;
            }
        }

        const labels: Required<TerminologyMap> = {
            ...DEFAULT_TERMINOLOGY,
            ...parsedLabels,
        };

        const isVatRegistered = org?.taxStatus === 'vat_registered';
        const acceptsThirdPartyPayers =
            enabledModules.includes('third_party_payers');

        return {
            organization: org,
            labels,
            enabledModules,
            paymentMethods,
            isVatRegistered,
            acceptsThirdPartyPayers,
            currency: org?.defaultCurrency || 'PHP',
            timezone: org?.timezone || 'Asia/Manila',
        };
    }, [org]);
}

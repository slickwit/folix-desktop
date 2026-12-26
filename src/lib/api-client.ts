import type { CachedUserProfile } from '@/types/folix';

export type LoginRequest = {
    apiBaseUrl: string;
    email: string;
    password: string;
    deviceName: string;
};

export type LoginResponse = {
    token: string;
    activeOrgId: string | null;
    user: CachedUserProfile;
};

export type SyncStubResult = {
    status: 'stubbed';
    message: string;
};

export function normalizeBaseUrl(raw: string): string {
    return raw.trim().replace(/\/+$/, '');
}

/**
 * Phase 2-ready Laravel Sanctum login client.
 * Targets `POST {apiBaseUrl}/api/desktop/v1/auth/login`.
 */
export async function loginWithSanctum({
    apiBaseUrl,
    email,
    password,
    deviceName,
}: LoginRequest): Promise<LoginResponse> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    if (!baseUrl) {
        throw new Error('Please enter your Folix server URL.');
    }

    const endpoint = `${baseUrl}/api/desktop/v1/auth/login`;

    let response: Response;
    try {
        response = await fetch(endpoint, {
            method: 'POST',
            headers: {
                Accept: 'application/json',
                'Content-Type': 'application/json',
            },
            body: JSON.stringify({
                email: email.trim(),
                password,
                device_name: deviceName,
            }),
        });
    } catch {
        throw new Error(
            `Unable to reach ${baseUrl}. Confirm the Folix server is running or use Dev Mode below.`,
        );
    }

    if (!response.ok) {
        let message = `Sign-in failed (HTTP ${response.status}).`;
        try {
            const payload = (await response.json()) as { message?: string };
            if (payload?.message) {
                message = payload.message;
            }
        } catch {
            // Keep default HTTP status message.
        }
        throw new Error(message);
    }

    const data = (await response.json()) as {
        token: string;
        active_org_id?: string | null;
        activeOrgId?: string | null;
        user: CachedUserProfile;
    };

    return {
        token: data.token,
        activeOrgId: data.activeOrgId ?? data.active_org_id ?? null,
        user: data.user,
    };
}

/**
 * Clean Phase 2 stub for manual background sync trigger.
 */
export async function triggerSyncStub(
    apiBaseUrl: string,
): Promise<SyncStubResult> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    await new Promise((resolve) => window.setTimeout(resolve, 450));

    return {
        status: 'stubbed',
        message: `Sync engine stub ready for ${baseUrl || 'configured server'} (Phase 2).`,
    };
}

import type {
    ApiOrganization,
    ApiUser,
    BootstrapPayload,
    SyncBatchResponse,
    SyncOperationWire,
} from '@/types/folix';

export class ApiError extends Error {
    public readonly status: number;
    public readonly code?: string;

    constructor(message: string, status: number, code?: string) {
        super(message);
        this.name = 'ApiError';
        this.status = status;
        this.code = code;
    }
}

export type LoginRequest = {
    apiBaseUrl: string;
    email: string;
    password: string;
    deviceId: string;
    deviceName?: string;
};

export type LoginResponse = {
    token: string;
    server_time: string;
    user: ApiUser;
    organization: ApiOrganization;
};

export type MeResponse = {
    server_time: string;
    user: ApiUser;
    organization: ApiOrganization;
};

export function normalizeBaseUrl(raw: string): string {
    return raw.trim().replace(/\/+$/, '');
}

async function requestJson<T>(
    url: string,
    init: RequestInit,
    token?: string | null,
): Promise<T> {
    const headers = new Headers(init.headers);
    headers.set('Accept', 'application/json');
    if (init.body && !headers.has('Content-Type')) {
        headers.set('Content-Type', 'application/json');
    }
    if (token) {
        headers.set('Authorization', `Bearer ${token}`);
    }

    let response: Response;
    try {
        response = await fetch(url, { ...init, headers });
    } catch {
        throw new ApiError(
            'Unable to reach the Folix server. Check your connection or Server URL.',
            0,
            'network_error',
        );
    }

    if (!response.ok) {
        let message = `Request failed (HTTP ${response.status}).`;
        let code: string | undefined;
        try {
            const payload = (await response.json()) as {
                message?: string;
                error_code?: string;
            };
            if (payload?.message) {
                message = payload.message;
            }
            if (payload?.error_code) {
                code = payload.error_code;
            }
        } catch {
            // Keep fallback HTTP message.
        }
        throw new ApiError(message, response.status, code);
    }

    return (await response.json()) as T;
}

/**
 * `POST /api/v1/desktop/auth/login`
 */
export async function loginWithSanctum({
    apiBaseUrl,
    email,
    password,
    deviceId,
    deviceName = 'Folix Desktop',
}: LoginRequest): Promise<LoginResponse> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    if (!baseUrl) {
        throw new ApiError('Please enter your Folix server URL.', 0);
    }

    return requestJson<LoginResponse>(`${baseUrl}/api/v1/desktop/auth/login`, {
        method: 'POST',
        body: JSON.stringify({
            email: email.trim(),
            password,
            device_id: deviceId,
            device_name: deviceName,
        }),
    });
}

/**
 * `GET /api/v1/desktop/auth/me`
 */
export async function fetchCurrentSession({
    apiBaseUrl,
    token,
}: {
    apiBaseUrl: string;
    token: string;
}): Promise<MeResponse> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    return requestJson<MeResponse>(
        `${baseUrl}/api/v1/desktop/auth/me`,
        { method: 'GET' },
        token,
    );
}

/**
 * `POST /api/v1/desktop/auth/logout`
 */
export async function logoutSanctum({
    apiBaseUrl,
    token,
}: {
    apiBaseUrl: string;
    token: string;
}): Promise<void> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    await requestJson<{ message: string }>(
        `${baseUrl}/api/v1/desktop/auth/logout`,
        { method: 'POST' },
        token,
    );
}

/**
 * `GET /api/v1/desktop/bootstrap`
 */
export async function fetchBootstrap({
    apiBaseUrl,
    token,
    since,
}: {
    apiBaseUrl: string;
    token: string;
    since?: string | null;
}): Promise<BootstrapPayload> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    const query = since ? `?since=${encodeURIComponent(since)}` : '';
    return requestJson<BootstrapPayload>(
        `${baseUrl}/api/v1/desktop/bootstrap${query}`,
        { method: 'GET' },
        token,
    );
}

/**
 * `POST /api/v1/desktop/sync`
 */
export async function pushSyncBatch({
    apiBaseUrl,
    token,
    deviceId,
    operations,
}: {
    apiBaseUrl: string;
    token: string;
    deviceId: string;
    operations: SyncOperationWire[];
}): Promise<SyncBatchResponse> {
    const baseUrl = normalizeBaseUrl(apiBaseUrl);
    return requestJson<SyncBatchResponse>(
        `${baseUrl}/api/v1/desktop/sync`,
        {
            method: 'POST',
            body: JSON.stringify({
                device_id: deviceId,
                operations,
            }),
        },
        token,
    );
}

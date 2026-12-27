import { useQueryClient } from '@tanstack/react-query';
import { AlertCircle, Loader2, Monitor, Moon, Server, Sun } from 'lucide-react';
import { useState, type FormEvent } from 'react';
import { useNavigate, useSearchParams } from 'react-router-dom';

import { AppLogo } from '@/components/app-logo';
import { useTheme } from '@/components/theme-provider';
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
import { loginWithSanctum, normalizeBaseUrl } from '@/lib/api-client';
import { runBidirectionalSync } from '@/lib/sync-engine';
import { useSyncStore } from '@/stores/sync-store';

export function LoginPage() {
    const navigate = useNavigate();
    const [searchParams] = useSearchParams();
    const queryClient = useQueryClient();
    const { theme, cycleTheme } = useTheme();
    const { apiBaseUrl, deviceId, userProfile, pendingCount, saveSession } =
        useSyncStore();

    const isReauth = searchParams.get('reauth') === '1';

    const [serverUrl, setServerUrl] = useState(
        apiBaseUrl ||
            (import.meta.env.DEV
                ? 'http://localhost:8000'
                : 'https://app.folix.ph'),
    );
    const [email, setEmail] = useState(
        isReauth ? (userProfile?.email ?? '') : '',
    );
    const [password, setPassword] = useState('');
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const ThemeIcon =
        theme === 'dark' ? Moon : theme === 'light' ? Sun : Monitor;

    async function handleSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setError(null);
        setSubmitting(true);

        try {
            const response = await loginWithSanctum({
                apiBaseUrl: serverUrl,
                email,
                password,
                deviceId: deviceId || crypto.randomUUID(),
                deviceName: `Folix Desktop (${deviceId.slice(0, 8) || 'local'})`,
            });

            await saveSession({
                token: response.token,
                apiBaseUrl: normalizeBaseUrl(serverUrl),
                activeOrgId: response.organization.id,
                userProfileJson: JSON.stringify({
                    id: response.user.id,
                    name: response.user.name,
                    email: response.user.email,
                    role: response.user.role,
                    organizationName: response.organization.name,
                    organizationSlogan: response.organization.slogan,
                    permissions: response.user.permissions,
                }),
            });

            queryClient.clear();

            // Kick off immediate bidirectional sync (push pending first, then pull bootstrap).
            void runBidirectionalSync(queryClient);

            navigate('/', { replace: true });
        } catch (err) {
            setError(
                err instanceof Error
                    ? err.message
                    : 'Unable to sign in. Please try again.',
            );
        } finally {
            setSubmitting(false);
        }
    }

    async function handleDevBypass() {
        setError(null);
        setSubmitting(true);
        try {
            const normalizedUrl = normalizeBaseUrl(
                serverUrl || 'http://localhost:8000',
            );
            await saveSession({
                token: 'dev-local-token',
                apiBaseUrl: normalizedUrl,
                activeOrgId: 'dev-org',
                userProfileJson: JSON.stringify({
                    id: 'dev-user',
                    name: 'Front Desk (Dev)',
                    email: 'frontdesk@folix.local',
                    role: 'staff',
                    organizationName: 'Folix Local Dev',
                }),
            });
            queryClient.clear();
            navigate('/', { replace: true });
        } catch (err) {
            setError(
                err instanceof Error
                    ? err.message
                    : 'Failed to start local dev session.',
            );
        } finally {
            setSubmitting(false);
        }
    }

    return (
        <div className="relative flex min-h-screen w-screen items-center justify-center bg-background p-6">
            <div className="absolute top-4 right-4">
                <Button
                    type="button"
                    variant="outline"
                    size="icon"
                    onClick={cycleTheme}
                    aria-label="Toggle theme"
                    title={`Theme: ${theme}`}
                >
                    <ThemeIcon className="size-4" />
                </Button>
            </div>

            <div className="w-full max-w-md space-y-6">
                <div className="flex flex-col items-center gap-3 text-center">
                    <AppLogo title="Folix Desktop" subtitle="Front Desk App" />
                    <Badge variant="tagAccent">
                        <Server className="size-3" />
                        Offline-Ready Front Desk
                    </Badge>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle className="text-xl">
                            {isReauth
                                ? 'Re-authenticate Session'
                                : 'Connect Workspace'}
                        </CardTitle>
                        <CardDescription>
                            {isReauth
                                ? `Your session expired. Sign in again to resume syncing${pendingCount > 0 ? ` (${pendingCount} unsynced local change${pendingCount === 1 ? '' : 's'} preserved safely)` : ''}.`
                                : 'Sign in with your Folix server credentials to sync front-desk schedules, records, and payments.'}
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <form className="space-y-4" onSubmit={handleSubmit}>
                            <div className="space-y-1.5">
                                <Label htmlFor="server-url">
                                    Workspace Server URL
                                </Label>
                                <Input
                                    id="server-url"
                                    type="url"
                                    placeholder="https://app.folix.ph"
                                    value={serverUrl}
                                    onChange={(e) =>
                                        setServerUrl(e.target.value)
                                    }
                                    required
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="email">Email</Label>
                                <Input
                                    id="email"
                                    type="email"
                                    placeholder="frontdesk@clinic.ph"
                                    autoComplete="email"
                                    value={email}
                                    onChange={(e) => setEmail(e.target.value)}
                                    required
                                />
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="password">Password</Label>
                                <Input
                                    id="password"
                                    type="password"
                                    autoComplete="current-password"
                                    value={password}
                                    onChange={(e) =>
                                        setPassword(e.target.value)
                                    }
                                    required
                                />
                            </div>

                            {error && (
                                <div
                                    role="alert"
                                    className="flex items-start gap-2 rounded-lg border border-red-600/20 bg-status-danger px-3 py-2.5 text-xs text-status-danger-foreground dark:border-red-400/25"
                                >
                                    <AlertCircle className="mt-0.5 size-4 shrink-0" />
                                    <span>{error}</span>
                                </div>
                            )}

                            <Button
                                type="submit"
                                className="w-full"
                                disabled={submitting}
                            >
                                {submitting && (
                                    <Loader2 className="size-4 animate-spin" />
                                )}
                                {isReauth
                                    ? 'Sign In & Resume Sync'
                                    : 'Sign In & Connect'}
                            </Button>

                            {isReauth && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    className="w-full"
                                    onClick={() => navigate('/')}
                                >
                                    Back to Offline Workspace
                                </Button>
                            )}

                            {import.meta.env.DEV && !isReauth && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    className="w-full"
                                    disabled={submitting}
                                    onClick={() => void handleDevBypass()}
                                >
                                    Continue in Dev Mode (Offline Shell)
                                </Button>
                            )}
                        </form>
                    </CardContent>
                </Card>

                {deviceId && (
                    <p className="text-center font-mono text-[11px] text-muted-foreground">
                        Device ID: {deviceId}
                    </p>
                )}
            </div>
        </div>
    );
}

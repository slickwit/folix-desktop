import type { SVGAttributes } from 'react';

export function AppLogoIcon(props: SVGAttributes<SVGElement>) {
    return (
        <svg
            {...props}
            viewBox="0 0 64 64"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
        >
            <path d="M30.5 10H55.5L50 21H25L30.5 10Z" fill="#10B981" />
            <path d="M22 27H45L39.5 38H28L20 54H8.5L22 27Z" fill="#059669" />
        </svg>
    );
}

type AppLogoProps = {
    title?: string;
    subtitle?: string;
    collapsed?: boolean;
};

export function AppLogo({
    title = 'Folix',
    subtitle = 'Front Desk',
    collapsed = false,
}: AppLogoProps) {
    return (
        <div className="flex min-w-0 items-center gap-2.5">
            <div className="flex aspect-square size-8 shrink-0 items-center justify-center overflow-hidden rounded-lg bg-slate-900 shadow-xs dark:bg-slate-800">
                <AppLogoIcon className="size-5" aria-hidden="true" />
            </div>
            {!collapsed && (
                <div className="grid min-w-0 flex-1 text-left text-sm leading-tight">
                    <span className="truncate font-semibold text-foreground">
                        {title}
                    </span>
                    {subtitle && (
                        <span className="truncate text-xs text-muted-foreground">
                            {subtitle}
                        </span>
                    )}
                </div>
            )}
        </div>
    );
}

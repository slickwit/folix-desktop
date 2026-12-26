import { create } from 'zustand';

export type ToastVariant = 'success' | 'info' | 'warning' | 'error';

export type ToastItem = {
    id: string;
    variant: ToastVariant;
    title: string;
    description?: string;
};

type ToastStoreState = {
    items: ToastItem[];
    push: (item: Omit<ToastItem, 'id'>) => void;
    dismiss: (id: string) => void;
};

export const useToastStore = create<ToastStoreState>((set) => ({
    items: [],
    push: (item) => {
        const id = `${Date.now()}-${Math.random().toString(16).slice(2, 8)}`;
        set((state) => ({
            items: [...state.items.slice(-4), { ...item, id }],
        }));
        window.setTimeout(() => {
            set((state) => ({
                items: state.items.filter((t) => t.id !== id),
            }));
        }, 4200);
    },
    dismiss: (id) =>
        set((state) => ({
            items: state.items.filter((t) => t.id !== id),
        })),
}));

export const toast = {
    success: (title: string, description?: string) =>
        useToastStore
            .getState()
            .push({ variant: 'success', title, description }),
    info: (title: string, description?: string) =>
        useToastStore.getState().push({ variant: 'info', title, description }),
    warning: (title: string, description?: string) =>
        useToastStore
            .getState()
            .push({ variant: 'warning', title, description }),
    error: (title: string, description?: string) =>
        useToastStore.getState().push({ variant: 'error', title, description }),
};

import type { ProductRecord } from '@/types/folix';

export type StockBadgeMeta = {
    label: string;
    variant: 'success' | 'warning' | 'danger' | 'secondary';
    key: 'in_stock' | 'low_stock' | 'out_of_stock' | 'negative' | 'untracked';
};

export function getStockBadgeMeta(product: ProductRecord): StockBadgeMeta {
    if (!product.trackInventory) {
        return { label: 'Untracked', variant: 'secondary', key: 'untracked' };
    }
    if (product.stockOnHand < 0) {
        return {
            label: `Negative (${product.stockOnHand})`,
            variant: 'danger',
            key: 'negative',
        };
    }
    if (product.stockOnHand === 0) {
        return {
            label: 'Out of Stock',
            variant: 'danger',
            key: 'out_of_stock',
        };
    }
    if (product.stockOnHand <= product.lowStockThreshold) {
        return {
            label: `Low Stock (${product.stockOnHand})`,
            variant: 'warning',
            key: 'low_stock',
        };
    }
    return {
        label: `In Stock (${product.stockOnHand})`,
        variant: 'success',
        key: 'in_stock',
    };
}

export function getMovementTypeMeta(type: string): {
    label: string;
    variant: 'success' | 'warning' | 'danger' | 'info' | 'secondary';
} {
    switch (type) {
        case 'stock_in':
            return { label: 'Stock In', variant: 'success' };
        case 'sale':
            return { label: 'Sale', variant: 'info' };
        case 'void_restock':
            return { label: 'Void Restock', variant: 'secondary' };
        case 'return_in':
            return { label: 'Return In', variant: 'success' };
        case 'damage_shrinkage':
            return { label: 'Damage / Shrinkage', variant: 'danger' };
        case 'adjustment':
            return { label: 'Adjustment', variant: 'warning' };
        default:
            return { label: type, variant: 'secondary' };
    }
}

export function getSyncStatusBadge(status: string): {
    label: string;
    variant: 'success' | 'info' | 'warning' | 'danger';
} {
    switch (status) {
        case 'synced':
            return { label: 'Synced', variant: 'success' };
        case 'pending':
            return { label: 'Pending', variant: 'info' };
        case 'conflict':
            return { label: 'Conflict', variant: 'danger' };
        case 'failed':
            return { label: 'Failed', variant: 'warning' };
        default:
            return { label: status, variant: 'info' };
    }
}

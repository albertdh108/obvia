/// <reference types="vite/client" />

/**
 * Whether the screens of purchase orders are in this build: false when
 * `OBVIA_FEATURES` (the Cargo features of the server, docs/build-profiles.md)
 * leaves out `purchase-orders`. Set in vite.config.ts and vitest.config.ts.
 */
declare const __OBVIA_PURCHASE_ORDERS__: boolean;
declare const __OBVIA_CURRENCY__: boolean;

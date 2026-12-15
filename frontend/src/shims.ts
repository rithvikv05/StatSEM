// Globals some bundled libraries expect from Node. Loaded first by main.tsx
// (kept out of index.html so the content security policy can forbid inline scripts).
const scope = window as unknown as Record<string, unknown>;
scope.global = window;
scope.process ??= { env: {} };
scope.module ??= { exports: {} };
export {};

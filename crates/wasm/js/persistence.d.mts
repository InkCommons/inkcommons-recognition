import type { WriterAdapter } from './recognizer.mjs';

export interface AdapterEntry {
    profile: string;
    baseHash: string;
    version: number;
}

export interface AdapterStore {
    /** Pass null only to create. Stale writes reject with VersionError. */
    save(profile: string, writer: WriterAdapter, expectedVersion: number | null): Promise<number>;
    /** Returns the current storage version or null if the requested snapshot is absent. */
    load(profile: string, writer: WriterAdapter, options?: { previous?: boolean }): Promise<number | null>;
    list(): Promise<AdapterEntry[]>;
    delete(entry: AdapterEntry): Promise<void>;
    close(): void;
}

export function openAdapterStore(): Promise<AdapterStore>;
export function exportAdapterFile(writer: WriterAdapter): Promise<File>;
export function importAdapterFile(writer: WriterAdapter, file: Blob): Promise<void>;

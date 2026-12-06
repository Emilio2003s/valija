import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Status =
  | { status: "cleaned"; removed: number }
  | { status: "already_clean" }
  | { status: "unsupported" }
  | { status: "failed"; reason: string };
export type FileView = { name: string; size: number; status: Status };
export type Warning = { kind: "managed"; evidence: string } | { kind: "cloud_folder"; file: string; service: string };
export type MailboxView = { host: string; name: string; code: string };
export type BoxStatus = { exists: boolean; name: string | null; onion: string | null; code: string | null; unlocked: boolean };
export type Item = { id: string; message: string; files: [string, number][]; can_reply: boolean };
export type TorProgress = { role: "source" | "mailbox"; frac: number; blocked: string | null };

export type Kind = "location" | "person" | "device" | "date" | "software" | "hidden" | "other";
export type Finding = { kind: Kind; field: string; value: string };
export type Report = { format: string; findings: Finding[]; gps: { lat: number; lon: number } | null };
export type ErrorCode = "unsupported" | "malformed" | "encrypted" | "refused";
export type CleanError = { code: ErrorCode; detail?: string };
export type CleanView = {
  id: number;
  name: string;
  size: number;
  report: Report | null;
  error: CleanError | null;
  preview: string | null;
  covered: number;
  after: Report | null;
};

export const api = {
  cleanAdd: (paths: string[]) => invoke<CleanView[]>("clean_add", { paths }),
  cleanAddBytes: (name: string, bytes: Uint8Array) =>
    invoke<CleanView>("clean_add_bytes", bytes, { headers: { "x-name": encodeURIComponent(name) } }),
  cleanRedacted: (id: number, covered: number, bytes: Uint8Array) =>
    invoke<CleanView>("clean_redacted", bytes, { headers: { "x-id": String(id), "x-covered": String(covered) } }),
  cleanRemove: (id: number) => invoke<void>("clean_remove", { id }),
  cleanReset: () => invoke<void>("clean_reset"),
  cleanRun: () => invoke<CleanView[]>("clean_run"),
  cleanSave: (folder: string, suffix: string, suffixPartial: string) =>
    invoke<number>("clean_save", { folder, suffix, suffixPartial }),
  addFiles: (paths: string[]) => invoke<[FileView[], Warning[]]>("add_files", { paths }),
  removeFile: (index: number) => invoke<FileView[]>("remove_file", { index }),
  deviceCheck: () => invoke<Warning[]>("device_check"),
  lookup: (address: string) => invoke<MailboxView>("lookup", { address }),
  send: (address: string, message: string, neutral: boolean, code: string, force: boolean) =>
    invoke<{ codename: string; bytes: number }>("send", { address, message, neutral, code, force }),
  replies: (address: string, phrase: string) => invoke<string[]>("replies", { address, phrase }),
  codenameValid: (phrase: string) => invoke<boolean>("codename_valid", { phrase }),
  mailboxStatus: () => invoke<BoxStatus>("mailbox_status"),
  mailboxCreate: (name: string, passphrase: string) => invoke<void>("mailbox_create", { name, passphrase }),
  mailboxUnlock: (passphrase: string) => invoke<void>("mailbox_unlock", { passphrase }),
  mailboxLock: () => invoke<void>("mailbox_lock"),
  mailboxOpen: () => invoke<string>("mailbox_open"),
  mailboxList: () => invoke<Item[]>("mailbox_list"),
  mailboxSave: (id: string, folder: string) => invoke<string>("mailbox_save", { id, folder }),
  mailboxReply: (id: string, text: string) => invoke<void>("mailbox_reply", { id, text }),
  mailboxDelete: (id: string) => invoke<void>("mailbox_delete", { id }),
};

export const onTor = (cb: (p: TorProgress) => void) => listen<TorProgress>("tor", (e) => cb(e.payload));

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

export const api = {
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

// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { MutateWorkspaceExtrasResponse, NetApiClient, WorkspaceAttachmentRecord } from "./api";

export interface UploadAttachmentInput {
  conversation: string;
  direction: "outbound" | "received";
  name: string;
  mime: string;
  size: number;
  contentHex: string;
  messageId?: string;
  shareLink?: string;
}

export function bytesToHexContent(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

export function hexToBytesContent(hex: string): Uint8Array {
  const out = new Uint8Array(Math.floor(hex.length / 2));
  for (let index = 0; index < out.length; index += 1) {
    out[index] = Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16);
  }
  return out;
}

function requestKey(prefix: string): string {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

export async function uploadAttachment(
  client: NetApiClient,
  input: UploadAttachmentInput,
): Promise<WorkspaceAttachmentRecord> {
  const response = await client.mutateWorkspaceExtras({
    action: "attachment_upload",
    kind: input.direction,
    target: input.conversation,
    label: input.name,
    name: input.mime,
    expires_at_ms: input.size,
    resolution: JSON.stringify({
      content_hex: input.contentHex,
      message_id: input.messageId ?? "",
      share_link: input.shareLink ?? "",
    }),
    idempotency_key: requestKey("attachment-upload"),
  });
  const created = response.attachments
    .slice()
    .reverse()
    .find(
      (entry) =>
        entry.conversation === input.conversation &&
        entry.direction === input.direction &&
        entry.name === input.name &&
        entry.state !== "deleted" &&
        entry.created_at_ms >= Date.now() - 60_000,
    );
  if (!created) throw new Error("attachment-upload-failed");
  return created;
}

export async function readAttachmentContent(
  client: NetApiClient,
  id: string,
): Promise<string> {
  const response = await client.mutateWorkspaceExtras({
    action: "attachment_read",
    id,
    idempotency_key: requestKey("attachment-read"),
  });
  return response.content_hex;
}

export async function markAttachmentSent(
  client: NetApiClient,
  id: string,
  messageId: string,
  shareLink: string,
): Promise<MutateWorkspaceExtrasResponse> {
  return client.mutateWorkspaceExtras({
    action: "attachment_mark_sent",
    id,
    resolution: messageId,
    conflict_policy: shareLink,
    idempotency_key: requestKey("attachment-sent"),
  });
}

export async function deleteAttachmentRecords(
  client: NetApiClient,
  ids: string[],
): Promise<MutateWorkspaceExtrasResponse> {
  return client.mutateWorkspaceExtras({
    action: "attachment_delete_many",
    resolution: JSON.stringify(ids),
    idempotency_key: requestKey("attachment-delete"),
  });
}

export async function deleteAttachmentScope(
  client: NetApiClient,
  direction: "outbound" | "received",
): Promise<MutateWorkspaceExtrasResponse> {
  return client.mutateWorkspaceExtras({
    action: "attachment_delete_scope",
    kind: direction,
    idempotency_key: requestKey("attachment-delete-scope"),
  });
}

export async function deleteConversation(
  client: NetApiClient,
  conversation: string,
  messageIds: string[],
): Promise<MutateWorkspaceExtrasResponse> {
  return client.mutateWorkspaceExtras({
    action: "conversation_delete",
    target: conversation,
    resolution: JSON.stringify(messageIds),
    idempotency_key: requestKey("conversation-delete"),
  });
}

export async function deleteMessages(
  client: NetApiClient,
  messageIds: string[],
  removeAttachments: boolean,
): Promise<MutateWorkspaceExtrasResponse> {
  return client.mutateWorkspaceExtras({
    action: "message_delete",
    resolution: JSON.stringify({ message_ids: messageIds, remove_attachments: removeAttachments }),
    idempotency_key: requestKey("message-delete"),
  });
}

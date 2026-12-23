import type { useT } from "./i18n";

/** Name of a conversation in a list. The backend names one without any message in English. */
export function conversationTitle(title: string, t: ReturnType<typeof useT>): string {
  if (title === "New conversation") return t.ide.workspace.newConversation;
  if (title === "New RLM chat") return t.ide.workspace.newRlmChat;
  return title || t.chat.conversations.untitled;
}

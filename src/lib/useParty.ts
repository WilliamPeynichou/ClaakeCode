import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api } from "./ipc";
import {
  computePresenceStatus,
  shouldEmitReadReceipt,
  type PartyFriend,
  type PartyHarness,
  type PartyInvite,
  type PartyMessageKind,
  type PartyPresenceStatus,
  type PartyStateView,
} from "./party";

export type Party = ReturnType<typeof useParty>;

/**
 * The Party of a workspace: its state, its events and its actions. An action says whether it worked; when it did not,
 * `error` says why. `chatVisible`: the user is looking at the shared chat.
 */
export function useParty(workspacePath: string, harness: PartyHarness, chatVisible: boolean) {
  const [state, setState] = useState<PartyStateView | null>(null);
  const [friends, setFriends] = useState<PartyFriend[]>([]);
  const [invites, setInvites] = useState<PartyInvite[]>([]);
  /** An invitation that has just come in. */
  const [received, setReceived] = useState<PartyInvite | null>(null);
  const [presence, setPresence] = useState<PartyPresenceStatus>("online");
  const [error, setError] = useState<string | null>(null);
  const lastActivity = useRef(Date.now());
  const folder = useRef<string | null>(null);
  folder.current = state?.workspace ?? null;

  const active = Boolean(state?.active);
  const messages = state?.messages;

  // Real mouse and keyboard activity, and the visibility of the window, tell who is away.
  useEffect(() => {
    if (!active) return;
    const sync = (moved: boolean) => {
      const now = Date.now();
      if (moved) lastActivity.current = now;
      const visible = document.visibilityState === "visible" && document.hasFocus();
      const next = computePresenceStatus(lastActivity.current, now, visible);
      setPresence((previous) => {
        if (previous !== next) {
          void api.partyUpdatePresence(workspacePath, next, chatVisible && visible).then(setState).catch(() => {});
        }
        return next;
      });
    };
    const onMove = () => sync(true);
    const onView = () => sync(false);
    for (const name of ["mousemove", "keydown", "pointerdown"]) window.addEventListener(name, onMove, { passive: true });
    for (const name of ["focus", "blur"]) window.addEventListener(name, onView);
    document.addEventListener("visibilitychange", onView);
    const timer = window.setInterval(onView, 30_000);
    return () => {
      for (const name of ["mousemove", "keydown", "pointerdown"]) window.removeEventListener(name, onMove);
      for (const name of ["focus", "blur"]) window.removeEventListener(name, onView);
      document.removeEventListener("visibilitychange", onView);
      window.clearInterval(timer);
    };
  }, [active, chatVisible, workspacePath]);

  // A message is only marked as seen in front of someone: chat open, window visible, user present.
  useEffect(() => {
    if (!active) return;
    const visible = document.visibilityState === "visible" && document.hasFocus();
    const latest = messages?.[messages.length - 1];
    if (!latest || !shouldEmitReadReceipt(chatVisible, visible, presence)) return;
    void api.partyMarkSeen(workspacePath, latest.id, true).then(setState).catch(() => {});
  }, [active, messages?.length, chatVisible, presence, workspacePath]);

  const reload = useCallback(() => {
    void api.partyGetState(workspacePath).then(setState).catch(() => {});
    void api.partyListFriends().then(setFriends).catch(() => {});
    void api.partyListInvites().then(setInvites).catch(() => {});
  }, [workspacePath]);

  useEffect(() => {
    let cancelled = false;
    reload();
    const stops: UnlistenFn[] = [];
    const subscribe = <T,>(name: string, handler: (payload: T) => void) => {
      void listen<T>(name, (event) => {
        if (!cancelled) handler(event.payload);
      }).then((stop) => {
        if (cancelled) stop();
        else stops.push(stop);
      });
    };
    subscribe<{ workspace: string; state: PartyStateView }>("party-updated", (payload) => {
      // Another folder can have its own Party.
      if (payload.workspace === folder.current) setState(payload.state);
    });
    subscribe<{ invites: PartyInvite[] }>("party-invites", (payload) => setInvites(payload.invites));
    subscribe<PartyInvite>("party-invite-received", setReceived);
    subscribe<unknown>("party-friends-changed", () => void api.partyListFriends().then(setFriends).catch(() => {}));
    return () => {
      cancelled = true;
      stops.forEach((stop) => stop());
    };
  }, [workspacePath, reload]);

  const actions = useMemo(() => {
    const attempt = async (action: () => Promise<void>) => {
      setError(null);
      try {
        await action();
        return true;
      } catch (err) {
        setError(String(err));
        return false;
      }
    };
    return {
      create: (name: string) => attempt(async () => setState(await api.partyCreate(workspacePath, name, harness))),
      invite: (login: string) => attempt(async () => setState(await api.partyInvite(workspacePath, login))),
      respond: (inviteId: string, accept: boolean) =>
        attempt(async () => {
          setState(await api.partyRespondInvite(workspacePath, inviteId, accept, harness));
          setInvites((list) => list.filter((invite) => invite.id !== inviteId));
          setReceived((invite) => (invite?.id === inviteId ? null : invite));
        }),
      post: (kind: PartyMessageKind, body: string, claimedFiles: string[], fromAgentDraft: boolean) =>
        attempt(async () =>
          setState(
            await api.partyPostMessage(workspacePath, kind, body, claimedFiles, fromAgentDraft ? "agent_draft_approved" : "human"),
          ),
        ),
      leave: () => attempt(async () => setState(await api.partyLeave(workspacePath))),
      createWorktree: () => attempt(async () => setState(await api.partyCreateWorktree(workspacePath))),
      addFriend: (login: string) => attempt(async () => setFriends(await api.partyAddFriend(login))),
      acceptFriend: (friendId: string) => attempt(async () => setFriends(await api.partyAcceptFriend(friendId))),
    };
  }, [workspacePath, harness]);

  /** Lets the agent read the shared chat, or not. */
  const shareWithAgent = useCallback(
    async (enabled: boolean) => {
      if (!state) return;
      setError(null);
      try {
        setState(await api.partySetPolicy(workspacePath, enabled, state.publishMode, state.maxAutoReplies));
      } catch (err) {
        setError(String(err));
      }
    },
    [workspacePath, state],
  );

  return { state, friends, invites, received, presence, error, ...actions, shareWithAgent, reload, setError, setReceived };
}

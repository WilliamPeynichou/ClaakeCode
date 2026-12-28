import { useMemo, useRef, useState } from "react";
import { ChatPane, type ExternalDropFeed, type SimpleChat } from "../../components/chat/ChatPane";
import { BlobAvatar } from "../../components/BlobAvatar";
import { TurnMemory } from "../memory/TurnMemory";
import { RememberMethod } from "../methods/RememberMethod";
import { documentsApi } from "../documents/api";
import { DOCUMENTS_TEXT } from "../documents/text";
import { TurnFiles } from "../documents/TurnFiles";
import { Crew } from "../ui/Crew";
import { Dialog } from "../ui/Dialog";
import { TurnSources } from "../research/TurnSources";
import { AnswerActions } from "../rooms/AnswerActions";
import { ApprovalCard } from "../safety/ApprovalCard";
import { TalkDock } from "../talk/TalkDock";
import { useText } from "../useText";
import { currentStep, showsInTaff } from "./simpleView";
import { CHAT_TEXT } from "./text";
import { TroubleCard } from "./TroubleCard";
import type { SpaceChat } from "./useSpaceChat";

const NO_DROPS: ExternalDropFeed = { subscribe: () => () => {}, subscribeDrag: () => () => {} };

/** What an empty conversation says, and the ways to start it. */
export type Welcome = { title: string; sub: string; placeholder: string; starts: { label: string; run: () => void }[] };

/** The shared chat of Claake Code, without anything technical. */
export function TaffChat({ welcome, spacePath, projectId, chat, onOpenSettings, onOpenMemory, methods, research }: {
  welcome: Welcome;
  spacePath: string;
  projectId: string | null;
  chat: SpaceChat;
  onOpenSettings: (section?: "providers" | "localAi" | "relay") => void;
  onOpenMemory: () => void;
  /** Offers to keep a way of working after a turn. Off where the conversation is not about one task. */
  methods: boolean;
  /** The answers must cite what was really read. */
  research: boolean;
}) {
  const t = useText(CHAT_TEXT);
  const docs = useText(DOCUMENTS_TEXT);
  const [cannotOpen, setCannotOpen] = useState(false);
  const dropZone = useRef<HTMLDivElement>(null);
  const openMemory = useRef(onOpenMemory);
  openMemory.current = onOpenMemory;
  const openSettings = useRef(onOpenSettings);
  openSettings.current = onOpenSettings;
  // The character of this conversation, the same as in the list.
  const seed = chat.boot?.activeConversation.id ?? "";
  const simple = useMemo<SimpleChat>(() => ({
    shows: showsInTaff,
    step: (blocks) => t.steps[currentStep(blocks)],
    mark: <span className="taff-busy"><BlobAvatar seed={seed} size={28} /></span>,
    placeholder: welcome.placeholder,
    talk: (voice, heard, step) => <TalkDock voice={voice} seed={seed} heard={heard} step={step} />,
    answerActions: (text, last) => <AnswerActions text={text} last={last} />,
    turnEnd: (startedAtMs, blocks) => (
      <>
        <TurnFiles spacePath={spacePath} startedAtMs={startedAtMs} />
        <TurnMemory blocks={blocks} onCorrect={() => openMemory.current()} />
        {research && <TurnSources spacePath={spacePath} blocks={blocks} />}
      </>
    ),
    trouble: (message) => <TroubleCard message={message} onOpenSettings={(section) => openSettings.current(section)} />,
    approval: (block, onDecide) => <ApprovalCard block={block} onDecide={onDecide} />,
    empty: (
      <div className="taff-welcome">
        <Crew seed={seed} />
        <h1>{welcome.title}</h1>
        <p>{welcome.sub}</p>
        {welcome.starts.length > 0 && (
          <div className="taff-welcome__starts">
            {welcome.starts.map((start) => <button key={start.label} type="button" className="taff-btn" onClick={start.run}>{start.label}</button>)}
          </div>
        )}
      </div>
    ),
  }), [t, welcome, spacePath, research, seed]);
  if (!chat.boot) return null;
  const conversation = chat.boot.activeConversation;
  return (
    <>
      <ChatPane
        simple={simple}
        workspacePath={spacePath}
        conversationId={conversation.id}
        activeModel={conversation.model}
        modeModelSettings={conversation.modeModelSettings}
        streamingModel={null}
        planWorkflow={conversation.planWorkflow}
        goalWorkflow={conversation.goalWorkflow}
        isStreaming={chat.running.has(conversation.id)}
        history={conversation.history}
        subscribeEvents={chat.subscribeEvents}
        onSend={chat.send}
        onCompact={chat.compact}
        onModeChange={chat.setMode}
        onModelPreferenceChange={chat.setModel}
        onImplementPlanFresh={async () => {}}
        onStop={chat.stop}
        onOpenFile={(path) => void documentsApi.open(spacePath, path).catch(() => setCannotOpen(true))}
        onOpenSettings={onOpenSettings}
        externalDrops={NO_DROPS}
        dropZoneRef={dropZone}
        belowHead={methods && <RememberMethod chat={chat} projectId={projectId} />}
      />
      {cannotOpen && (
        <Dialog title={docs.noticeTitle} onClose={() => setCannotOpen(false)}>
          <p>{docs.openFailed}</p>
          <div className="taff-dialog__actions">
            <button type="button" className="taff-btn taff-btn--main" onClick={() => setCannotOpen(false)}>{docs.ok}</button>
          </div>
        </Dialog>
      )}
    </>
  );
}

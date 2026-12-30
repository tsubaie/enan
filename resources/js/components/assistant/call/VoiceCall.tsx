import { useEffect, useRef, useState } from 'react';

import type { AssistantAvatarStyle } from '../AssistantAvatar';
import { AssistantProposalCard } from '../AssistantProposalCard';
import { ToolActivityPill } from '../ToolActivityPill';
import type { AssistantProposalView, CitationRef, TurnView } from '../types';
import { type CallView, type Ended, VoiceSession } from './voice-session';
import { VoiceCallScreen } from './VoiceCallScreen';

/** A call out of sight for longer than this is over. */
const HIDDEN_FOR_MS = 60_000;
/** How many of the newest lookups are shown. */
const SHOWN_STEPS = 3;

type CardProps = React.ComponentProps<typeof AssistantProposalCard>;

type Props = {
    dir: 'rtl' | 'ltr';
    assistantName?: string | null | undefined;
    titled?: boolean | undefined;
    assistantAvatar?: AssistantAvatarStyle | undefined;
    about?: string | null | undefined;
    turns: TurnView[];
    captions: boolean;
    onCaptions: (shown: boolean) => void;
    thread: () => Promise<string | null>;
    onFound: (threadId: string, turn: TurnView) => void;
    onApplied: (proposal: AssistantProposalView) => void;
    onEnded: (threadId: string, ended: Ended) => void;
    /** Back to the chat. */
    onClose: () => void;
    assignees?: CardProps['assignees'];
    today: string;
    busyProposalIds?: CardProps['busyIds'];
    busyApplyAllTurnId?: string | null | undefined;
    onApplyProposal: CardProps['onApply'];
    onDiscardProposal: CardProps['onDiscard'];
    onApplyAllProposals: (turnId: string, edits: Record<string, Record<string, unknown>>, only?: string[]) => void;
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
};

const START: CallView = { state: 'connecting', problem: null, lines: [] };

/** ASST-C07: a voice call with the Assistant, from the ring to its card in the chat. */
export function VoiceCall({ turns, captions: captionsWanted, ...props }: Props) {
    const [attempt, setAttempt] = useState(0);
    const [view, setView] = useState<CallView>(START);
    const [seconds, setSeconds] = useState(0);
    const [level, setLevel] = useState(0);
    const [muted, setMuted] = useState(false);
    const [saving, setSaving] = useState(false);
    const [captions, setCaptions] = useState(captionsWanted);
    const [turnId, setTurnId] = useState<string | null>(null);
    const [later, setLater] = useState<ReadonlySet<string>>(() => new Set());

    const turn = turns.find((item) => item.id === turnId);
    const waiting = (turn?.proposals ?? []).filter((item) => item.status === 'pending' && !later.has(item.id));

    const session = useRef<VoiceSession | null>(null);
    const latest = useRef({ ...props, waiting });
    useEffect(() => {
        latest.current = { ...props, waiting };
    });

    useEffect(() => {
        const call = new VoiceSession({
            thread: () => latest.current.thread(),
            shown: () => latest.current.waiting.map((item) => item.id),
            changed: setView,
            found: (threadId, found) => {
                setTurnId(found.id);
                latest.current.onFound(threadId, found);
            },
            applied: (proposal) => latest.current.onApplied(proposal),
            ended: (threadId, ended) => latest.current.onEnded(threadId, ended),
        });
        session.current = call;
        void call.start();

        let hidden: ReturnType<typeof setTimeout> | undefined;
        const onVisibility = () => {
            clearTimeout(hidden);
            call.pause(document.hidden);
            if (document.hidden) {
                hidden = setTimeout(() => {
                    void call.end();
                    latest.current.onClose();
                }, HIDDEN_FOR_MS);
            }
        };
        const onLeave = () => void call.end();
        document.addEventListener('visibilitychange', onVisibility);
        window.addEventListener('pagehide', onLeave);

        return () => {
            clearTimeout(hidden);
            document.removeEventListener('visibilitychange', onVisibility);
            window.removeEventListener('pagehide', onLeave);
            void call.end();
        };
    }, [attempt]);

    const connected = view.state !== 'connecting' && !view.problem && !saving;
    useEffect(() => {
        if (!connected) return;
        const clock = setInterval(() => setSeconds((past) => past + 1), 1_000);
        // Coarse steps, so the screen is drawn again only when the rings would move.
        const meter = setInterval(() => setLevel(Math.round((session.current?.level() ?? 0) * 12) / 12), 80);
        return () => {
            clearInterval(clock);
            clearInterval(meter);
        };
    }, [connected]);

    return (
        <VoiceCallScreen
            dir={props.dir}
            assistantName={props.assistantName}
            titled={props.titled}
            assistantAvatar={props.assistantAvatar}
            about={props.about}
            state={saving ? 'saving' : view.state}
            problem={view.problem}
            seconds={seconds}
            level={level}
            muted={muted}
            captions={captions}
            lines={view.lines}
            activity={
                turn && turn.tool_activity.length > 0 ? (
                    <ToolActivityPill
                        steps={turn.tool_activity.slice(-SHOWN_STEPS)}
                        active={view.state === 'thinking'}
                        onOpenCitation={props.onOpenCitation}
                    />
                ) : null
            }
            onInterrupt={() => session.current?.interrupt()}
            onCaptions={(shown) => {
                setCaptions(shown);
                props.onCaptions(shown);
            }}
            onMute={(next) => {
                setMuted(next);
                session.current?.mute(next);
            }}
            // The card follows on its own: whoever wants to write does not wait for it.
            onType={() => {
                void session.current?.end();
                props.onClose();
            }}
            onEnd={() => {
                setSaving(true);
                void session.current?.end().finally(() => latest.current.onClose());
            }}
            onRetry={() => {
                setView(START);
                setSeconds(0);
                setMuted(false);
                setTurnId(null);
                setAttempt((count) => count + 1);
            }}
        >
            {turn && waiting.length > 0 && !saving ? (
                <AssistantProposalCard
                    turnId={turn.id}
                    proposals={waiting}
                    assignees={props.assignees}
                    today={props.today}
                    busyIds={props.busyProposalIds}
                    busyAll={props.busyApplyAllTurnId === turn.id}
                    onApply={props.onApplyProposal}
                    onDiscard={props.onDiscardProposal}
                    onApplyAll={(id, edits) =>
                        props.onApplyAllProposals(
                            id,
                            edits,
                            waiting.map((item) => item.id),
                        )
                    }
                    onOpenCitation={props.onOpenCitation}
                    onLater={() => setLater((prev) => new Set([...prev, ...waiting.map((item) => item.id)]))}
                />
            ) : null}
        </VoiceCallScreen>
    );
}

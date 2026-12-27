import type { ReactNode } from "react";
import { DotmSquare5 } from "./DotmSquare5";
import { Claaky } from "../claaky/Claaky";
import { useClaakyEnabled } from "../claaky/useClaakyEnabled";
import { useT } from "../../lib/i18n";

/** `mark` replaces the moving picture. `later` is said once the wait is long. */
export function PlanningNextMoveBlock({ label, mark, later }: { label?: string; mark?: ReactNode; later?: string }) {
  const t = useT();
  const claakyOn = useClaakyEnabled();
  return (
    <div className="thinking-block planning-next-move" role="status">
      <div
        className="thinking-block__head planning-next-move__head"
        data-streaming="true"
        data-has-content="false"
      >
        {mark ?? (claakyOn ? (
          <Claaky state="planning" size={26} className="claaky-loader" decorative />
        ) : (
          <DotmSquare5
            speed={1}
            animated
            className="thinking-block__matrix planning-next-move__matrix"
          />
        ))}
        <span className="thinking-block__label" data-streaming="true">
          {label ?? t.chat.planning.label}
        </span>
      </div>
      {later && <p className="planning-next-move__later">{later}</p>}
    </div>
  );
}

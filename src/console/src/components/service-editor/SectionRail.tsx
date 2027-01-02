import type { LucideIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import type { SectionStatus } from "./sections";
import { StatusMark } from "./StatusMark";

interface RailItem {
  /** Element id of the section it opens. */
  domId: string;
  label: string;
  icon: LucideIcon;
  status?: SectionStatus;
}

export interface RailGroup {
  label: string;
  /** When its changes take effect. */
  note: string;
  items: RailItem[];
}

/** How far below the top edge a section may start and still count as the one being read. */
const READING = 96;

/** The section being read: the last one that starts above the reading line, or the one just jumped to. */
function useCurrentSection(ids: string[]) {
  const [current, setCurrent] = useState(ids[0]);
  const jumping = useRef(false);
  const key = ids.join(" ");

  useEffect(() => {
    const list = key.split(" ");
    const area = document.getElementById(list[0] ?? "")?.closest("main");
    if (!area) return;
    const look = () => {
      if (jumping.current) return;
      const line = area.getBoundingClientRect().top + READING;
      const above = list.filter((id) => (document.getElementById(id)?.getBoundingClientRect().top ?? Infinity) <= line);
      // The last sections may be too short to ever reach the line.
      const end = area.scrollTop > 0 && area.scrollTop + area.clientHeight >= area.scrollHeight - 2;
      setCurrent(end ? list.at(-1) : (above.at(-1) ?? list[0]));
    };
    const landed = () => {
      jumping.current = false;
    };
    area.addEventListener("scroll", look, { passive: true });
    area.addEventListener("scrollend", landed);
    // A wheel or a touch takes over from a jump that is still scrolling.
    area.addEventListener("wheel", landed, { passive: true });
    area.addEventListener("touchmove", landed, { passive: true });
    return () => {
      area.removeEventListener("scroll", look);
      area.removeEventListener("scrollend", landed);
      area.removeEventListener("wheel", landed);
      area.removeEventListener("touchmove", landed);
    };
  }, [key]);

  const jump = (id: string) => {
    const el = document.getElementById(id);
    if (!el) return;
    jumping.current = true;
    setCurrent(id);
    el.scrollIntoView({ behavior: "smooth", block: "start" });
    // The section, not its first control: the next key would edit a text field
    // unnoticed, or press a button. Tab goes on to the first control.
    el.focus({ preventScroll: true });
  };
  return { current, jump };
}

/**
 * The editor's section list: a card beside the sections, a strip above them
 * on a narrow screen. `showDone` marks finished sections too (a new service);
 * otherwise only the ones that need something.
 */
export function SectionRail({ groups, showDone }: { groups: RailGroup[]; showDone: boolean }) {
  const { current, jump } = useCurrentSection(groups.flatMap((g) => g.items.map((i) => i.domId)));
  const strip = useRef<HTMLElement>(null);

  // Keep the current entry in sight on the strip; it scrolls sideways only.
  useEffect(() => {
    const nav = strip.current;
    const on = nav?.querySelector<HTMLElement>("[aria-current]");
    if (nav && on && nav.scrollWidth > nav.clientWidth) nav.scrollTo({ left: on.offsetLeft - nav.clientWidth / 2 + on.offsetWidth / 2, behavior: "smooth" });
  }, [current]);

  return (
    <nav ref={strip} aria-label="Sections" className="srail">
      {groups.map((g) => (
        <div key={g.label} className="srail-group">
          {groups.length > 1 && (
            <div className="srail-hd">
              <b>{g.label}</b>
              <span>{g.note}</span>
            </div>
          )}
          <ul>
            {g.items.map((i) => (
              <li key={i.domId}>
                <button type="button" onClick={() => jump(i.domId)} aria-current={current === i.domId ? "location" : undefined}>
                  <i.icon className="i" aria-hidden />
                  <span className="trunc">{i.label}</span>
                  {i.status && (showDone || i.status !== "complete") && <StatusMark status={i.status} />}
                </button>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </nav>
  );
}

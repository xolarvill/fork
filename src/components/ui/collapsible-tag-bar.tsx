import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { cn } from "@/lib/utils";

export interface TagBarItem {
  key: string;
  label: string;
  count: number;
}

interface CollapsibleTagBarProps {
  items: TagBarItem[];
  activeKey: string;
  onSelect: (key: string) => void;
}

const GAP_PX = 6;
const TOGGLE_RESERVE_PX = 62;

export function CollapsibleTagBar({
  items,
  activeKey,
  onSelect,
}: CollapsibleTagBarProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const measureRef = useRef<HTMLDivElement | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [visibleCount, setVisibleCount] = useState<number>(items.length);

  const recompute = useCallback(() => {
    const container = containerRef.current;
    const measure = measureRef.current;
    if (!container || !measure) return;

    const maxWidth = container.clientWidth;
    if (maxWidth <= 0) return;

    const children = Array.from(measure.children) as HTMLElement[];
    if (children.length === 0) return;

    const widths = children.map((el) => el.getBoundingClientRect().width);
    const totalWidth =
      widths.reduce((sum, w) => sum + w, 0) +
      Math.max(0, widths.length - 1) * GAP_PX;

    if (totalWidth <= maxWidth) {
      setVisibleCount((prev) => (prev === items.length ? prev : items.length));
      return;
    }

    let used = 0;
    let fit = 0;
    for (let i = 0; i < widths.length; i++) {
      const next = used + (i === 0 ? 0 : GAP_PX) + widths[i];
      if (next + GAP_PX + TOGGLE_RESERVE_PX <= maxWidth) {
        used = next;
        fit++;
      } else {
        break;
      }
    }
    const clamped = Math.max(1, fit);
    setVisibleCount((prev) => (prev === clamped ? prev : clamped));
  }, [items.length]);

  useLayoutEffect(() => {
    recompute();
    const container = containerRef.current;
    if (!container || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => recompute());
    ro.observe(container);
    return () => ro.disconnect();
  }, [recompute, items]);

  const hasOverflow = visibleCount < items.length;
  const displayedItems = (() => {
    if (expanded || !hasOverflow) return items;
    const slice = items.slice(0, visibleCount);
    // Keep active tag visible even when collapsed if it fell into overflow.
    if (!slice.some((it) => it.key === activeKey)) {
      const activeItem = items.find((it) => it.key === activeKey);
      if (activeItem && slice.length > 1) {
        return [...slice.slice(0, slice.length - 1), activeItem];
      }
    }
    return slice;
  })();

  const hiddenCount = items.length - displayedItems.length;

  const renderPill = (item: TagBarItem, interactive = true) => {
    const active = item.key === activeKey;
    return (
      <button
        key={item.key}
        type={interactive ? "button" : undefined}
        tabIndex={interactive ? 0 : -1}
        onClick={interactive ? () => onSelect(item.key) : undefined}
        className={cn(
          "inline-flex shrink-0 items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium whitespace-nowrap transition-colors",
          interactive && "cursor-pointer",
          active
            ? "border-zinc-900 bg-zinc-900 text-white"
            : "border-zinc-200 bg-white text-zinc-600 hover:bg-zinc-50 hover:text-zinc-900",
        )}
      >
        <span>{item.label}</span>
        <span
          className={cn(
            "tabular-nums text-[11px]",
            active ? "text-zinc-300" : "text-zinc-400",
          )}
        >
          {item.count}
        </span>
      </button>
    );
  };

  return (
    <div ref={containerRef} className="relative w-full">
      {/* Hidden single-line measurement strip */}
      <div
        ref={measureRef}
        aria-hidden="true"
        className="pointer-events-none invisible fixed top-0 left-0 flex flex-nowrap gap-1.5"
      >
        {items.map((item) => renderPill(item, false))}
      </div>

      <div
        className={cn(
          "flex items-center gap-1.5",
          expanded ? "flex-wrap" : "flex-nowrap overflow-hidden",
        )}
      >
        {displayedItems.map((item) => renderPill(item))}

        {hasOverflow && !expanded && hiddenCount > 0 && (
          <button
            type="button"
            onClick={() => setExpanded(true)}
            className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-zinc-200 bg-zinc-50 px-2 py-1 text-xs font-medium whitespace-nowrap text-zinc-600 transition-colors hover:border-zinc-300 hover:bg-white hover:text-zinc-900 cursor-pointer"
          >
            <span className="tabular-nums">+{hiddenCount}</span>
            <ChevronDown className="h-3 w-3" />
          </button>
        )}

        {hasOverflow && expanded && (
          <button
            type="button"
            onClick={() => setExpanded(false)}
            className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-zinc-200 bg-zinc-50 px-2 py-1 text-xs font-medium whitespace-nowrap text-zinc-600 transition-colors hover:border-zinc-300 hover:bg-white hover:text-zinc-900 cursor-pointer"
          >
            收起
            <ChevronUp className="h-3 w-3" />
          </button>
        )}
      </div>
    </div>
  );
}

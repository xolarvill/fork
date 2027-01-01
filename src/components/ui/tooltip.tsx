import * as React from "react";
import { createPortal } from "react-dom";
import { HelpCircle } from "lucide-react";
import { cn } from "@/lib/utils";

interface TooltipProps {
  content: React.ReactNode;
  children: React.ReactElement;
  className?: string;
}

export function Tooltip({ content, children, className }: TooltipProps) {
  const [open, setOpen] = React.useState(false);
  const [coords, setCoords] = React.useState<{
    top: number;
    left: number;
    placement: "top" | "bottom";
  } | null>(null);
  const triggerRef = React.useRef<HTMLSpanElement | null>(null);
  const tooltipRef = React.useRef<HTMLDivElement | null>(null);

  const updatePosition = React.useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const tipWidth = tooltipRef.current?.offsetWidth ?? 240;
    const tipHeight = tooltipRef.current?.offsetHeight ?? 48;
    const margin = 8;
    const gap = 8;

    const spaceAbove = rect.top - margin;
    const placement: "top" | "bottom" =
      spaceAbove >= tipHeight + gap ? "top" : "bottom";

    const top =
      placement === "top" ? rect.top - gap - tipHeight : rect.bottom + gap;
    const centeredLeft = rect.left + rect.width / 2 - tipWidth / 2;
    const left = Math.min(
      Math.max(centeredLeft, margin),
      Math.max(margin, window.innerWidth - tipWidth - margin),
    );

    setCoords({ top, left, placement });
  }, []);

  React.useLayoutEffect(() => {
    if (!open) return;
    updatePosition();
    const frame = requestAnimationFrame(updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    window.addEventListener("resize", updatePosition);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", updatePosition, true);
      window.removeEventListener("resize", updatePosition);
    };
  }, [open, updatePosition]);

  return (
    <>
      <span
        ref={triggerRef}
        className={cn("inline-flex items-center", className)}
        onMouseEnter={() => setOpen(true)}
        onMouseLeave={() => setOpen(false)}
        onFocus={() => setOpen(true)}
        onBlur={() => setOpen(false)}
      >
        {children}
      </span>
      {open &&
        createPortal(
          <div
            ref={tooltipRef}
            role="tooltip"
            style={
              coords
                ? { top: coords.top, left: coords.left }
                : { top: -9999, left: -9999 }
            }
            className={cn(
              "pointer-events-none fixed z-[80] max-w-[260px] whitespace-pre-line rounded-lg border border-zinc-200/95 bg-white px-2.5 py-2 text-[11px] leading-relaxed font-normal text-zinc-600 shadow-[0_8px_24px_rgba(0,0,0,0.08)]",
              !coords && "opacity-0",
            )}
          >
            {content}
          </div>,
          document.body,
        )}
    </>
  );
}

export function InfoHint({
  text,
  className,
}: {
  text: string;
  className?: string;
}) {
  return (
    <Tooltip content={text}>
      <button
        type="button"
        aria-label={text}
        tabIndex={0}
        onClick={(e) => e.stopPropagation()}
        className={cn(
          "inline-flex items-center justify-center rounded-full text-zinc-400 transition-colors hover:text-zinc-700 focus:outline-none focus:text-zinc-700 cursor-help",
          className,
        )}
      >
        <HelpCircle className="h-3.5 w-3.5" />
      </button>
    </Tooltip>
  );
}

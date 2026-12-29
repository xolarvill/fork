import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const badgeVariants = cva(
  "inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-[11px] font-medium leading-4 whitespace-nowrap",
  {
    variants: {
      variant: {
        default: "bg-zinc-100 text-zinc-700 border-zinc-200",
        outline: "bg-white text-zinc-600 border-zinc-200",
        emerald: "bg-emerald-50 text-emerald-700 border-emerald-200/80",
        amber: "bg-amber-50 text-amber-700 border-amber-200/80",
        rose: "bg-rose-50 text-rose-700 border-rose-200/80",
        sky: "bg-sky-50 text-sky-700 border-sky-200/80",
        violet: "bg-violet-50 text-violet-700 border-violet-200/80",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  },
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLSpanElement>,
    VariantProps<typeof badgeVariants> {}

export function Badge({ className, variant, ...props }: BadgeProps) {
  return <span className={cn(badgeVariants({ variant }), className)} {...props} />;
}

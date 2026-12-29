import { useMemo, useState } from "react";
import {
  CheckCircle2,
  EyeOff,
  FileOutput,
  KeyRound,
  Play,
  ShieldX,
  Sparkles,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/primitives";
import { cn, formatClockTime } from "@/lib/utils";
import type { ActivityEntry, ActivityType } from "@/types/fork";

type FilterKey = "all" | "approvals" | "runs" | "redactions" | "env";

const TYPE_META: Record<
  ActivityType,
  { label: string; badgeVariant: "emerald" | "amber" | "rose" | "sky" | "default"; icon: typeof CheckCircle2 }
> = {
  approval: { label: "批量授权", badgeVariant: "emerald", icon: CheckCircle2 },
  once: { label: "仅本次", badgeVariant: "sky", icon: Sparkles },
  rejected: { label: "已拒绝/吊销", badgeVariant: "rose", icon: ShieldX },
  silent_run: { label: "静默运行", badgeVariant: "default", icon: Play },
  redaction: { label: "输出脱敏", badgeVariant: "amber", icon: EyeOff },
  env_export: { label: "导出副本", badgeVariant: "amber", icon: FileOutput },
  env_cleanup: { label: "清理副本", badgeVariant: "emerald", icon: CheckCircle2 },
  vault: { label: "金库变更", badgeVariant: "default", icon: KeyRound },
};

export function ActivityView({ activities }: { activities: ActivityEntry[] }) {
  const [filter, setFilter] = useState<FilterKey>("all");

  const filtered = useMemo(() => {
    return activities.filter((a) => {
      if (filter === "all") return true;
      if (filter === "approvals") return ["approval", "once", "rejected"].includes(a.type);
      if (filter === "runs") return a.type === "silent_run" || a.type === "redaction";
      if (filter === "redactions") return a.type === "redaction";
      if (filter === "env") return a.type === "env_export" || a.type === "env_cleanup";
      return true;
    });
  }, [activities, filter]);

  const redactionTotal = activities.reduce(
    (sum, a) => sum + (a.redactionCount ?? 0),
    0,
  );

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-200/80 bg-white px-7 py-5">
        <div>
          <h1 className="text-[18px] font-semibold tracking-tight text-zinc-900">
            活动日志
          </h1>
          <p className="mt-0.5 text-[13px] text-zinc-500">
            本机只读审计轨迹，记录每一次授权、静默运行与明文输出拦截。
          </p>
        </div>
        <Badge variant="amber" className="py-1 text-xs">
          <EyeOff className="h-3 w-3" />
          已累计拦截 {redactionTotal} 处明文输出
        </Badge>
      </header>

      <div className="flex-1 overflow-y-auto px-7 py-5">
        <div className="mb-4 flex flex-wrap items-center gap-1.5">
          {(
            [
              ["all", "全部"],
              ["approvals", "审批授权"],
              ["runs", "静默运行"],
              ["redactions", "输出脱敏"],
              ["env", "副本操作"],
            ] as const
          ).map(([key, label]) => (
            <button
              key={key}
              type="button"
              onClick={() => setFilter(key)}
              className={cn(
                "rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer",
                filter === key
                  ? "border-zinc-900 bg-zinc-900 text-white"
                  : "border-zinc-200 bg-white text-zinc-600 hover:bg-zinc-50",
              )}
            >
              {label}
            </button>
          ))}
        </div>

        <Card className="divide-y divide-zinc-100 overflow-hidden">
          {filtered.length === 0 ? (
            <div className="py-14 text-center text-xs text-zinc-400">
              当前筛选下暂无记录
            </div>
          ) : (
            filtered.map((entry) => {
              const meta = TYPE_META[entry.type];
              const Icon = meta.icon;
              return (
                <div
                  key={entry.id}
                  className="flex items-start justify-between gap-4 px-5 py-3.5 transition-colors hover:bg-zinc-50/70"
                >
                  <div className="flex min-w-0 items-start gap-3">
                    <div
                      className={cn(
                        "mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border",
                        entry.type === "redaction" || entry.type === "env_export"
                          ? "border-amber-200 bg-amber-50 text-amber-700"
                          : entry.type === "approval" || entry.type === "env_cleanup"
                            ? "border-emerald-200 bg-emerald-50 text-emerald-700"
                            : entry.type === "rejected"
                              ? "border-rose-200 bg-rose-50 text-rose-700"
                              : "border-zinc-200 bg-zinc-50 text-zinc-600",
                      )}
                    >
                      <Icon className="h-3.5 w-3.5" />
                    </div>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <Badge variant={meta.badgeVariant}>{meta.label}</Badge>
                        {entry.projectName && (
                          <span className="text-[13px] font-semibold text-zinc-900">
                            {entry.projectName}
                          </span>
                        )}
                        {entry.redactionCount ? (
                          <Badge variant="amber">
                            *** 已打码 {entry.redactionCount} 处
                          </Badge>
                        ) : null}
                      </div>
                      <p className="mt-1 text-[13px] text-zinc-600">
                        {entry.summary}
                      </p>
                      {entry.profileSlugs.length > 0 && (
                        <div className="mt-1.5 flex flex-wrap gap-1">
                          {entry.profileSlugs.map((slug) => (
                            <code
                              key={slug}
                              className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-[11px] text-zinc-600"
                            >
                              {slug}
                            </code>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>

                  <span className="shrink-0 whitespace-nowrap font-mono text-[11px] text-zinc-400">
                    {formatClockTime(entry.timestamp)}
                  </span>
                </div>
              );
            })
          )}
        </Card>
      </div>
    </div>
  );
}

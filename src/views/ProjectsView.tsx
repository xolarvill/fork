import { useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  FileCode2,
  FileOutput,
  FolderGit2,
  Play,
  ShieldOff,
  Trash2,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, Switch } from "@/components/ui/primitives";
import { Modal } from "@/components/ui/modal";
import { projectToEnvPreview, projectToForkToml } from "@/lib/forkToml";
import { CATEGORY_META, cn, formatRelativeTime } from "@/lib/utils";
import type { ProjectBinding, SecretProfile } from "@/types/fork";

interface ProjectsViewProps {
  projects: ProjectBinding[];
  profiles: SecretProfile[];
  onToggleStatus: (projectId: string) => void;
  onRevokeProject: (projectId: string) => void;
  onSimulateRun: (projectId: string) => void;
  onToggleEnvEscapeHatch: (projectId: string) => void;
}

export function ProjectsView({
  projects,
  profiles,
  onToggleStatus,
  onRevokeProject,
  onSimulateRun,
  onToggleEnvEscapeHatch,
}: ProjectsViewProps) {
  const [tomlModal, setTomlModal] = useState<ProjectBinding | null>(null);
  const [copied, setCopied] = useState(false);

  const profileMap = new Map(profiles.map((p) => [p.id, p]));

  const copyText = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard fallback ignored in MVP
    }
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-200/80 bg-white px-7 py-5">
        <div>
          <h1 className="text-[18px] font-semibold tracking-tight text-zinc-900">
            项目绑定
          </h1>
          <p className="mt-0.5 text-[13px] text-zinc-500">
            所有项目代码保持零适配。已批准的项目日常通过 <code className="rounded bg-zinc-100 px-1 py-0.5 font-mono text-[12px] text-zinc-700">fork run</code> 静默放行，不弹任何窗口。
          </p>
        </div>
        <Badge variant="outline" className="py-1 text-xs">
          已绑定 {projects.length} 个项目
        </Badge>
      </header>

      <div className="flex-1 overflow-y-auto px-7 py-5">
        {projects.length === 0 ? (
          <Card className="flex flex-col items-center justify-center py-16 text-center">
            <FolderGit2 className="mb-2 h-8 w-8 text-zinc-300" />
            <p className="text-sm font-medium text-zinc-700">暂无已绑定项目</p>
            <p className="mt-1 text-xs text-zinc-400">
              点击左下角「模拟 Agent 批量请求」体验一次完整授权流程。
            </p>
          </Card>
        ) : (
          <div className="space-y-3.5">
            {projects.map((proj) => {
              const envCount = proj.bindings.reduce(
                (acc, b) => acc + b.mappings.filter((m) => !m.isFile).length,
                0,
              );
              const fileCount = proj.bindings.reduce(
                (acc, b) => acc + b.mappings.filter((m) => m.isFile).length,
                0,
              );

              return (
                <Card key={proj.id} className="overflow-hidden">
                  <div className="flex flex-wrap items-start justify-between gap-3 px-5 pt-4 pb-3">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2.5">
                        <h3 className="text-[15px] font-semibold text-zinc-900">
                          {proj.name}
                        </h3>
                        <Badge
                          variant={proj.status === "active" ? "emerald" : "amber"}
                        >
                          {proj.status === "active" ? "静默放行中" : "已暂停"}
                        </Badge>
                        {proj.hasLocalEnvCopy && (
                          <Badge variant="amber">
                            <AlertTriangle className="h-3 w-3" />
                            存在本地 .env 副本
                          </Badge>
                        )}
                      </div>
                      <p className="mt-1 font-mono text-xs text-zinc-400">
                        {proj.path}
                      </p>
                    </div>

                    <div className="flex items-center gap-3">
                      <div className="flex items-center gap-2 text-xs text-zinc-500">
                        <span>{proj.status === "active" ? "允许调用" : "已暂停"}</span>
                        <Switch
                          checked={proj.status === "active"}
                          onCheckedChange={() => onToggleStatus(proj.id)}
                        />
                      </div>
                    </div>
                  </div>

                  {/* Bound profiles */}
                  <div className="flex flex-wrap items-center gap-2 px-5 pb-3.5">
                    {proj.bindings.map((b) => {
                      const p = profileMap.get(b.profileId);
                      const catMeta = p ? CATEGORY_META[p.category] : CATEGORY_META.custom;
                      return (
                        <div
                          key={b.slot}
                          className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-200/90 bg-zinc-50 px-2.5 py-1 text-xs"
                        >
                          <span
                            className={cn("h-1.5 w-1.5 rounded-full", catMeta.dotClass)}
                          />
                          <span className="font-mono text-[11px] text-zinc-500">
                            {b.slot}
                          </span>
                          <span className="text-zinc-300">→</span>
                          <span className="font-medium text-zinc-800">
                            {p?.slug ?? b.profileId}
                          </span>
                        </div>
                      );
                    })}
                    <span className="ml-auto text-xs text-zinc-400">
                      {envCount} 环境变量{fileCount > 0 ? ` · ${fileCount} 临时文件` : ""} · 上次使用{" "}
                      {formatRelativeTime(proj.lastUsedAt)}
                    </span>
                  </div>

                  {/* Optional amber warning banner for .env escape hatch */}
                  {proj.hasLocalEnvCopy && (
                    <div className="mx-5 mb-3.5 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-200 bg-amber-50/90 px-3.5 py-2 text-xs text-amber-800">
                      <div className="flex items-center gap-2">
                        <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-amber-600" />
                        <span>
                          已手动导出明文副本至{" "}
                          <code className="font-mono text-[11px]">
                            {proj.localEnvPath}
                          </code>
                          ，AI Agent 与本地脚本可直接读取。
                        </span>
                      </div>
                      <Button
                        variant="amber"
                        size="sm"
                        onClick={() => onToggleEnvEscapeHatch(proj.id)}
                      >
                        <Trash2 className="h-3 w-3" />
                        一键回收
                      </Button>
                    </div>
                  )}

                  {/* Action bar */}
                  <div className="flex flex-wrap items-center justify-between gap-2 border-t border-zinc-100 bg-zinc-50/60 px-5 py-2.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => setTomlModal(proj)}
                      >
                        <FileCode2 className="h-3.5 w-3.5" />
                        查看 fork.toml
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => onSimulateRun(proj.id)}
                      >
                        <Play className="h-3 w-3" />
                        模拟静默运行
                      </Button>
                    </div>

                    <div className="flex items-center gap-1.5">
                      {!proj.hasLocalEnvCopy && (
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => onToggleEnvEscapeHatch(proj.id)}
                          className="text-zinc-500"
                        >
                          <FileOutput className="h-3.5 w-3.5" />
                          临时导出 .env
                        </Button>
                      )}
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => onRevokeProject(proj.id)}
                        className="text-zinc-500 hover:bg-rose-50 hover:text-rose-600"
                      >
                        <ShieldOff className="h-3.5 w-3.5" />
                        吊销
                      </Button>
                    </div>
                  </div>
                </Card>
              );
            })}
          </div>
        )}
      </div>

      <Modal
        open={!!tomlModal}
        onClose={() => {
          setTomlModal(null);
          setCopied(false);
        }}
        title={tomlModal ? `${tomlModal.name} · fork.toml` : ""}
        description="无明文声明文件，可安心提交到 Git 仓库；换电脑配对后自动接通。"
        maxWidth="max-w-lg"
        footer={
          <>
            <Button
              variant="outline"
              onClick={() =>
                tomlModal && copyText(projectToForkToml(tomlModal, profiles))
              }
            >
              {copied ? (
                <>
                  <Check className="h-3.5 w-3.5 text-emerald-600" />
                  已复制
                </>
              ) : (
                <>
                  <Copy className="h-3.5 w-3.5" />
                  复制 fork.toml
                </>
              )}
            </Button>
            <Button onClick={() => setTomlModal(null)}>关闭</Button>
          </>
        }
      >
        {tomlModal && (
          <div className="space-y-4">
            <pre className="overflow-x-auto rounded-xl border border-zinc-200 bg-zinc-50 p-4 font-mono text-xs leading-relaxed text-zinc-800">
              {projectToForkToml(tomlModal, profiles)}
            </pre>
            {tomlModal.hasLocalEnvCopy && (
              <div>
                <p className="mb-1.5 text-xs font-medium text-amber-700">
                  逃生舱 .env 副本预览（脱敏）
                </p>
                <pre className="overflow-x-auto rounded-xl border border-amber-200 bg-amber-50/50 p-3 font-mono text-[11px] leading-relaxed text-amber-900">
                  {projectToEnvPreview(tomlModal, profiles)}
                </pre>
              </div>
            )}
          </div>
        )}
      </Modal>
    </div>
  );
}

import { useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronUp,
  Fingerprint,
  RotateCcw,
  Terminal,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, Switch } from "@/components/ui/primitives";
import { SKILL_MD_PREVIEW } from "@/data/mockSeed";
import type { AutoLockPolicy, SkillClient, VaultSettings } from "@/types/fork";

interface SettingsViewProps {
  settings: VaultSettings;
  skillClients: SkillClient[];
  onChangeSettings: (next: VaultSettings) => void;
  onToggleSkillInstall: (clientId: string) => void;
  onResetDemo: () => void;
}

const LOCK_OPTIONS: { value: AutoLockPolicy; label: string }[] = [
  { value: "screen_lock", label: "系统锁屏时自动锁定" },
  { value: "4h", label: "4 小时后锁定" },
  { value: "8h", label: "8 小时后锁定（推荐）" },
  { value: "24h", label: "24 小时后锁定" },
  { value: "manual", label: "仅手动锁定" },
];

export function SettingsView({
  settings,
  skillClients,
  onChangeSettings,
  onToggleSkillInstall,
  onResetDemo,
}: SettingsViewProps) {
  const [showSkillMd, setShowSkillMd] = useState(false);

  return (
    <div className="flex h-full flex-col">
      <header className="border-b border-zinc-200/80 bg-white px-7 py-5">
        <h1 className="text-[18px] font-semibold tracking-tight text-zinc-900">
          设置
        </h1>
        <p className="mt-0.5 text-[13px] text-zinc-500">
          控制解锁节奏、托盘常驻行为与 AI Agent Skill 一键接入。
        </p>
      </header>

      <div className="flex-1 space-y-5 overflow-y-auto px-7 py-5">
        <div className="max-w-3xl space-y-5">
          {/* Vault unlock policy */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3.5">
              <h2 className="text-[14px] font-semibold text-zinc-900">
                解锁与弹窗策略
              </h2>
              <p className="mt-0.5 text-xs text-zinc-500">
                将「解锁金库」与「项目授权」解耦，减少日常打扰。
              </p>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3.5">
              <div>
                <p className="text-[13px] font-medium text-zinc-900">
                  自动锁定周期
                </p>
                <p className="text-xs text-zinc-500">
                  在会话有效期内，批准新项目无需重复刷指纹。
                </p>
              </div>
              <select
                value={settings.autoLockPolicy}
                onChange={(e) =>
                  onChangeSettings({
                    ...settings,
                    autoLockPolicy: e.target.value as AutoLockPolicy,
                  })
                }
                className="h-8 rounded-lg border border-zinc-200 bg-white px-2.5 text-xs font-medium text-zinc-800 focus:border-zinc-400 focus:outline-none"
              >
                {LOCK_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3.5">
              <div className="flex items-start gap-2.5">
                <Fingerprint className="mt-0.5 h-4 w-4 text-zinc-500" />
                <div>
                  <div className="flex items-center gap-2">
                    <p className="text-[13px] font-medium text-zinc-900">
                      Windows Hello 生物识别
                    </p>
                    <Badge variant="outline">MVP 模拟</Badge>
                  </div>
                  <p className="text-xs text-zinc-500">
                    锁定时新请求会在同一个弹窗内合并完成解锁与批量批准。
                  </p>
                </div>
              </div>
              <Switch
                checked={settings.biometricEnabled}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, biometricEnabled: v })
                }
              />
            </div>
          </Card>

          {/* Tray residency */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3.5">
              <h2 className="text-[14px] font-semibold text-zinc-900">
                托盘常驻
              </h2>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3.5">
              <div>
                <p className="text-[13px] font-medium text-zinc-900">
                  开机自动启动
                </p>
                <p className="text-xs text-zinc-500">
                  登录系统后静默挂在右下角托盘，不主动弹出主窗口。
                </p>
              </div>
              <Switch
                checked={settings.launchAtLogin}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, launchAtLogin: v })
                }
              />
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3.5">
              <div>
                <p className="text-[13px] font-medium text-zinc-900">
                  关闭主窗口时最小化到托盘
                </p>
                <p className="text-xs text-zinc-500">
                  保持 24/7 常驻待命；可通过托盘右键菜单完全退出。
                </p>
              </div>
              <Switch
                checked={settings.closeToTray}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, closeToTray: v })
                }
              />
            </div>
          </Card>

          {/* One-click Agent Skill installer */}
          <Card className="overflow-hidden">
            <div className="flex items-center justify-between border-b border-zinc-100 px-5 py-3.5">
              <div>
                <div className="flex items-center gap-2">
                  <Terminal className="h-4 w-4 text-zinc-600" />
                  <h2 className="text-[14px] font-semibold text-zinc-900">
                    Agent Skill 一键接入
                  </h2>
                </div>
                <p className="mt-0.5 text-xs text-zinc-500">
                  自动向本机 Coding Agent 写入 <code className="font-mono text-[11px]">SKILL.md</code>，教会它们在不读取明文的前提下完成绑定与运行。
                </p>
              </div>
            </div>
            <div className="divide-y divide-zinc-100">
              {skillClients.map((client) => (
                <div
                  key={client.id}
                  className="flex items-center justify-between gap-4 px-5 py-3"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-[13px] font-medium text-zinc-900">
                        {client.name}
                      </span>
                      {client.detected ? (
                        <Badge variant="outline">已检测</Badge>
                      ) : (
                        <Badge variant="default">未检测</Badge>
                      )}
                    </div>
                    <p className="mt-0.5 truncate font-mono text-[11px] text-zinc-400">
                      {client.skillPath}
                    </p>
                  </div>
                  <Button
                    variant={client.installed ? "secondary" : "default"}
                    size="sm"
                    onClick={() => onToggleSkillInstall(client.id)}
                  >
                    {client.installed ? (
                      <>
                        <Check className="h-3 w-3 text-emerald-600" />
                        已同步
                      </>
                    ) : (
                      "一键安装"
                    )}
                  </Button>
                </div>
              ))}
            </div>
            <div className="border-t border-zinc-100 bg-zinc-50/70 px-5 py-2.5">
              <button
                type="button"
                onClick={() => setShowSkillMd((v) => !v)}
                className="flex items-center gap-1.5 text-xs font-medium text-zinc-600 transition-colors hover:text-zinc-900 cursor-pointer"
              >
                {showSkillMd ? (
                  <ChevronUp className="h-3.5 w-3.5" />
                ) : (
                  <ChevronDown className="h-3.5 w-3.5" />
                )}
                预览 SKILL.md 内容
              </button>
              {showSkillMd && (
                <pre className="mt-2.5 overflow-x-auto rounded-lg border border-zinc-200 bg-white p-3 font-mono text-[11px] leading-relaxed text-zinc-700">
                  {SKILL_MD_PREVIEW}
                </pre>
              )}
            </div>
          </Card>

          {/* MVP Demo reset */}
          <Card className="flex items-center justify-between gap-4 px-5 py-3.5">
            <div>
              <p className="text-[13px] font-medium text-zinc-900">
                重置演示数据（Stage 0 UX MVP）
              </p>
              <p className="text-xs text-zinc-500">
                恢复默认的 Shopify / GA4 / GSC / OpenAI / Stripe 凭证包与项目绑定。
              </p>
            </div>
            <Button variant="outline" size="sm" onClick={onResetDemo}>
              <RotateCcw className="h-3.5 w-3.5" />
              重置数据
            </Button>
          </Card>
        </div>
      </div>
    </div>
  );
}

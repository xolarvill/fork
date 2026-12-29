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
  { value: "screen_lock", label: "锁屏时锁定" },
  { value: "4h", label: "4 小时" },
  { value: "8h", label: "8 小时" },
  { value: "24h", label: "24 小时" },
  { value: "manual", label: "仅手动" },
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
      <header className="border-b border-zinc-200/80 bg-white px-7 pt-1 pb-4">
        <h1 className="text-[18px] font-semibold tracking-tight text-zinc-900">
          设置
        </h1>
      </header>

      <div className="flex-1 overflow-y-auto px-7 py-5">
        <div className="max-w-3xl space-y-5">
          {/* Security */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3">
              <h2 className="text-[13px] font-semibold text-zinc-900">安全</h2>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">自动锁定</span>
              <select
                value={settings.autoLockPolicy}
                onChange={(e) =>
                  onChangeSettings({
                    ...settings,
                    autoLockPolicy: e.target.value as AutoLockPolicy,
                  })
                }
                className="h-8 rounded-lg border border-zinc-200 bg-white px-2.5 text-xs font-medium text-zinc-800 focus:border-zinc-400 focus:outline-none cursor-pointer"
              >
                {LOCK_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <div className="flex items-center gap-2">
                <Fingerprint className="h-4 w-4 text-zinc-500" />
                <span className="text-[13px] text-zinc-800">Windows Hello</span>
                <Badge variant="outline">模拟</Badge>
              </div>
              <Switch
                checked={settings.biometricEnabled}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, biometricEnabled: v })
                }
              />
            </div>
          </Card>

          {/* Residency */}
          <Card className="divide-y divide-zinc-100">
            <div className="px-5 py-3">
              <h2 className="text-[13px] font-semibold text-zinc-900">常驻</h2>
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">开机自启</span>
              <Switch
                checked={settings.launchAtLogin}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, launchAtLogin: v })
                }
              />
            </div>
            <div className="flex items-center justify-between gap-4 px-5 py-3">
              <span className="text-[13px] text-zinc-800">关闭时隐藏到托盘</span>
              <Switch
                checked={settings.closeToTray}
                onCheckedChange={(v) =>
                  onChangeSettings({ ...settings, closeToTray: v })
                }
              />
            </div>
          </Card>

          {/* Agent Skills */}
          <Card className="overflow-hidden">
            <div className="flex items-center gap-2 border-b border-zinc-100 px-5 py-3">
              <Terminal className="h-4 w-4 text-zinc-500" />
              <h2 className="text-[13px] font-semibold text-zinc-900">
                Agent Skill
              </h2>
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
                      <Badge variant={client.detected ? "outline" : "default"}>
                        {client.detected ? "已检测" : "未检测"}
                      </Badge>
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
                      "安装"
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
                SKILL.md
              </button>
              {showSkillMd && (
                <pre className="mt-2.5 overflow-x-auto rounded-lg border border-zinc-200 bg-white p-3 font-mono text-[11px] leading-relaxed text-zinc-700">
                  {SKILL_MD_PREVIEW}
                </pre>
              )}
            </div>
          </Card>

          {/* Reset */}
          <Card className="flex items-center justify-between gap-4 px-5 py-3">
            <span className="text-[13px] text-zinc-800">演示数据</span>
            <Button variant="outline" size="sm" onClick={onResetDemo}>
              <RotateCcw className="h-3.5 w-3.5" />
              重置
            </Button>
          </Card>
        </div>
      </div>
    </div>
  );
}

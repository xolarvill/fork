import { useEffect, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  ChevronDown,
  ChevronUp,
  Cloud,
  FolderSync,
  ShieldCheck,
} from "lucide-react";
import {
  createEmptySyncConfig,
  normalizeSyncConfig,
  SyncConfigForm,
} from "@/components/SyncConfigForm";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Modal } from "@/components/ui/modal";
import { Switch } from "@/components/ui/primitives";
import { InfoHint } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import type {
  RemoteProbeResult,
  SyncAccessMode,
  SyncConfig,
  SyncProviderKind,
} from "@/types/fork";

interface CloudSyncWizardModalProps {
  open: boolean;
  initialConfig: SyncConfig;
  localVaultId: string;
  previewMode?: boolean;
  onClose: () => void;
  onTestConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
  onComplete: (config: SyncConfig) => Promise<void>;
}

const WIZARD_STEPS = [
  { id: "provider", title: "选择方式" },
  { id: "connect", title: "连接配置" },
  { id: "confirm", title: "确认启用" },
] as const;

export function CloudSyncWizardModal({
  open,
  initialConfig,
  localVaultId,
  previewMode = false,
  onClose,
  onTestConnection,
  onComplete,
}: CloudSyncWizardModalProps) {
  const [step, setStep] = useState(0);
  const [draft, setDraft] = useState<SyncConfig>(() =>
    createEmptySyncConfig("cloudflare_r2"),
  );
  const [showR2Guide, setShowR2Guide] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const normalized = normalizeSyncConfig(initialConfig);
    setDraft({
      ...normalized,
      provider:
        normalized.provider === "disabled"
          ? "cloudflare_r2"
          : normalized.provider,
    });
    setStep(0);
    setShowR2Guide(false);
    setSaving(false);
    setError(null);
  }, [open, initialConfig]);

  const setProvider = (provider: SyncProviderKind) => {
    setError(null);
    setDraft((prev) => ({ ...prev, provider }));
  };

  const setMode = (mode: SyncAccessMode) => {
    setDraft((prev) => ({ ...prev, mode }));
  };

  const r2 = draft.r2 ?? createEmptySyncConfig("cloudflare_r2").r2!;
  const lf =
    draft.localFolder ?? createEmptySyncConfig("local_folder").localFolder!;

  const canProceedConnect =
    draft.provider === "cloudflare_r2"
      ? Boolean(
          r2.endpoint.trim() &&
            r2.bucket.trim() &&
            r2.accessKeyId.trim() &&
            r2.secretAccessKey.trim(),
        )
      : draft.provider === "local_folder"
        ? Boolean(lf.folderPath.trim())
        : false;

  const effectiveVaultId =
    draft.provider === "cloudflare_r2"
      ? r2.vaultId?.trim() || localVaultId
      : lf.vaultId?.trim() || localVaultId;

  const usingAutoVaultId =
    draft.provider === "cloudflare_r2"
      ? !r2.vaultId?.trim()
      : !lf.vaultId?.trim();

  const handleFinish = async () => {
    if (previewMode) {
      onClose();
      return;
    }
    setError(null);
    setSaving(true);
    try {
      await onComplete(draft);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="配置云同步"
      maxWidth="max-w-xl"
      footer={
        <div className="flex w-full items-center justify-between gap-2">
          <div>
            {step > 0 ? (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={saving}
                onClick={() => {
                  setError(null);
                  setStep((s) => Math.max(0, s - 1));
                }}
              >
                <ArrowLeft className="h-3.5 w-3.5" />
                上一步
              </Button>
            ) : (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={saving}
                onClick={onClose}
              >
                取消
              </Button>
            )}
          </div>
          <div>
            {step < WIZARD_STEPS.length - 1 ? (
              <Button
                type="button"
                size="sm"
                disabled={!previewMode && step === 1 && !canProceedConnect}
                onClick={() => {
                  setError(null);
                  setStep((s) => Math.min(WIZARD_STEPS.length - 1, s + 1));
                }}
              >
                下一步
                <ArrowRight className="h-3.5 w-3.5" />
              </Button>
            ) : (
              <Button
                type="button"
                size="sm"
                disabled={saving}
                onClick={() => void handleFinish()}
              >
                <ShieldCheck className="h-3.5 w-3.5" />
                {previewMode
                  ? "完成预览"
                  : saving
                    ? "正在保存并同步..."
                    : "保存并立即同步"}
              </Button>
            )}
          </div>
        </div>
      }
    >
      <div className="space-y-5">
        {previewMode && (
          <div className="rounded-lg border border-amber-200/80 bg-amber-50/70 px-3 py-1.5 text-center text-[11px] font-medium text-amber-800">
            预览模式 · 不会保存或修改云同步配置
          </div>
        )}
        {/* Step pills */}
        <div className="flex items-center justify-center gap-2">
          {WIZARD_STEPS.map((s, idx) => {
            const isCurrent = idx === step;
            const isDone = idx < step;
            return (
              <div key={s.id} className="flex items-center gap-2">
                <span
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-medium transition-colors",
                    isCurrent
                      ? "bg-zinc-900 text-white"
                      : isDone
                        ? "bg-emerald-50 text-emerald-700"
                        : "bg-zinc-100 text-zinc-400",
                  )}
                >
                  <span className="tabular-nums">
                    {isDone ? <Check className="h-3 w-3" /> : idx + 1}
                  </span>
                  <span>{s.title}</span>
                </span>
                {idx < WIZARD_STEPS.length - 1 && (
                  <span className="h-px w-4 bg-zinc-200" />
                )}
              </div>
            );
          })}
        </div>

        {/* Step 1: Provider & Mode */}
        {step === 0 && (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3">
              <button
                type="button"
                onClick={() => setProvider("cloudflare_r2")}
                className={cn(
                  "flex flex-col items-start rounded-xl border p-4 text-left transition-all cursor-pointer",
                  draft.provider === "cloudflare_r2"
                    ? "border-zinc-900 bg-white shadow-[0_1px_4px_rgba(0,0,0,0.06)]"
                    : "border-zinc-200 bg-zinc-50/70 hover:border-zinc-300 hover:bg-white",
                )}
              >
                <div className="flex w-full items-center justify-between gap-2">
                  <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-zinc-200 bg-zinc-50 text-zinc-700">
                    <Cloud className="h-4 w-4" />
                  </div>
                  <Badge variant="emerald">推荐</Badge>
                </div>
                <span className="mt-3 text-[13px] font-semibold text-zinc-900">
                  Cloudflare R2
                </span>
                <span className="mt-1 text-[11px] leading-relaxed text-zinc-500">
                  免费 10 GB · 多机同步与团队只读分发
                </span>
              </button>

              <button
                type="button"
                onClick={() => setProvider("local_folder")}
                className={cn(
                  "flex flex-col items-start rounded-xl border p-4 text-left transition-all cursor-pointer",
                  draft.provider === "local_folder"
                    ? "border-zinc-900 bg-white shadow-[0_1px_4px_rgba(0,0,0,0.06)]"
                    : "border-zinc-200 bg-zinc-50/70 hover:border-zinc-300 hover:bg-white",
                )}
              >
                <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-zinc-200 bg-zinc-50 text-zinc-700">
                  <FolderSync className="h-4 w-4" />
                </div>
                <span className="mt-3 text-[13px] font-semibold text-zinc-900">
                  本地同步目录
                </span>
                <span className="mt-1 text-[11px] leading-relaxed text-zinc-500">
                  依托 iCloud Drive / OneDrive / Dropbox 自动同步
                </span>
              </button>
            </div>

            <div className="flex items-center justify-between gap-3 rounded-xl border border-zinc-200/80 bg-zinc-50/60 px-4 py-3">
              <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-700">
                <span>访问模式</span>
                <InfoHint text={"读写：个人多机双向同步或团队管理员维护。\n只读：团队成员拉取共享凭证，本地修改不会覆盖云端（推荐搭配 R2 只读 Token）。"} />
              </div>
              <div className="flex items-center rounded-lg border border-zinc-200 bg-white p-0.5 text-[11px]">
                {(
                  [
                    ["read_write", "读写（个人多机 / 管理员）"],
                    ["read_only", "只读（团队成员拉取）"],
                  ] as const
                ).map(([mode, label]) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => setMode(mode)}
                    className={cn(
                      "rounded-md px-2.5 py-1 font-medium transition-colors cursor-pointer",
                      draft.mode === mode
                        ? "bg-zinc-900 text-white"
                        : "text-zinc-500 hover:text-zinc-900",
                    )}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* Step 2: Connection details */}
        {step === 1 && (
          <div className="space-y-3">
            {draft.provider === "cloudflare_r2" && (
              <div className="rounded-lg border border-zinc-200/80 bg-zinc-50/70 px-3 py-2">
                <button
                  type="button"
                  onClick={() => setShowR2Guide((v) => !v)}
                  className="flex w-full items-center justify-between text-xs font-medium text-zinc-700 hover:text-zinc-900 cursor-pointer"
                >
                  <span>如何获取 R2 凭据？</span>
                  {showR2Guide ? (
                    <ChevronUp className="h-3.5 w-3.5 text-zinc-400" />
                  ) : (
                    <ChevronDown className="h-3.5 w-3.5 text-zinc-400" />
                  )}
                </button>
                {showR2Guide && (
                  <ol className="mt-2 list-decimal space-y-1 pl-4 text-[11px] leading-relaxed text-zinc-600">
                    <li>开通 Cloudflare R2 并新建一个私有存储桶（如 fork-vault）。</li>
                    <li>
                      在 Manage R2 API Tokens 创建仅限该桶的{" "}
                      <span className="font-medium text-zinc-800">
                        {draft.mode === "read_only"
                          ? "Object Read"
                          : "Object Read & Write"}
                      </span>{" "}
                      Token。
                    </li>
                    <li>将 Endpoint、Bucket 与密钥填入下方，点击「测试连接」。</li>
                  </ol>
                )}
              </div>
            )}

            <SyncConfigForm
              hideProviderSelector
              hideModeSelector
              value={draft}
              onChange={setDraft}
              onTestConnection={onTestConnection}
            />
          </div>
        )}

        {/* Step 3: Confirm & enable */}
        {step === 2 && (
          <div className="space-y-3.5">
            <div className="divide-y divide-zinc-100 rounded-xl border border-zinc-200/90 bg-zinc-50/50 text-xs">
              <div className="flex items-center justify-between gap-4 px-4 py-2.5">
                <span className="text-zinc-500">存储方式</span>
                <span className="font-medium text-zinc-900">
                  {draft.provider === "cloudflare_r2"
                    ? "Cloudflare R2"
                    : "本地同步目录"}
                </span>
              </div>
              <div className="flex items-center justify-between gap-4 px-4 py-2.5">
                <span className="text-zinc-500">目标位置</span>
                <code className="max-w-[68%] truncate font-mono text-[11px] text-zinc-700">
                  {draft.provider === "cloudflare_r2"
                    ? `${r2.endpoint.trim()} / ${r2.bucket.trim()}`
                    : lf.folderPath.trim()}
                </code>
              </div>
              <div className="flex items-center justify-between gap-4 px-4 py-2.5">
                <span className="text-zinc-500">访问模式</span>
                <Badge variant={draft.mode === "read_only" ? "default" : "emerald"}>
                  {draft.mode === "read_only" ? "只读" : "读写"}
                </Badge>
              </div>
              <div className="flex items-center justify-between gap-4 px-4 py-2.5">
                <span className="flex items-center gap-1.5 text-zinc-500">
                  <span>Vault ID</span>
                  <InfoHint text="唯一标识云端密文文件。第二台设备或团队成员填相同 ID 即可指向同一金库。" />
                </span>
                <div className="flex items-center gap-1.5 min-w-0">
                  <code className="truncate font-mono text-[11px] text-zinc-700">
                    {effectiveVaultId || "-"}
                  </code>
                  {usingAutoVaultId && (
                    <Badge variant="outline">自动使用本机 ID</Badge>
                  )}
                </div>
              </div>
              <div className="flex items-center justify-between gap-4 px-4 py-2.5">
                <span className="text-zinc-500">加密机制</span>
                <span className="font-mono text-[11px] text-zinc-700">
                  XChaCha20-Poly1305 · 零明文
                </span>
              </div>
            </div>

            <div className="flex items-center justify-between gap-3 rounded-xl border border-zinc-200/80 bg-white px-4 py-3">
              <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-800">
                <span>变更与解锁时自动同步</span>
                <InfoHint text="解锁金库或新增/修改/删除凭证时自动同步，无后台定时轮询。" />
              </div>
              <Switch
                checked={draft.autoSync}
                onCheckedChange={(v) => setDraft({ ...draft, autoSync: v })}
              />
            </div>

            {error && (
              <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700">
                {error}
              </p>
            )}
          </div>
        )}
      </div>
    </Modal>
  );
}

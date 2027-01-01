import { useRef, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Cloud,
  Fingerprint,
  ShieldCheck,
  Upload,
} from "lucide-react";
import { ForkLogo } from "@/components/ForkLogo";
import {
  createEmptySyncConfig,
  SyncConfigForm,
} from "@/components/SyncConfigForm";
import { Button } from "@/components/ui/button";
import { Card, Input, Switch } from "@/components/ui/primitives";
import {
  cloneTemplateFields,
  PROFILE_TEMPLATES,
} from "@/data/profileTemplates";
import { isMacOS } from "@/lib/tauriBridge";
import { cn, slugify } from "@/lib/utils";
import type {
  ProfileCategory,
  RemoteProbeResult,
  SecretField,
  SecretProfile,
  SyncConfig,
} from "@/types/fork";

export type OnboardingStepId = "vault_setup" | "cloud_sync" | "first_profile";

export interface OnboardingStepDef {
  id: OnboardingStepId;
  title: string;
  enabled: boolean;
}

export const DEFAULT_ONBOARDING_STEPS: OnboardingStepDef[] = [
  { id: "vault_setup", title: "创建金库", enabled: true },
  { id: "cloud_sync", title: "云端同步", enabled: false },
  { id: "first_profile", title: "添加凭证", enabled: true },
];

interface OnboardingViewProps {
  vaultInitialized: boolean;
  biometricAvailable: boolean;
  steps?: OnboardingStepDef[];
  previewMode?: boolean;
  onExitPreview?: () => void;
  onInitialize: (passphrase: string, enableBiometric: boolean) => Promise<void>;
  onSaveSyncConfig: (config: SyncConfig) => Promise<void>;
  onSyncNow: () => Promise<void>;
  onTestSyncConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
  onRestoreFromCloud: (
    config: SyncConfig,
    passphrase: string,
    enableBiometric: boolean,
  ) => Promise<void>;
  onCreateFirstProfile: (profile: SecretProfile) => Promise<void>;
  onImportSamples: () => Promise<void>;
  onComplete: () => void;
}

export function OnboardingView({
  vaultInitialized,
  biometricAvailable,
  steps = DEFAULT_ONBOARDING_STEPS,
  previewMode = false,
  onExitPreview,
  onInitialize,
  onSaveSyncConfig,
  onSyncNow,
  onTestSyncConnection,
  onRestoreFromCloud,
  onCreateFirstProfile,
  onImportSamples,
  onComplete,
}: OnboardingViewProps) {
  const activeSteps = steps.filter((s) => s.enabled);
  const initialIndex = previewMode
    ? 0
    : vaultInitialized
      ? Math.max(
          0,
          activeSteps.findIndex((s) => s.id !== "vault_setup"),
        )
      : 0;
  const [stepIndex, setStepIndex] = useState(initialIndex);
  const [restoringMode, setRestoringMode] = useState(false);
  const currentStep =
    activeSteps[Math.min(stepIndex, activeSteps.length - 1)] ?? activeSteps[0];

  const goNext = () => {
    if (stepIndex + 1 < activeSteps.length) {
      setStepIndex(stepIndex + 1);
    } else {
      onComplete();
    }
  };

  return (
    <div className="flex flex-1 flex-col items-center justify-center overflow-y-auto bg-[#FAFAFA] px-6 py-8">
      {previewMode && (
        <div className="mb-3 flex w-full max-w-[540px] items-center justify-between gap-2 rounded-xl border border-amber-200/80 bg-amber-50/70 px-3.5 py-2 text-xs text-amber-800">
          <span className="font-medium">预览模式 · 不会修改真实金库</span>
          <Button
            variant="outline"
            size="sm"
            className="h-6 border-amber-200 bg-white px-2 text-[11px] text-amber-900 hover:bg-amber-50"
            onClick={onExitPreview ?? onComplete}
          >
            退出预览
          </Button>
        </div>
      )}

      <Card
        className={cn(
          "w-full p-7 shadow-[0_6px_28px_rgba(0,0,0,0.04)]",
          restoringMode ||
            currentStep.id === "first_profile" ||
            currentStep.id === "cloud_sync"
            ? "max-w-[540px]"
            : "max-w-[400px]",
        )}
      >
        {!restoringMode && activeSteps.length > 1 && (
          <div className="mb-5 flex items-center justify-center gap-2">
            {activeSteps.map((s, idx) => {
              const isCurrent = idx === stepIndex;
              const isDone = idx < stepIndex;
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
                    <span className="tabular-nums">{idx + 1}</span>
                    <span>{s.title}</span>
                  </span>
                  {idx < activeSteps.length - 1 && (
                    <span className="h-px w-4 bg-zinc-200" />
                  )}
                </div>
              );
            })}
          </div>
        )}

        {restoringMode ? (
          <CloudRestoreStep
            biometricAvailable={biometricAvailable}
            previewMode={previewMode}
            onTestConnection={onTestSyncConnection}
            onBack={() => setRestoringMode(false)}
            onRestore={async (cfg, pw, bio) => {
              if (!previewMode) {
                await onRestoreFromCloud(cfg, pw, bio);
              }
              onComplete();
            }}
          />
        ) : (
          <>
            {currentStep.id === "vault_setup" && (
              <VaultSetupStep
                biometricAvailable={biometricAvailable}
                previewMode={previewMode}
                onInitialize={onInitialize}
                onOpenRestore={() => setRestoringMode(true)}
                onDone={goNext}
              />
            )}

            {currentStep.id === "cloud_sync" && (
              <CloudSyncStep
                previewMode={previewMode}
                onTestConnection={onTestSyncConnection}
                onSaveAndSync={async (cfg) => {
                  if (!previewMode) {
                    await onSaveSyncConfig(cfg);
                    await onSyncNow();
                  }
                  goNext();
                }}
                onSkip={goNext}
              />
            )}

            {currentStep.id === "first_profile" && (
              <FirstProfileStep
                previewMode={previewMode}
                onCreate={async (profile) => {
                  if (!previewMode) {
                    await onCreateFirstProfile(profile);
                  }
                  goNext();
                }}
                onImportSamples={async () => {
                  if (!previewMode) {
                    await onImportSamples();
                  }
                  goNext();
                }}
                onSkip={goNext}
              />
            )}
          </>
        )}
      </Card>
    </div>
  );
}

function VaultSetupStep({
  biometricAvailable,
  previewMode = false,
  onInitialize,
  onOpenRestore,
  onDone,
}: {
  biometricAvailable: boolean;
  previewMode?: boolean;
  onInitialize: (passphrase: string, enableBiometric: boolean) => Promise<void>;
  onOpenRestore: () => void;
  onDone: () => void;
}) {
  const [passphrase, setPassphrase] = useState("");
  const [confirm, setConfirm] = useState("");
  const [enableBiometric, setEnableBiometric] = useState(biometricAvailable);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mac = isMacOS();

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (previewMode) {
      onDone();
      return;
    }
    if (passphrase.length < 8) {
      setError("主密码至少 8 位");
      return;
    }
    if (passphrase !== confirm) {
      setError("两次输入不一致");
      return;
    }
    setSubmitting(true);
    try {
      await onInitialize(passphrase, biometricAvailable && enableBiometric);
      onDone();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <>
      <div className="flex flex-col items-center text-center">
        <ForkLogo size={42} />
        <h1 className="mt-4 text-[18px] font-semibold tracking-tight text-zinc-900">
          创建本地金库
        </h1>
        <p className="mt-1.5 text-xs leading-relaxed text-zinc-500">
          主密码用于加密金库与跨机恢复
          {biometricAvailable ? `，日常可用 ${mac ? "Touch ID" : "Windows Hello"} 解锁` : ""}。
        </p>
      </div>

      <form onSubmit={(e) => void submit(e)} className="mt-6 space-y-3.5">
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600">
            主密码
          </label>
          <Input
            type="password"
            autoFocus
            value={passphrase}
            onChange={(e) => setPassphrase(e.target.value)}
            placeholder="至少 8 位字符"
          />
        </div>

        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600">
            确认主密码
          </label>
          <Input
            type="password"
            value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
            placeholder="再次输入主密码"
          />
        </div>

        {biometricAvailable && (
          <div className="flex items-center justify-between rounded-lg border border-zinc-200/90 bg-zinc-50/70 px-3 py-2.5">
            <div className="flex items-center gap-2 text-xs font-medium text-zinc-700">
              <Fingerprint className="h-4 w-4 text-zinc-500" />
              启用 {mac ? "Touch ID" : "Windows Hello"}
            </div>
            <Switch
              checked={enableBiometric}
              onCheckedChange={setEnableBiometric}
            />
          </div>
        )}

        {error && (
          <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
            {error}
          </p>
        )}

        <Button type="submit" className="mt-1 h-9 w-full" disabled={submitting}>
          <ShieldCheck className="h-4 w-4" />
          {submitting ? "正在初始化..." : "下一步"}
          {!submitting && <ArrowRight className="h-3.5 w-3.5" />}
        </Button>

        <div className="pt-1 text-center">
          <button
            type="button"
            onClick={onOpenRestore}
            className="text-xs font-medium text-zinc-500 transition-colors hover:text-zinc-900 cursor-pointer"
          >
            已有云端金库？从云端恢复
          </button>
        </div>
      </form>
    </>
  );
}

function CloudRestoreStep({
  biometricAvailable,
  previewMode,
  onTestConnection,
  onBack,
  onRestore,
}: {
  biometricAvailable: boolean;
  previewMode: boolean;
  onTestConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
  onBack: () => void;
  onRestore: (
    config: SyncConfig,
    passphrase: string,
    enableBiometric: boolean,
  ) => Promise<void>;
}) {
  const [config, setConfig] = useState<SyncConfig>(
    createEmptySyncConfig("cloudflare_r2"),
  );
  const [passphrase, setPassphrase] = useState("");
  const [enableBiometric, setEnableBiometric] = useState(biometricAvailable);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mac = isMacOS();

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!previewMode && !passphrase) {
      setError("请输入原金库主密码");
      return;
    }
    setBusy(true);
    try {
      await onRestore(config, passphrase, biometricAvailable && enableBiometric);
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  };

  return (
    <form onSubmit={(e) => void submit(e)} className="space-y-4">
      <div className="flex items-center gap-2.5">
        <button
          type="button"
          onClick={onBack}
          className="rounded-lg p-1.5 text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900 cursor-pointer"
        >
          <ArrowLeft className="h-4 w-4" />
        </button>
        <div>
          <h1 className="text-[17px] font-semibold tracking-tight text-zinc-900">
            从云端恢复金库
          </h1>
        </div>
      </div>

      <SyncConfigForm
        compact
        value={config}
        onChange={setConfig}
        onTestConnection={onTestConnection}
      />

      <div className="border-t border-zinc-100 pt-3 space-y-2.5">
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600">
            原金库主密码
          </label>
          <Input
            type="password"
            value={passphrase}
            onChange={(e) => setPassphrase(e.target.value)}
            placeholder="用于解密远端 E2EE 金库"
          />
        </div>
        {biometricAvailable && (
          <div className="flex items-center justify-between rounded-lg border border-zinc-200/90 bg-zinc-50/70 px-3 py-2">
            <span className="flex items-center gap-2 text-xs font-medium text-zinc-700">
              <Fingerprint className="h-4 w-4 text-zinc-500" />
              绑定 {mac ? "Touch ID" : "Windows Hello"}
            </span>
            <Switch
              checked={enableBiometric}
              onCheckedChange={setEnableBiometric}
            />
          </div>
        )}
      </div>

      {error && (
        <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
          {error}
        </p>
      )}

      <div className="flex items-center justify-end gap-2 border-t border-zinc-100 pt-3">
        <Button type="button" variant="ghost" size="sm" onClick={onBack}>
          返回
        </Button>
        <Button type="submit" size="sm" disabled={busy}>
          {busy ? "正在恢复..." : previewMode ? "完成预览" : "恢复并解锁"}
        </Button>
      </div>
    </form>
  );
}

function CloudSyncStep({
  previewMode,
  onTestConnection,
  onSaveAndSync,
  onSkip,
}: {
  previewMode: boolean;
  onTestConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
  onSaveAndSync: (config: SyncConfig) => Promise<void>;
  onSkip: () => void;
}) {
  const [config, setConfig] = useState<SyncConfig>(
    createEmptySyncConfig("cloudflare_r2"),
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    setError(null);
    setBusy(true);
    try {
      await onSaveAndSync(config);
    } catch (err) {
      setError(String(err));
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-col items-center text-center">
        <div className="flex h-10 w-10 items-center justify-center rounded-xl border border-zinc-200 bg-zinc-50 text-zinc-600">
          <Cloud className="h-5 w-5" />
        </div>
        <h1 className="mt-3 text-[17px] font-semibold tracking-tight text-zinc-900">
          端到端加密云同步（可选）
        </h1>
      </div>

      <SyncConfigForm
        compact
        value={config}
        onChange={setConfig}
        onTestConnection={onTestConnection}
      />

      {error && (
        <p className="rounded-lg border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs text-rose-700">
          {error}
        </p>
      )}

      <div className="flex items-center justify-between gap-2 border-t border-zinc-100 pt-3.5">
        <Button type="button" variant="ghost" size="sm" onClick={onSkip}>
          暂不开启（仅本地）
        </Button>
        <Button
          type="button"
          size="sm"
          disabled={busy}
          onClick={() => void submit()}
        >
          {busy ? "同步中..." : previewMode ? "下一步" : "保存并首次同步"}
        </Button>
      </div>
    </div>
  );
}

function FirstProfileStep({
  previewMode = false,
  onCreate,
  onImportSamples,
  onSkip,
}: {
  previewMode?: boolean;
  onCreate: (profile: SecretProfile) => Promise<void>;
  onImportSamples: () => Promise<void>;
  onSkip: () => void;
}) {
  const defaultTpl = PROFILE_TEMPLATES[0];
  const [selectedTpl, setSelectedTpl] = useState(defaultTpl.key);
  const [name, setName] = useState(defaultTpl.name);
  const [slug, setSlug] = useState(defaultTpl.slug);
  const [category, setCategory] = useState<ProfileCategory>(defaultTpl.category);
  const [fields, setFields] = useState<SecretField[]>(
    cloneTemplateFields(defaultTpl),
  );
  const [dragOver, setDragOver] = useState(false);
  const [jsonMeta, setJsonMeta] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const selectTemplate = (key: string) => {
    const tpl = PROFILE_TEMPLATES.find((t) => t.key === key);
    if (!tpl) return;
    setSelectedTpl(tpl.key);
    setName(tpl.name);
    setSlug(tpl.slug);
    setCategory(tpl.category);
    setFields(cloneTemplateFields(tpl));
    setJsonMeta(null);
  };

  const hasFileField = fields.some((f) => f.kind === "file");

  const handleJsonFile = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      const content = String(reader.result ?? "");
      let meta = file.name;
      try {
        const parsed = JSON.parse(content) as {
          project_id?: string;
          client_email?: string;
        };
        if (parsed.project_id || parsed.client_email) {
          meta = `${parsed.project_id ?? "-"} · ${parsed.client_email ?? ""}`;
        }
      } catch {
        // Keep filename
      }
      setJsonMeta(meta);
      setFields((prev) =>
        prev.map((f) =>
          f.kind === "file" ? { ...f, value: content, fileName: file.name } : f,
        ),
      );
    };
    reader.readAsText(file);
  };

  const canSave = name.trim().length > 0 && slug.trim().length > 0;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!previewMode && (!canSave || saving)) return;
    setSaving(true);
    try {
      await onCreate({
        id: `prof-${crypto.randomUUID()}`,
        slug: slug.trim(),
        name: name.trim(),
        category,
        fields: fields.filter((f) => f.key.trim().length > 0),
        highSensitivity: false,
        updatedAt: new Date().toISOString(),
        version: 1,
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <form onSubmit={(e) => void submit(e)} className="space-y-4">
      <div className="text-center">
        <h1 className="text-[17px] font-semibold tracking-tight text-zinc-900">
          添加第一个凭证包
        </h1>
      </div>

      <div className="flex flex-wrap justify-center gap-1.5">
        {PROFILE_TEMPLATES.map((tpl) => (
          <button
            key={tpl.key}
            type="button"
            onClick={() => selectTemplate(tpl.key)}
            className={cn(
              "rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer",
              selectedTpl === tpl.key
                ? "border-zinc-900 bg-zinc-900 text-white"
                : "border-zinc-200 bg-zinc-50 text-zinc-700 hover:border-zinc-300 hover:bg-white",
            )}
          >
            {tpl.label}
          </button>
        ))}
      </div>

      <div className="grid grid-cols-2 gap-2.5">
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600">
            名称
          </label>
          <Input
            value={name}
            onChange={(e) => {
              setName(e.target.value);
              if (!slug) setSlug(slugify(e.target.value));
            }}
          />
        </div>
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600">
            标识
          </label>
          <Input
            value={slug}
            onChange={(e) => setSlug(e.target.value)}
            className="font-mono text-xs"
          />
        </div>
      </div>

      {hasFileField && (
        <div
          onDragOver={(e) => {
            e.preventDefault();
            setDragOver(true);
          }}
          onDragLeave={() => setDragOver(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragOver(false);
            const f = e.dataTransfer.files?.[0];
            if (f) handleJsonFile(f);
          }}
          onClick={() => fileInputRef.current?.click()}
          className={cn(
            "flex cursor-pointer items-center gap-3 rounded-xl border border-dashed px-3.5 py-2.5 transition-colors",
            dragOver
              ? "border-zinc-900 bg-zinc-100"
              : "border-zinc-300 bg-zinc-50/60 hover:border-zinc-400 hover:bg-zinc-50",
          )}
        >
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) handleJsonFile(f);
            }}
          />
          <Upload className="h-4 w-4 shrink-0 text-zinc-500" />
          <div className="min-w-0">
            <p className="text-xs font-medium text-zinc-800">
              拖入或选择 .json 文件
            </p>
            {jsonMeta && (
              <p className="truncate text-[11px] text-zinc-500">{jsonMeta}</p>
            )}
          </div>
        </div>
      )}

      <div className="max-h-44 space-y-2 overflow-y-auto pr-0.5">
        {fields
          .filter((f) => f.kind !== "file")
          .map((field) => (
            <div key={field.key} className="flex items-center gap-2">
              <span className="w-28 shrink-0 truncate font-mono text-[11px] text-zinc-500">
                {field.key}
              </span>
              <Input
                type={field.kind === "secret" ? "password" : "text"}
                value={field.value}
                placeholder={field.label}
                onChange={(e) =>
                  setFields((prev) =>
                    prev.map((f) =>
                      f.key === field.key ? { ...f, value: e.target.value } : f,
                    ),
                  )
                }
                className="font-mono text-xs"
              />
            </div>
          ))}
      </div>

      <div className="flex items-center justify-between gap-2 border-t border-zinc-100 pt-3.5">
        <div className="flex items-center gap-1.5">
          <Button type="button" variant="ghost" size="sm" onClick={onSkip}>
            跳过
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={saving}
            onClick={() => void onImportSamples()}
          >
            载入示例
          </Button>
        </div>
        <Button
          type="submit"
          size="sm"
          disabled={!previewMode && (!canSave || saving)}
        >
          {saving ? "保存中..." : previewMode ? "完成预览" : "保存并进入 Fork"}
        </Button>
      </div>
    </form>
  );
}

import { useState } from "react";
import { CheckCircle2, Cloud, FolderSync, XCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/primitives";
import { cn } from "@/lib/utils";
import type {
  RemoteProbeResult,
  SyncAccessMode,
  SyncConfig,
  SyncProviderKind,
} from "@/types/fork";

export function createEmptySyncConfig(
  provider: SyncProviderKind = "cloudflare_r2",
): SyncConfig {
  return {
    provider,
    mode: "read_write",
    autoSync: true,
    r2: {
      endpoint: "",
      bucket: "",
      region: "auto",
      prefix: "vaults",
      vaultId: "",
      accessKeyId: "",
      secretAccessKey: "",
    },
    localFolder: {
      folderPath: "",
      vaultId: "",
    },
  };
}

export function normalizeSyncConfig(cfg: SyncConfig): SyncConfig {
  const base = createEmptySyncConfig(cfg.provider);
  return {
    provider: cfg.provider,
    mode: cfg.mode ?? "read_write",
    autoSync: cfg.autoSync ?? true,
    r2: {
      ...base.r2!,
      ...(cfg.r2 ?? {}),
      vaultId: cfg.r2?.vaultId ?? "",
    },
    localFolder: {
      ...base.localFolder!,
      ...(cfg.localFolder ?? {}),
      vaultId: cfg.localFolder?.vaultId ?? "",
    },
  };
}

interface SyncConfigFormProps {
  value: SyncConfig;
  allowDisabled?: boolean;
  compact?: boolean;
  onChange: (next: SyncConfig) => void;
  onTestConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
}

export function SyncConfigForm({
  value,
  allowDisabled = false,
  compact = false,
  onChange,
  onTestConnection,
}: SyncConfigFormProps) {
  const [testing, setTesting] = useState(false);
  const [probe, setProbe] = useState<RemoteProbeResult | null>(null);
  const [testError, setTestError] = useState<string | null>(null);

  const r2 = value.r2 ?? createEmptySyncConfig().r2!;
  const lf = value.localFolder ?? createEmptySyncConfig().localFolder!;

  const updateProvider = (provider: SyncProviderKind) => {
    setProbe(null);
    setTestError(null);
    onChange({ ...value, provider });
  };

  const updateMode = (mode: SyncAccessMode) => {
    onChange({ ...value, mode });
  };

  const runTest = async () => {
    setTesting(true);
    setProbe(null);
    setTestError(null);
    try {
      const res = await onTestConnection(value);
      setProbe(res);
    } catch (err) {
      setTestError(String(err));
    } finally {
      setTesting(false);
    }
  };

  const providers: { key: SyncProviderKind; label: string; icon?: typeof Cloud }[] = [
    ...(allowDisabled ? [{ key: "disabled" as const, label: "关闭" }] : []),
    { key: "cloudflare_r2", label: "Cloudflare R2", icon: Cloud },
    { key: "local_folder", label: "本地同步目录", icon: FolderSync },
  ];

  return (
    <div className={cn("space-y-3", compact && "space-y-2.5")}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {providers.map((p) => {
            const active = value.provider === p.key;
            const Icon = p.icon;
            return (
              <button
                key={p.key}
                type="button"
                onClick={() => updateProvider(p.key)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer",
                  active
                    ? "border-zinc-900 bg-zinc-900 text-white"
                    : "border-zinc-200 bg-zinc-50 text-zinc-700 hover:border-zinc-300 hover:bg-white",
                )}
              >
                {Icon && <Icon className="h-3.5 w-3.5" />}
                {p.label}
              </button>
            );
          })}
        </div>

        {value.provider !== "disabled" && (
          <div className="flex items-center rounded-lg border border-zinc-200 bg-zinc-50 p-0.5 text-[11px]">
            {(
              [
                ["read_write", "读写"],
                ["read_only", "只读"],
              ] as const
            ).map(([mode, label]) => (
              <button
                key={mode}
                type="button"
                onClick={() => updateMode(mode)}
                className={cn(
                  "rounded-md px-2 py-0.5 font-medium transition-colors cursor-pointer",
                  value.mode === mode
                    ? "bg-white text-zinc-900 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
                    : "text-zinc-500 hover:text-zinc-800",
                )}
              >
                {label}
              </button>
            ))}
          </div>
        )}
      </div>

      {value.provider === "cloudflare_r2" && (
        <div className="grid grid-cols-2 gap-2.5">
          <div className="col-span-2">
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              Endpoint
            </label>
            <Input
              value={r2.endpoint}
              onChange={(e) =>
                onChange({ ...value, r2: { ...r2, endpoint: e.target.value } })
              }
              placeholder="https://<account_id>.r2.cloudflarestorage.com"
              className="font-mono text-xs"
            />
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              Bucket
            </label>
            <Input
              value={r2.bucket}
              onChange={(e) =>
                onChange({ ...value, r2: { ...r2, bucket: e.target.value } })
              }
              placeholder="fork-vaults"
              className="font-mono text-xs"
            />
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              路径前缀
            </label>
            <Input
              value={r2.prefix}
              onChange={(e) =>
                onChange({ ...value, r2: { ...r2, prefix: e.target.value } })
              }
              placeholder="vaults"
              className="font-mono text-xs"
            />
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              Access Key ID
            </label>
            <Input
              value={r2.accessKeyId}
              onChange={(e) =>
                onChange({
                  ...value,
                  r2: { ...r2, accessKeyId: e.target.value },
                })
              }
              className="font-mono text-xs"
            />
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              Secret Access Key
            </label>
            <Input
              type="password"
              value={r2.secretAccessKey}
              onChange={(e) =>
                onChange({
                  ...value,
                  r2: { ...r2, secretAccessKey: e.target.value },
                })
              }
              className="font-mono text-xs"
            />
          </div>
          <div className="col-span-2">
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              Vault ID（留空自动使用本机 ID；跨机/团队共享填同一 ID）
            </label>
            <Input
              value={r2.vaultId ?? ""}
              onChange={(e) =>
                onChange({ ...value, r2: { ...r2, vaultId: e.target.value } })
              }
              placeholder="例如：team-marketing 或 UUID"
              className="font-mono text-xs"
            />
          </div>
        </div>
      )}

      {value.provider === "local_folder" && (
        <div className="space-y-2.5">
          <div>
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              同步目录（iCloud Drive / OneDrive / Dropbox）
            </label>
            <Input
              value={lf.folderPath}
              onChange={(e) =>
                onChange({
                  ...value,
                  localFolder: { ...lf, folderPath: e.target.value },
                })
              }
              placeholder="例如：D:\OneDrive\ForkSync 或 ~/Library/Mobile Documents/..."
              className="font-mono text-xs"
            />
          </div>
          <div>
            <label className="mb-1 block text-[11px] font-medium text-zinc-600">
              Vault ID（留空自动使用本机 ID；跨机共享填同一 ID）
            </label>
            <Input
              value={lf.vaultId ?? ""}
              onChange={(e) =>
                onChange({
                  ...value,
                  localFolder: { ...lf, vaultId: e.target.value },
                })
              }
              placeholder="例如：personal-vault"
              className="font-mono text-xs"
            />
          </div>
        </div>
      )}

      {value.provider !== "disabled" && (
        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={testing}
            onClick={() => void runTest()}
          >
            {testing ? "测试中..." : "测试连接"}
          </Button>
          {probe && (
            <span
              className={cn(
                "inline-flex items-center gap-1 text-xs",
                probe.reachable ? "text-emerald-700" : "text-amber-700",
              )}
            >
              {probe.reachable ? (
                <CheckCircle2 className="h-3.5 w-3.5" />
              ) : (
                <XCircle className="h-3.5 w-3.5" />
              )}
              {probe.message}
            </span>
          )}
          {testError && (
            <span className="inline-flex items-center gap-1 text-xs text-rose-700">
              <XCircle className="h-3.5 w-3.5 shrink-0" />
              <span className="truncate max-w-xs">{testError}</span>
            </span>
          )}
        </div>
      )}
    </div>
  );
}

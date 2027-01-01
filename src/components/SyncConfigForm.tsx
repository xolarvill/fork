import { useState } from "react";
import { CheckCircle2, Cloud, FolderSync, XCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/primitives";
import { InfoHint } from "@/components/ui/tooltip";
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
  hideProviderSelector?: boolean;
  hideModeSelector?: boolean;
  onChange: (next: SyncConfig) => void;
  onTestConnection: (config: SyncConfig) => Promise<RemoteProbeResult>;
}

export function SyncConfigForm({
  value,
  allowDisabled = false,
  compact = false,
  hideProviderSelector = false,
  hideModeSelector = false,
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
      {(!hideProviderSelector || (!hideModeSelector && value.provider !== "disabled")) && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          {!hideProviderSelector ? (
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
            <InfoHint
              text="所有凭证在本地通过 XChaCha20-Poly1305 加密为单个 .v1.enc 文件后再同步；云端仅存密文，服务商无法读取明文。"
              className="ml-0.5"
            />
          </div>
          ) : (
            <div />
          )}

          {!hideModeSelector && value.provider !== "disabled" && (
            <div className="flex items-center gap-1.5">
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
              <InfoHint text={"读写：个人多机双向同步或团队管理员维护。\n只读：团队成员拉取共享凭证，本地修改不会覆盖云端（推荐搭配 R2 只读 Token）。"} />
            </div>
          )}
        </div>
      )}

      {value.provider === "cloudflare_r2" && (
        <div className="grid grid-cols-2 gap-2.5">
          <div className="col-span-2">
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>Endpoint</span>
              <InfoHint text="在 Cloudflare 控制台 → R2 → 桶设置复制 S3 API 地址，格式为 https://<account_id>.r2.cloudflarestorage.com（粘贴带桶名的地址也会自动兼容）。" />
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
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>Bucket</span>
              <InfoHint text="在 Cloudflare R2 创建的私有存储桶名称（如 fork-vault），无需开启公开访问。" />
            </label>
            <Input
              value={r2.bucket}
              onChange={(e) =>
                onChange({ ...value, r2: { ...r2, bucket: e.target.value } })
              }
              placeholder="fork-vault"
              className="font-mono text-xs"
            />
          </div>
          <div>
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>路径前缀</span>
              <InfoHint text="桶内存放加密文件的目录前缀，默认 vaults。最终对象路径为 <前缀>/<Vault ID>.v1.enc。" />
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
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>Access Key ID</span>
              <InfoHint text="在 Cloudflare → R2 → Manage R2 API Tokens 创建仅限该桶的 API Token 后获取。" />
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
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>Secret Access Key</span>
              <InfoHint text="创建 R2 API Token 时仅显示一次的密钥：读写选 Object Read & Write，只读成员选 Object Read，无需 Admin 权限。" />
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
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>Vault ID</span>
              <InfoHint text="唯一标识云端密文文件。首次配置可留空自动生成；第二台设备或团队成员填相同 ID 即可指向同一金库。" />
            </label>
            <Input
              value={r2.vaultId ?? ""}
              onChange={(e) =>
                onChange({ ...value, r2: { ...r2, vaultId: e.target.value } })
              }
              placeholder="留空自动使用本机 ID"
              className="font-mono text-xs"
            />
          </div>
        </div>
      )}

      {value.provider === "local_folder" && (
        <div className="space-y-2.5">
          <div>
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>同步目录</span>
              <InfoHint text="选择本机 iCloud Drive、OneDrive 或 Dropbox 同步目录，Fork 会在其中读写 vaults/<Vault ID>.v1.enc 密文文件。" />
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
            <label className="mb-1 flex items-center gap-1 text-[11px] font-medium text-zinc-600">
              <span>Vault ID</span>
              <InfoHint text="唯一标识云端密文文件。首次配置可留空自动生成；第二台设备或团队成员填相同 ID 即可指向同一金库。" />
            </label>
            <Input
              value={lf.vaultId ?? ""}
              onChange={(e) =>
                onChange({
                  ...value,
                  localFolder: { ...lf, vaultId: e.target.value },
                })
              }
              placeholder="留空自动使用本机 ID"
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
